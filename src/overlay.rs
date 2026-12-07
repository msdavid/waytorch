//! Region picker: every monitor frozen and dimmed. Hover highlights the
//! window under the cursor; click takes it (or the monitor, over empty
//! desktop); drag draws a region. Releasing a drag opens the editor at once:
//! the editor can still crop, so there is no confirm step.

use std::rc::Rc;

use tiny_skia::{FilterQuality, Paint, Pattern, Pixmap, PixmapMut, PixmapPaint, SpreadMode, Transform};

use crate::geom::{Rect, Shot};
use crate::ui::paint::{self, rgba};
use crate::ui::{Button, Cursor, Flow, Input, Keysym, Mods, Scene, View};
use crate::wm::Window;

const DRAG_THRESHOLD: f64 = 4.0;

pub struct Overlay {
    shots: Rc<Vec<Shot>>,
    /// Dimmed copy of each shot, made once.
    dimmed: Vec<Pixmap>,
    windows: Vec<Window>,
    /// `waytorch window`: only windows can be picked, no drag, no monitors.
    windows_only: bool,
    cursor: Option<(f64, f64)>,
    press: Option<(f64, f64)>,
    dragging: bool,
    selection: Option<Rect>,
    result: Option<Pick>,
}

/// What the user chose.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Region(Rect),
    Window(Window),
}

impl Pick {
    pub fn rect(&self) -> Rect {
        match self {
            Pick::Region(r) => *r,
            Pick::Window(w) => w.rect,
        }
    }
}

impl Overlay {
    /// `dim`: how much to darken the frozen screens, in percent.
    pub fn new(shots: Rc<Vec<Shot>>, windows: Vec<Window>, windows_only: bool, dim: u32) -> Self {
        let keep = (100 - dim.min(100)) as u16 * 256 / 100;
        // One thread per monitor: this touches every captured pixel and sits
        // between the key press and the overlay appearing.
        let dimmed = std::thread::scope(|scope| {
            let workers: Vec<_> = shots.iter().map(|s| scope.spawn(|| darken(&s.image, keep))).collect();
            workers.into_iter().map(|w| w.join().expect("dimming cannot panic")).collect()
        });
        Overlay { shots, dimmed, windows, windows_only, cursor: None, press: None, dragging: false, selection: None, result: None }
    }

    /// What was picked, if the user did not cancel.
    pub fn result(&self) -> Option<Pick> {
        self.result.clone()
    }

    /// What a click here would pick: the topmost window, else the monitor
    /// (unless only windows will do).
    fn target_at(&self, x: f64, y: f64) -> Option<Pick> {
        if let Some(w) = self.windows.iter().find(|w| w.rect.contains(x, y)) {
            return Some(Pick::Window(w.clone()));
        }
        if self.windows_only {
            return None;
        }
        self.shots.iter().map(|s| s.rect).find(|r| r.contains(x, y)).map(Pick::Region)
    }

    /// The rectangle currently shown bright.
    fn highlight(&self) -> Option<Rect> {
        if self.dragging { self.selection } else { self.cursor.and_then(|(x, y)| self.target_at(x, y)).map(|p| p.rect()) }
    }

    fn damage_for(r: Option<Rect>) -> Option<Rect> {
        // Room for the border, handles and the size pill.
        r.map(|r| r.inflate(48.0))
    }
}

impl Scene for Overlay {
    fn draw(&mut self, px: &mut PixmapMut, view: &View) {
        let shot = &self.shots[view.index];
        let k = (view.scale) as f32;
        paint_frozen(px, &self.dimmed[view.index]);

        // Scene → this surface's pixels.
        let t = Transform::from_translate(-view.origin.0 as f32, -view.origin.1 as f32).post_scale(k, k);
        let Some(hl) = self.highlight() else {
            hint(px, view, self.windows_only, t);
            return;
        };
        if let Some(rect) = hl.intersect(&shot.rect).and_then(|r| r.to_skia()) {
            // Bright inside: fill the region with the undimmed image as a
            // pattern (scene space), so only the region's pixels are touched.
            let r = shot.rect;
            let (iw, ih) = (shot.image.width() as f32, shot.image.height() as f32);
            let place = Transform::from_translate(r.x as f32, r.y as f32).pre_scale(r.w as f32 / iw, r.h as f32 / ih);
            let shader = Pattern::new(shot.image.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, place);
            px.fill_rect(rect, &Paint { shader, ..Paint::default() }, t, None);
        }
        let (x, y, w, h) = (hl.x as f32, hl.y as f32, hl.w as f32, hl.h as f32);
        paint::stroke(px, paint::rrect(x, y, w, h, 0.0), paint::ACCENT, 1.5, t);
        if self.dragging {
            for (hx, hy) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                paint::fill(px, paint::circle(hx, hy, 4.5), paint::WHITE, t);
                paint::stroke(px, paint::circle(hx, hy, 4.5), paint::ACCENT, 2.0, t);
            }
        }
        // Size pill above the region (inside when there is no room).
        let label = format!("{} × {}", hl.w.round(), hl.h.round());
        let py = if hl.y - 34.0 >= shot.rect.y { y - 34.0 } else { y + 8.0 };
        paint::pill(px, &label, x + w / 2.0, py, 13.0, t);
    }

    fn input(&mut self, ev: Input, mods: Mods) -> Flow {
        let before = Self::damage_for(self.highlight());
        let flow = match ev {
            Input::Move { x, y } => {
                self.cursor = Some((x, y));
                if let Some(p) = self.press {
                    if !self.dragging && !self.windows_only && ((x - p.0).abs() > DRAG_THRESHOLD || (y - p.1).abs() > DRAG_THRESHOLD) {
                        self.dragging = true;
                    }
                    if self.dragging {
                        let q = if mods.shift { crate::geom::square_to(p, (x, y)) } else { (x, y) };
                        self.selection = Some(Rect::from_points(p, q));
                    }
                }
                Flow::Idle
            }
            Input::Leave => {
                self.cursor = None;
                Flow::Idle
            }
            Input::Press { x, y, button: Button::Left } => {
                self.press = Some((x, y));
                Flow::Idle
            }
            Input::Release { x, y, button: Button::Left } => {
                let picked = if self.dragging { self.selection.map(Pick::Region) } else { self.target_at(x, y) };
                self.press = None;
                self.dragging = false;
                match picked.filter(|p| p.rect().w >= 1.0 && p.rect().h >= 1.0) {
                    Some(r) => {
                        self.result = Some(r);
                        Flow::Quit
                    }
                    None => Flow::RedrawAll,
                }
            }
            Input::Press { button: Button::Right, .. } => Flow::Quit,
            Input::Key { sym, .. } => match sym {
                Keysym::Escape | Keysym::q => Flow::Quit,
                // Enter takes what a click would (the monitor, over no window).
                Keysym::Return | Keysym::KP_Enter => {
                    self.result = self.cursor.and_then(|(x, y)| self.target_at(x, y));
                    Flow::Quit
                }
                _ => Flow::Idle,
            },
            _ => Flow::Idle,
        };
        if flow != Flow::Idle {
            return flow;
        }
        let after = Self::damage_for(self.highlight());
        match (before, after) {
            (Some(a), Some(b)) if a == b => Flow::Idle,
            (Some(a), Some(b)) => Flow::Damage(a.union(&b)),
            // The hint is shown on every monitor while nothing is highlighted.
            (Some(_), None) | (None, Some(_)) => Flow::RedrawAll,
            (None, None) => Flow::Idle,
        }
    }

    fn cursor(&self, _: Mods) -> Cursor {
        Cursor::Crosshair
    }
}

/// Fill a monitor's surface with its frozen `image`, stretched to fit.
pub fn paint_frozen(px: &mut PixmapMut, image: &Pixmap) {
    if (image.width(), image.height()) == (px.width(), px.height()) {
        // The usual case: the capture is at the surface's own density.
        px.data_mut().copy_from_slice(image.data());
        return;
    }
    let fit = Transform::from_scale(px.width() as f32 / image.width() as f32, px.height() as f32 / image.height() as f32);
    let quality = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    px.fill(rgba(0, 0, 0, 255));
    px.draw_pixmap(0, 0, image.as_ref(), &quality, fit, None);
}

/// `image` with every channel scaled by `keep`/256.
fn darken(image: &Pixmap, keep: u16) -> Pixmap {
    let mut p = image.clone();
    let k = keep;
    for px in p.data_mut().as_chunks_mut::<4>().0 {
        for c in &mut px[..3] {
            *c = ((*c as u16 * k) >> 8) as u8;
        }
    }
    p
}

/// First-run friendliness: a short hint when nothing is highlighted.
fn hint(px: &mut PixmapMut, view: &View, windows_only: bool, t: Transform) {
    let cx = (view.origin.0 + view.size.0 / 2.0) as f32;
    let y = (view.origin.1 + view.size.1 / 2.0) as f32;
    let text = if windows_only { "Click a window  ·  Esc to cancel" } else { "Drag to select  ·  Click a window or screen  ·  Esc to cancel" };
    paint::pill(px, text, cx, y, 14.0, t);
}
