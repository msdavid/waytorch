//! Colour picker: every monitor frozen as it is (not dimmed), with a loupe
//! that magnifies the pixels around the cursor and names the one in the
//! middle. Click (or Enter) takes it; Esc or right-click cancels.

use std::rc::Rc;

use tiny_skia::{FillRule, FilterQuality, Paint, Pattern, PixmapMut, SpreadMode, Transform};

use crate::config::Rgb;
use crate::geom::{Rect, Shot};
use crate::overlay::paint_frozen;
use crate::ui::paint;
use crate::ui::{Button, Cursor, Flow, Input, Keysym, Mods, Scene, View};

/// Pixels shown across the loupe (odd, so one sits in the middle).
const CELLS: f64 = 15.0;
/// Logical size of one magnified pixel.
const CELL: f64 = 9.0;
const LOUPE: f64 = CELLS * CELL;
/// Gap between the cursor and the loupe.
const OFFSET: f64 = 24.0;
/// Height kept for the hex label under the loupe.
const LABEL: f64 = 40.0;

pub struct Picker {
    shots: Rc<Vec<Shot>>,
    cursor: Option<(f64, f64)>,
    result: Option<Rgb>,
}

impl Picker {
    pub fn new(shots: Rc<Vec<Shot>>) -> Self {
        Picker { shots, cursor: None, result: None }
    }

    /// The colour picked, if the user did not cancel.
    pub fn result(&self) -> Option<Rgb> {
        self.result
    }

    /// The monitor under (x, y) and the image pixel there.
    fn pixel_at(&self, x: f64, y: f64) -> Option<(&Shot, u32, u32)> {
        let shot = self.shots.iter().find(|s| s.rect.contains(x, y))?;
        let k = shot.scale();
        let px = (((x - shot.rect.x) * k).floor() as u32).min(shot.image.width() - 1);
        let py = (((y - shot.rect.y) * k).floor() as u32).min(shot.image.height() - 1);
        Some((shot, px, py))
    }

    fn color_at(&self, x: f64, y: f64) -> Option<Rgb> {
        let (shot, px, py) = self.pixel_at(x, y)?;
        let c = shot.image.pixel(px, py)?.demultiply();
        Some(Rgb(c.red(), c.green(), c.blue()))
    }

    /// Where the loupe goes for a cursor at (x, y): below-right, flipped to
    /// stay on the cursor's monitor.
    fn loupe_at(&self, x: f64, y: f64) -> Rect {
        let m = self.shots.iter().find(|s| s.rect.contains(x, y)).map_or(Rect::new(x, y, 0.0, 0.0), |s| s.rect);
        let lx = if x + OFFSET + LOUPE <= m.right() { x + OFFSET } else { x - OFFSET - LOUPE };
        let ly = if y + OFFSET + LOUPE + LABEL <= m.bottom() { y + OFFSET } else { y - OFFSET - LOUPE - LABEL };
        Rect::new(lx, ly, LOUPE, LOUPE)
    }

    /// Everything the loupe paints for the current cursor, with its shadow.
    fn damage(&self) -> Option<Rect> {
        let (x, y) = self.cursor?;
        let r = self.loupe_at(x, y);
        Some(Rect::new(r.x, r.y, r.w, r.h + LABEL).inflate(16.0))
    }

    fn pick(&mut self) -> Flow {
        self.result = self.cursor.and_then(|(x, y)| self.color_at(x, y));
        if self.result.is_some() { Flow::Quit } else { Flow::Idle }
    }
}

impl Scene for Picker {
    fn draw(&mut self, px: &mut PixmapMut, view: &View) {
        let shot = &self.shots[view.index];
        paint_frozen(px, &shot.image);
        let k = view.scale as f32;
        let t = Transform::from_translate(-view.origin.0 as f32, -view.origin.1 as f32).post_scale(k, k);
        let cx = (view.origin.0 + view.size.0 / 2.0) as f32;
        let hint_y = (view.origin.1 + view.size.1 - 64.0) as f32;
        paint::pill(px, "Click to copy a colour  ·  Esc to cancel", cx, hint_y, 13.0, t);

        let Some((x, y)) = self.cursor else { return };
        let Some((under, ix, iy)) = self.pixel_at(x, y) else { return };
        let Some(color) = self.color_at(x, y) else { return };
        let r = self.loupe_at(x, y);
        // The loupe may hang over the edge of another monitor's surface:
        // every surface draws it, so it is never cut in half.
        let (lx, ly, l) = (r.x as f32, r.y as f32, LOUPE as f32);
        let half = (CELLS / 2.0).floor();
        let cell = CELL as f32;
        // Image pixel (ix, iy) lands in the middle cell, magnified, unsmoothed.
        let place = Transform::from_translate(lx + (half as f32 - ix as f32) * cell, ly + (half as f32 - iy as f32) * cell).pre_scale(cell, cell);
        let shader = Pattern::new(under.image.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, place);
        paint::panel(px, lx - 3.0, ly - 3.0, l + 6.0, l + 6.0, 14.0, t);
        if let Some(clip) = paint::rrect(lx, ly, l, l, 11.0) {
            px.fill_path(&clip, &Paint { shader, ..Paint::default() }, FillRule::Winding, t, None);
        }
        // The picked pixel, outlined so it shows on any colour.
        let (mx, my) = (lx + half as f32 * cell, ly + half as f32 * cell);
        paint::stroke(px, paint::rrect(mx - 1.0, my - 1.0, cell + 2.0, cell + 2.0, 0.0), paint::rgba(0, 0, 0, 200), 2.0, t);
        paint::stroke(px, paint::rrect(mx, my, cell, cell, 0.0), paint::WHITE, 1.0, t);

        // Swatch + hex under the loupe.
        let label = String::from(color);
        let w = crate::ui::text::width(&label, 14.0, crate::ui::text::Weight::Bold) + 52.0;
        let (bx, by, bh) = (lx + (l - w) / 2.0, ly + l + 9.0, 28.0);
        paint::panel(px, bx, by, w, bh, bh / 2.0, t);
        let sw = paint::circle(bx + 17.0, by + bh / 2.0, 7.5);
        paint::fill(px, sw.clone(), tiny_skia::Color::from_rgba8(color.0, color.1, color.2, 255), t);
        paint::stroke(px, sw, paint::with_alpha(paint::WHITE, 0.6), 1.0, t);
        paint::label(px, &label, bx + 32.0, by + (bh - 22.0) / 2.0, 14.0, crate::ui::text::Weight::Bold, paint::TEXT, t);
    }

    fn input(&mut self, ev: Input, _: Mods) -> Flow {
        let before = self.damage();
        match ev {
            Input::Move { x, y } => self.cursor = Some((x, y)),
            Input::Leave => self.cursor = None,
            Input::Press { button: Button::Left, .. } => return self.pick(),
            Input::Press { button: Button::Right, .. } => return Flow::Quit,
            Input::Key { sym, .. } => {
                return match sym {
                    Keysym::Escape | Keysym::q => Flow::Quit,
                    Keysym::Return | Keysym::KP_Enter | Keysym::space => self.pick(),
                    _ => Flow::Idle,
                };
            }
            _ => return Flow::Idle,
        }
        match (before, self.damage()) {
            (Some(a), Some(b)) => Flow::Damage(a.union(&b)),
            (Some(r), None) | (None, Some(r)) => Flow::Damage(r),
            (None, None) => Flow::Idle,
        }
    }

    fn cursor(&self, _: Mods) -> Cursor {
        Cursor::Crosshair
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    /// Two monitors side by side; the right one at scale 2. Every pixel's
    /// colour encodes its own coordinates.
    fn shots() -> Rc<Vec<Shot>> {
        let mk = |name: &str, rect: Rect, w: u32, h: u32, b: u8| {
            let mut image = Pixmap::new(w, h).unwrap();
            for (i, p) in image.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *p = [(i as u32 % w) as u8, (i as u32 / w) as u8, b, 255];
            }
            Shot { name: name.into(), rect, image }
        };
        Rc::new(vec![mk("A", Rect::new(0.0, 0.0, 200.0, 100.0), 200, 100, 1), mk("B", Rect::new(200.0, 0.0, 100.0, 100.0), 200, 200, 2)])
    }

    #[test]
    fn picks_the_pixel_under_the_cursor_on_each_monitor() {
        let p = Picker::new(shots());
        assert_eq!(p.color_at(10.5, 20.5), Some(Rgb(10, 20, 1)));
        // Scale 2: logical (250.25, 30.75) is device pixel (100, 61).
        assert_eq!(p.color_at(250.25, 30.75), Some(Rgb(100, 61, 2)));
        assert_eq!(p.color_at(299.99, 99.99), Some(Rgb(199, 199, 2)), "the far edge stays in the image");
        assert_eq!(p.color_at(-1.0, 5.0), None);
        assert_eq!(String::from(Rgb(255, 8, 160)), "#FF08A0");
    }

    #[test]
    fn loupe_stays_on_the_cursor_monitor() {
        let screen = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let p = Picker::new(Rc::new(vec![Shot { name: "A".into(), rect: screen, image: Pixmap::new(1, 1).unwrap() }]));
        let r = p.loupe_at(10.0, 10.0);
        assert!(r.x > 10.0 && r.y > 10.0, "below-right by default");
        let r = p.loupe_at(1910.0, 1070.0);
        assert!(r.right() < 1910.0 && r.bottom() + LABEL < 1070.0, "flipped near the bottom-right edge");
        assert!(r.x >= 0.0 && r.y >= 0.0);
    }

    #[test]
    fn click_picks_and_quits() {
        let mut p = Picker::new(shots());
        let m = Mods::default();
        p.input(Input::Move { x: 3.0, y: 4.0 }, m);
        assert_eq!(p.input(Input::Press { x: 3.0, y: 4.0, button: Button::Left }, m), Flow::Quit);
        assert_eq!(p.result(), Some(Rgb(3, 4, 1)));
    }

    #[test]
    fn render_picker() {
        //! Offscreen look: `WAYTORCH_PREVIEW=dir cargo test render_picker`.
        let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") else { return };
        let image = Pixmap::load_png(format!("{dir}/in.png")).expect("in.png");
        let size = (image.width() as f64, image.height() as f64);
        let rect = Rect::new(0.0, 0.0, size.0, size.1);
        let mut p = Picker::new(Rc::new(vec![Shot { name: "A".into(), rect, image }]));
        p.input(Input::Move { x: 193.0, y: 125.0 }, Mods::default());
        let mut px = Pixmap::new(size.0 as u32, size.1 as u32).unwrap();
        p.draw(&mut px.as_mut(), &View { scale: 1.0, size, ..View::default() });
        px.save_png(format!("{dir}/picker.png")).unwrap();
    }
}
