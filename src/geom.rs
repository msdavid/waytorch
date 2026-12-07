//! Geometry in the compositor's global logical space, and turning per-monitor
//! captures into one image.

use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `p` moved so the box from `a` to it is square (the longer side wins),
/// staying in `p`'s quadrant: Shift while dragging a box.
pub fn square_to(a: (f64, f64), p: (f64, f64)) -> (f64, f64) {
    let side = (p.0 - a.0).abs().max((p.1 - a.1).abs());
    (a.0 + side * (p.0 - a.0).signum(), a.1 + side * (p.1 - a.1).signum())
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// The rectangle spanned by two corners, in any order.
    pub fn from_points(a: (f64, f64), b: (f64, f64)) -> Self {
        Self::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        (r > x && b > y).then(|| Rect::new(x, y, r - x, b - y))
    }

    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }

    pub fn inflate(&self, d: f64) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    pub fn translate(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn to_skia(self) -> Option<tiny_skia::Rect> {
        tiny_skia::Rect::from_xywh(self.x as f32, self.y as f32, self.w as f32, self.h as f32)
    }
}

/// One monitor's frozen contents: `rect` is where it sits in logical space,
/// `image` is upright and at the monitor's native pixel density.
pub struct Shot {
    pub name: String,
    pub rect: Rect,
    pub image: Pixmap,
}

impl Shot {
    /// Physical pixels per logical unit (1.25 on a 4K panel at 125 %).
    pub fn scale(&self) -> f64 {
        self.image.width() as f64 / self.rect.w
    }
}

/// The bounding box of every monitor.
pub fn desktop(shots: &[Shot]) -> Rect {
    shots.iter().map(|s| s.rect).reduce(|a, b| a.union(&b)).unwrap_or_default()
}

/// Cut `region` (logical) out of the monitors it touches. The result uses the
/// highest pixel density among them, so nothing is downscaled; areas no
/// monitor covers stay transparent.
pub fn compose(shots: &[Shot], region: Rect) -> Option<Pixmap> {
    let hits: Vec<&Shot> = shots.iter().filter(|s| s.rect.intersect(&region).is_some()).collect();
    let scale = hits.iter().map(|s| s.scale()).fold(0.0, f64::max);
    if hits.is_empty() || scale <= 0.0 {
        return None;
    }
    let mut out = Pixmap::new(((region.w * scale).round() as u32).max(1), ((region.h * scale).round() as u32).max(1))?;
    for shot in hits {
        let k = scale / shot.scale();
        let tx = (shot.rect.x - region.x) * scale;
        let ty = (shot.rect.y - region.y) * scale;
        if (k - 1.0).abs() < 1e-6 {
            // Same density: a pixel-exact copy, no resampling blur.
            let paint = PixmapPaint { quality: FilterQuality::Nearest, ..Default::default() };
            out.draw_pixmap(tx.round() as i32, ty.round() as i32, shot.image.as_ref(), &paint, Transform::identity(), None);
        } else {
            let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
            let t = Transform::from_row(k as f32, 0.0, 0.0, k as f32, tx as f32, ty as f32);
            out.draw_pixmap(0, 0, shot.image.as_ref(), &paint, t, None);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    fn shot(x: f64, y: f64, lw: f64, lh: f64, scale: f64, c: Color) -> Shot {
        let mut image = Pixmap::new((lw * scale) as u32, (lh * scale) as u32).unwrap();
        image.fill(c);
        Shot { name: String::new(), rect: Rect::new(x, y, lw, lh), image }
    }

    fn px(p: &Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
        let c = p.pixel(x, y).unwrap();
        (c.red(), c.green(), c.blue(), c.alpha())
    }

    #[test]
    fn crop_inside_one_monitor_is_native_resolution() {
        let shots = [shot(100.0, 0.0, 200.0, 100.0, 1.25, Color::from_rgba8(0, 0, 255, 255))];
        let img = compose(&shots, Rect::new(120.0, 10.0, 40.0, 20.0)).unwrap();
        assert_eq!((img.width(), img.height()), (50, 25));
        assert_eq!(px(&img, 25, 12), (0, 0, 255, 255));
    }

    #[test]
    fn region_across_mixed_scales_uses_highest_density() {
        // Left monitor at 1.0, right at 1.25, offset vertically like a real desk.
        let shots = [shot(0.0, 50.0, 100.0, 100.0, 1.0, Color::from_rgba8(255, 0, 0, 255)), shot(100.0, 0.0, 100.0, 200.0, 1.25, Color::from_rgba8(0, 255, 0, 255))];
        let img = compose(&shots, Rect::new(80.0, 0.0, 40.0, 100.0)).unwrap();
        assert_eq!((img.width(), img.height()), (50, 125));
        assert_eq!(px(&img, 10, 100), (255, 0, 0, 255)); // left monitor
        assert_eq!(px(&img, 40, 100), (0, 255, 0, 255)); // right monitor
        assert_eq!(px(&img, 10, 10).3, 0); // above the left monitor: nothing
    }

    #[test]
    fn region_outside_every_monitor_is_none() {
        let shots = [shot(0.0, 0.0, 10.0, 10.0, 1.0, Color::BLACK)];
        assert!(compose(&shots, Rect::new(20.0, 20.0, 5.0, 5.0)).is_none());
    }

    #[test]
    fn rect_helpers() {
        let r = Rect::from_points((10.0, 20.0), (0.0, 5.0));
        assert_eq!(r, Rect::new(0.0, 5.0, 10.0, 15.0));
        assert!(r.contains(0.0, 5.0) && !r.contains(10.0, 5.0));
        assert_eq!(r.intersect(&Rect::new(5.0, 0.0, 100.0, 10.0)), Some(Rect::new(5.0, 5.0, 5.0, 5.0)));
    }
}
