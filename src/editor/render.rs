//! Painting the editor in layers, cheapest first to reuse:
//!
//! 1. backdrop: window background, shadow and the scaled screenshot. Only
//!    zoom, pan and window size change it, and scaling a large screenshot is
//!    the costliest thing a frame can do.
//! 2. marks: the backdrop plus every finished object, keyed by the objects'
//!    fingerprints, so hovering, blinking and dragging a draft reuse it.
//! 3. live: the object being moved or edited (and anything above it, to keep
//!    the stacking order), the draft, selection, crop and the toolbar.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use tiny_skia::{FilterQuality, Paint, Pattern, Pixmap, PixmapMut, SpreadMode, Transform};

use super::canvas;
use super::doc::{Object, Pt};
use super::tool::Tool;
use super::toolbar::Status;
use super::{Drag, Editor};
use crate::config::Expand;
use crate::geom::Rect;
use crate::ui::View;
use crate::ui::paint::{self, rgba};

/// Handle radius, logical px.
const HANDLE_R: f64 = 5.0;

#[derive(Default)]
pub(super) struct Cache {
    backdrop: Option<(u64, Pixmap)>,
    marks: Option<(u64, Pixmap)>,
    /// The time-based bits as last painted, so `tick` knows when to repaint.
    pub shown: Shown,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shown {
    pub caret: bool,
    pub tooltip: bool,
    pub toast: bool,
    /// The hint's opacity in tenths, so a fade repaints a step at a time.
    pub hint: u8,
}

pub(super) fn hint_level(alpha: Option<f32>) -> u8 {
    alpha.map_or(0, |a| (a * 10.0).round() as u8)
}

fn key(parts: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

impl Editor {
    /// The first object drawn live rather than from the marks cache: the
    /// one being moved, resized or typed into. Everything above it is live
    /// too, so stacking stays right.
    fn first_live(&self) -> usize {
        let active = match &self.drag {
            Drag::Move { idx, .. } | Drag::Handle { idx, .. } => Some(*idx),
            _ => self.editing,
        };
        active.unwrap_or(self.doc.state.objects.len())
    }

    pub(super) fn paint(&mut self, px: &mut PixmapMut, view: &View) {
        let k = view.scale as f32;
        let t = Transform::from_translate(-view.origin.0 as f32, -view.origin.1 as f32).post_scale(k, k);
        let it = self.image_transform().post_concat(t);
        let framed = self.framed();
        let backdrop_key =
            key(((px.width(), px.height()), [it.sx, it.kx, it.ky, it.sy, it.tx, it.ty].map(f32::to_bits), [framed.x, framed.y, framed.w, framed.h].map(f64::to_bits)));
        if self.cache.backdrop.as_ref().is_none_or(|(k, _)| *k != backdrop_key) {
            self.cache.backdrop = self.render_backdrop(px.width(), px.height(), view.scale, t, it).map(|b| (backdrop_key, b));
        }
        let Some((_, backdrop)) = &self.cache.backdrop else { return };

        let (canvas, img) = (self.doc.canvas(), self.doc.image_rect());
        let split = self.first_live();
        let mut h = DefaultHasher::new();
        backdrop_key.hash(&mut h);
        [canvas.x, canvas.y, canvas.w, canvas.h].map(f64::to_bits).hash(&mut h);
        self.doc.state.expand.hash(&mut h);
        self.doc.state.objects[..split].iter().for_each(|o| o.fingerprint(&mut h));
        let marks_key = h.finish();
        if self.cache.marks.as_ref().is_none_or(|(k, _)| *k != marks_key) {
            let mut marks = backdrop.clone();
            if canvas::grown(canvas, img) {
                match self.doc.state.expand {
                    Expand::Edge => canvas::paint_edges(&mut marks.as_mut(), canvas, img, self.doc.edges(), it),
                    Expand::Transparent => canvas::paint_checker(&mut marks.as_mut(), canvas, img, it),
                }
            }
            for o in &self.doc.state.objects[..split] {
                o.render(&mut marks.as_mut(), it, self.doc.base());
            }
            self.cache.marks = Some((marks_key, marks));
        }
        if let Some((_, marks)) = &self.cache.marks {
            px.data_mut().copy_from_slice(marks.data());
        }

        for o in &self.doc.state.objects[split..] {
            o.render(px, it, self.doc.base());
        }
        if let Some(d) = &self.draft {
            d.render(px, it, self.doc.base());
        }
        // Marks show only where the copy will have them: on the canvas, and
        // while cropping on the whole screenshot too (the crop dims the rest).
        let device = |r: Rect| {
            let (x0, y0) = (it.sx as f64 * r.x + it.tx as f64, it.sy as f64 * r.y + it.ty as f64);
            let (x1, y1) = (it.sx as f64 * r.right() + it.tx as f64, it.sy as f64 * r.bottom() + it.ty as f64);
            [x0, y0, x1, y1].map(|v| v.round() as i32)
        };
        let keep = if self.tool == Tool::Crop { vec![device(img), device(canvas)] } else { vec![device(canvas)] };
        canvas::restore_outside(px, backdrop, &keep);
        if let Drag::CloneSource { r, .. } = self.drag {
            self.draw_outline(px, r, t);
            self.size_pill(px, r, t);
        }
        self.draw_crop(px, t);
        self.draw_selection(px, t);
        let caret = self.caret_on();
        self.draw_text_box(px, t, caret);

        let st = Status {
            tool: self.tool,
            filled: self.filled,
            color: self.color,
            size: self.size_tool().has_size().then(|| self.size()),
            can_undo: self.doc.can_undo(),
            can_redo: self.doc.can_redo(),
            can_raise: self.selected.is_some_and(|i| self.doc.restack_target(i, true, false).is_some()),
            can_lower: self.selected.is_some_and(|i| self.doc.restack_target(i, false, false).is_some()),
            palette: self.palette,
            custom: self.custom,
            enter: self.after.enter,
            close: self.after.close,
            options: self.options(),
        };
        self.toolbar.draw(px, t, &st, self.hover);
        let tooltip = self.tooltip_on();
        let hint = self.hint_now();
        // A tooltip and the emoji chooser say more than the hint, and stand where it would.
        if let Some((text, alpha)) = hint.as_ref().filter(|_| !tooltip && self.emoji_grid.is_none()) {
            self.draw_hint(px, text, *alpha, t);
        }
        if tooltip
            && let Some(item) = self.hover
            && let Some((_, r)) = self.toolbar.item_at(self.mouse.0, self.mouse.1, st.options.as_ref().map(|o| o.bar()))
        {
            let tip = item.tooltip(&st);
            if let super::toolbar::Item::Opt(_) = item {
                // Left of the options bar, kept on screen.
                let w = crate::ui::text::width(&tip, 12.5, crate::ui::text::Weight::Regular) as f64 + 24.0;
                let x = (st.options.as_ref().map_or(self.win.0, |o| self.toolbar.opts_bounds(o.bar()).x) - 12.0 - w / 2.0).max(w / 2.0 + 4.0);
                paint::pill(px, &tip, x as f32, (r.center().1 - 14.0) as f32, 12.5, t);
            } else {
                paint::pill(px, &tip, r.center().0 as f32, (self.toolbar.bounds().y - 38.0) as f32, 12.5, t);
            }
        }
        if let Some(hover) = self.emoji_grid {
            self.grid().draw(px, self.emoji, hover, t);
        }
        if let Some(super::toolbar::Options::Text { look, .. }) = &st.options
            && let Some(f) = &mut self.fonts
        {
            let current = crate::ui::text::families().iter().find(|n| **n == look.font).map(String::as_str);
            f.draw(px, current, t);
        }
        if let Some((msg, _)) = &self.toast {
            paint::pill(px, msg, (self.win.0 / 2.0) as f32, 14.0, 13.0, t);
        }
        self.cache.shown = Shown { caret, tooltip, toast: self.toast.is_some(), hint: hint_level(hint.map(|(_, a)| a)) };
    }

    /// Faded text just above the toolbar, on a soft band so any screenshot
    /// behind it stays readable; two lines if one does not fit.
    fn draw_hint(&self, px: &mut PixmapMut, text: &str, alpha: f32, t: Transform) {
        use crate::ui::text::{self, Weight};
        const SIZE: f32 = 14.0;
        let room = (self.win.0 - 40.0) as f32;
        let lines: Vec<String> = if text::width(text, SIZE, Weight::Regular) <= room {
            vec![text.into()]
        } else {
            let parts: Vec<&str> = text.split("  ·  ").collect();
            let half = parts.len().div_ceil(2);
            vec![parts[..half].join("  ·  "), parts[half..].join("  ·  ")]
        };
        let lh = text::line_height(SIZE);
        let w = lines.iter().map(|l| text::width(l, SIZE, Weight::Regular)).fold(0.0, f32::max) + 24.0;
        let h = lh * lines.len() as f32 + 10.0;
        let bar = self.toolbar.bounds();
        let (cx, y) = (bar.center().0 as f32, bar.y as f32 - 10.0 - h);
        paint::fill(px, paint::rrect(cx - w / 2.0, y, w, h, 8.0), rgba(10, 10, 14, (alpha * 205.0) as u8), t);
        for (i, l) in lines.iter().enumerate() {
            let lw = text::width(l, SIZE, Weight::Regular);
            paint::label(px, l, cx - lw / 2.0, y + 5.0 + lh * i as f32, SIZE, Weight::Regular, paint::with_alpha(paint::TEXT, alpha * 0.8), t);
        }
    }

    fn render_backdrop(&self, w: u32, h: u32, scale: f64, t: Transform, it: Transform) -> Option<Pixmap> {
        let mut b = Pixmap::new(w, h)?;
        let mut px = b.as_mut();
        px.fill(paint::WINDOW_BG);
        // What shows: the canvas, or while cropping the whole screenshot. The
        // shadow lies under it, and the screenshot shows only inside it.
        let shown = if self.tool == Tool::Crop { self.doc.image_rect() } else { self.doc.canvas() };
        let img = self.rect_to_scene(shown);
        for i in 1..=5 {
            let d = i as f32 * 2.0;
            let (x, y, w, h) = (img.x as f32 - d, img.y as f32 - d + 3.0, img.w as f32 + 2.0 * d, img.h as f32 + 2.0 * d);
            paint::fill(&mut px, paint::rrect(x, y, w, h, d), rgba(0, 0, 0, 18), t);
        }
        let pixel_peeping = self.view_scale() * scale >= 2.0;
        let quality = if pixel_peeping { FilterQuality::Nearest } else { FilterQuality::Bicubic };
        if let Some(r) = shown.intersect(&self.doc.image_rect()).and_then(Rect::to_skia) {
            let shader = Pattern::new(self.doc.base().as_ref(), SpreadMode::Pad, quality, 1.0, Transform::identity());
            px.fill_rect(r, &Paint { shader, anti_alias: false, ..Paint::default() }, it, None);
        }
        Some(b)
    }

    /// A dashed outline around an image-space rectangle.
    fn draw_outline(&self, px: &mut PixmapMut, r: Rect, t: Transform) {
        let s = self.rect_to_scene(r);
        if let (Some(p), dash) = (paint::rrect(s.x as f32, s.y as f32, s.w as f32, s.h as f32, 0.0), tiny_skia::StrokeDash::new(vec![5.0, 4.0], 0.0)) {
            let stroke = tiny_skia::Stroke { width: 1.25, dash, ..Default::default() };
            px.stroke_path(&p, &paint::paint(paint::ACCENT), &stroke, t, None);
        }
    }

    /// "W × H" (image pixels) above an image-space rectangle.
    fn size_pill(&self, px: &mut PixmapMut, r: Rect, t: Transform) {
        let s = self.rect_to_scene(r);
        let label = format!("{} × {}", r.w.round(), r.h.round());
        paint::pill(px, &label, s.center().0 as f32, (s.y - 34.0).max(4.0) as f32, 12.0, t);
    }

    /// `t` turned with `o`, for drawing in scene px round it.
    fn turned(&self, o: &Object, t: Transform) -> Transform {
        let (cx, cy) = self.to_scene(o.pivot());
        t.pre_rotate_at(o.angle as f32, cx as f32, cy as f32)
    }

    fn draw_selection(&self, px: &mut PixmapMut, t: Transform) {
        if let Some(o) = self.selected_obj()
            && o.shape.outlined_when_selected()
        {
            self.draw_outline(px, o.local_bounds(), self.turned(o, t));
        }
        // Bottom-most first, so the topmost handle is drawn on top.
        for i in self.with_handles().into_iter().rev() {
            for (_, hp) in self.handles_of(i) {
                draw_handle(px, self.to_scene(hp), t);
            }
        }
    }

    fn draw_crop(&self, px: &mut PixmapMut, t: Transform) {
        // Out of the crop tool the crop is applied: the view shows only the canvas.
        if self.doc.state.crop.is_none() || self.tool != Tool::Crop {
            return;
        }
        let c = self.doc.canvas();
        let img = self.rect_to_scene(self.doc.image_rect());
        let cs = self.rect_to_scene(c);
        let shade = rgba(10, 10, 14, 170);
        // The screenshot outside the crop; the crop may reach past it.
        for r in [
            Rect::new(img.x, img.y, img.w, cs.y - img.y),
            Rect::new(img.x, cs.bottom(), img.w, img.bottom() - cs.bottom()),
            Rect::new(img.x, cs.y, cs.x - img.x, cs.h),
            Rect::new(cs.right(), cs.y, img.right() - cs.right(), cs.h),
        ]
        .into_iter()
        .filter_map(|r| r.intersect(&img))
        {
            paint::fill(px, paint::rrect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, 0.0), shade, t);
        }
        paint::stroke(px, paint::rrect(cs.x as f32, cs.y as f32, cs.w as f32, cs.h as f32, 0.0), paint::WHITE, 1.5, t);
        if self.tool == Tool::Crop {
            for (_, p) in super::doc::box_handles(c) {
                draw_handle(px, self.to_scene(p), t);
            }
            self.size_pill(px, c, t);
        }
    }

    /// While typing: a faint box shows where the text lives (even while it is
    /// empty), plus the blinking caret.
    fn draw_text_box(&self, px: &mut PixmapMut, t: Transform, caret: bool) {
        use crate::ui::text;
        let Some(o) = self.editing.and_then(|i| self.doc.state.objects.get(i)) else { return };
        let super::doc::Shape::Text { pos, text: s, bubble, look } = &o.shape else { return };
        let face = look.face();
        let last = s.rsplit('\n').next().unwrap_or("");
        let lines = s.split('\n').count() as f64;
        let size = o.size;
        let lh = text::line_height(size as f32) as f64;
        let x = pos.0 + text::width(last, size as f32, face) as f64 + size * 0.05;
        let baseline = pos.1 + text::ascent(size as f32, face) as f64 + lh * (lines - 1.0);
        // Box and caret turn with the text.
        let t = self.turned(o, t);
        let b = o.local_bounds();
        let r = self.rect_to_scene(Rect::from_points((b.x, b.y), (b.right().max(x), b.bottom()))).inflate(TEXT_BOX_PAD);
        paint::stroke(px, paint::rrect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, 4.0), paint::with_alpha(paint::ACCENT, 0.8), 1.0, t);
        if caret {
            let (up, down) = text::caret_span(size as f32, face);
            let (sx, sy) = self.to_scene((x, baseline - up as f64));
            let h = (up + down) as f64 * self.view_scale();
            let ink = if bubble.is_some() { super::doc::contrast(o.color) } else { o.color };
            paint::fill(px, paint::rrect(sx as f32, sy as f32, 2.0, h as f32, 1.0), ink, t);
        }
    }
}

/// How far (logical px) the box round the text being typed stands off its
/// letters; a text's corner handles sit on it.
pub(super) const TEXT_BOX_PAD: f64 = 6.0;

fn draw_handle(px: &mut PixmapMut, (x, y): Pt, t: Transform) {
    let c = paint::circle(x as f32, y as f32, HANDLE_R as f32);
    paint::fill(px, c.clone(), paint::WHITE, t);
    paint::stroke(px, c, paint::ACCENT, 2.0, t);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Button, Input, Keysym, Mods, Scene};

    fn editor() -> Editor {
        let mut img = Pixmap::new(400, 300).unwrap();
        for (i, p) in img.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p.copy_from_slice(&[(i % 400) as u8, (i / 400) as u8, 90, 255]);
        }
        let mut ed = Editor::new(img, 1.0, None, &crate::config::Config::default());
        ed.resized(600.0, 460.0);
        ed
    }

    fn frame(ed: &mut Editor) -> Pixmap {
        let mut px = Pixmap::new(750, 575).unwrap();
        ed.draw(&mut px.as_mut(), &View { scale: 1.25, ..View::default() });
        px
    }

    fn drag(ed: &mut Editor, tool: char, a: (f64, f64), b: (f64, f64)) {
        let m = Mods::default();
        ed.key(Keysym::from_char(tool), None, m);
        ed.input(Input::Press { x: a.0, y: a.1, button: Button::Left }, m);
        ed.input(Input::Move { x: (a.0 + b.0) / 2.0, y: (a.1 + b.1) / 2.0 }, m);
        ed.input(Input::Move { x: b.0, y: b.1 }, m);
        ed.input(Input::Release { x: b.0, y: b.1, button: Button::Left }, m);
    }

    #[test]
    fn cached_frames_match_a_fresh_render() {
        let mut ed = editor();
        drag(&mut ed, 'r', (150.0, 100.0), (300.0, 200.0));
        drag(&mut ed, 'a', (120.0, 250.0), (380.0, 150.0));
        frame(&mut ed); // fills the caches
        // Move the rectangle (drawn live mid-drag), then paint from cache.
        drag(&mut ed, 'v', (150.0, 150.0), (200.0, 180.0));
        ed.input(Input::Key { sym: Keysym::bracketright, text: None }, Mods::default());
        let cached = frame(&mut ed);

        let mut fresh = editor();
        fresh.doc = ed.doc.clone();
        fresh.selected = ed.selected;
        fresh.tool = ed.tool;
        fresh.sizes = ed.sizes;
        fresh.toast = ed.toast.clone();
        let fresh_px = frame(&mut fresh);
        if let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") {
            cached.save_png(format!("{dir}/cache_a.png")).unwrap();
            fresh_px.save_png(format!("{dir}/cache_b.png")).unwrap();
        }
        assert!(cached.data() == fresh_px.data(), "the cache served a stale frame");
    }

    #[test]
    fn clone_tool_pastes_a_selected_copy() {
        let mut ed = editor();
        drag(&mut ed, 'k', (150.0, 100.0), (250.0, 160.0));
        let o = &ed.doc.state.objects;
        assert_eq!(o.len(), 1);
        assert!(matches!(o[0].shape, crate::editor::doc::Shape::Image { .. }));
        assert_eq!(ed.selected, Some(0), "a fresh clone is selected, ready to drag");
        drag(&mut ed, 'r', (100.0, 300.0), (200.0, 350.0));
        assert_eq!(ed.selected, Some(1), "a fresh mark is selected too");
    }
}
