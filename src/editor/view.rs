//! Where the image sits in the window: fit, zoom, pan, and the conversions
//! between image pixels and scene (logical window) coordinates.

use tiny_skia::Transform;

use super::doc::Pt;
use super::{Editor, MARGIN, toolbar};
use crate::geom::Rect;

impl Editor {
    pub(super) fn canvas_area(&self) -> Rect {
        let bottom = toolbar::HEIGHT + toolbar::MARGIN * 2.0;
        Rect::new(MARGIN, MARGIN, (self.win.0 - MARGIN * 2.0).max(1.0), (self.win.1 - MARGIN - bottom).max(1.0))
    }

    /// Logical pixels per image pixel.
    pub(super) fn view_scale(&self) -> f64 {
        let area = self.canvas_area();
        let (iw, ih) = (self.doc.base().width() as f64, self.doc.base().height() as f64);
        let fit = (area.w / iw).min(area.h / ih).min(1.0 / self.img_scale);
        self.zoom.map_or(fit, |z| z / self.img_scale)
    }

    /// Image (0,0) in scene coordinates.
    fn view_origin(&self) -> (f64, f64) {
        let s = self.view_scale();
        let area = self.canvas_area();
        let (w, h) = (self.doc.base().width() as f64 * s, self.doc.base().height() as f64 * s);
        let (cx, cy) = area.center();
        (cx - w / 2.0 + self.pan.0, cy - h / 2.0 + self.pan.1)
    }

    pub(super) fn to_image(&self, x: f64, y: f64) -> Pt {
        let s = self.view_scale();
        let o = self.view_origin();
        ((x - o.0) / s, (y - o.1) / s)
    }

    pub(super) fn to_scene(&self, p: Pt) -> Pt {
        let s = self.view_scale();
        let o = self.view_origin();
        (o.0 + p.0 * s, o.1 + p.1 * s)
    }

    /// An image-space rectangle in scene coordinates.
    pub(super) fn rect_to_scene(&self, r: Rect) -> Rect {
        Rect::from_points(self.to_scene((r.x, r.y)), self.to_scene((r.right(), r.bottom())))
    }

    pub(super) fn image_transform(&self) -> Transform {
        let s = self.view_scale() as f32;
        let o = self.view_origin();
        Transform::from_row(s, 0.0, 0.0, s, o.0 as f32, o.1 as f32)
    }

    /// Logical pixels → image pixels.
    pub(super) fn img_len(&self, logical: f64) -> f64 {
        logical / self.view_scale()
    }

    pub(super) fn zoom_at(&mut self, factor: f64, at: (f64, f64)) {
        let before = self.to_image(at.0, at.1);
        let z = (self.view_scale() * self.img_scale * factor).clamp(0.05, 16.0);
        self.zoom = Some(z);
        let after = self.to_scene(before);
        self.pan.0 += at.0 - after.0;
        self.pan.1 += at.1 - after.1;
    }
}
