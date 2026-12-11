//! The document: the captured image plus annotation objects on top. Objects
//! live in image pixels and stay editable until export flattens them.

use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

use tiny_skia::{Color, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pattern, Pixmap, PixmapMut, PixmapPaint, SpreadMode, Stroke, Transform};

use super::canvas::Edges;
use crate::config::{ArrowKind, Expand, TextLook};
use crate::geom::Rect;
use crate::ui::paint::{self, fill, stroke};
use crate::ui::text::{self, Weight};

pub type Pt = (f64, f64);

#[derive(Clone, Debug)]
pub enum Shape {
    Pencil(Vec<Pt>),
    Marker(Vec<Pt>),
    Line(Pt, Pt),
    /// From `a` to `b`. `bend` is how far a curved arrow's middle stands off
    /// the straight line, as a fraction of its length (left of a→b is +).
    Arrow {
        a: Pt,
        b: Pt,
        kind: ArrowKind,
        bend: f64,
    },
    Rect {
        r: Rect,
        filled: bool,
    },
    Ellipse {
        r: Rect,
        filled: bool,
    },
    /// `pos` is the top-left of the first line.
    /// With `bubble`, the text sits in a filled speech bubble; `look` is
    /// its font and how far it imitates captured text.
    Text {
        pos: Pt,
        text: String,
        bubble: Option<Bubble>,
        look: TextLook,
    },
    /// A numbered bubble at `c`, with or without a tail.
    Counter {
        c: Pt,
        n: u32,
        tail: Option<Tail>,
    },
    Pixelate(Rect),
    /// A picture drawn to fill `r`: a copy of part of the screenshot
    /// (`framed`: outlined while selected, so it reads apart from its source)
    /// or an imported image. The object's size is a border; 0 draws none.
    Image {
        r: Rect,
        image: Arc<Pixmap>,
        framed: bool,
    },
    /// Bundled emoji `index` (see `emoji.rs`), drawn to fill `r`.
    Emoji {
        r: Rect,
        index: usize,
    },
}

impl Shape {
    /// Pictures and emoji: resizing keeps their proportions.
    pub fn keeps_aspect(&self) -> bool {
        matches!(self, Shape::Image { .. } | Shape::Emoji { .. })
    }

    /// Selected marks show only their handles. A pasted region is screenshot
    /// pixels on screenshot pixels, so it also needs an outline to be seen.
    pub fn outlined_when_selected(&self) -> bool {
        matches!(self, Shape::Image { framed: true, .. })
    }

    /// Shapes that can turn (a turned clone's pixels blur a little). Not
    /// lines and arrows, which point already, nor bubbles, steps and
    /// pixelation, which stay square to the screen.
    pub fn rotates(&self) -> bool {
        matches!(self, Shape::Rect { .. } | Shape::Ellipse { .. } | Shape::Image { .. } | Shape::Emoji { .. } | Shape::Text { bubble: None, .. })
    }
}

#[derive(Clone, Debug)]
pub struct Object {
    pub shape: Shape,
    pub color: Color,
    /// Stroke width, or font size for text, or bubble radius for counters.
    pub size: f64,
    /// Degrees, clockwise on screen, around [`Object::pivot`]. The shape's
    /// own coordinates stay unturned. Only shapes that [`Shape::rotates`].
    pub angle: f64,
}

/// What dragging a handle changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    /// Endpoint 0 or 1 of a line or arrow.
    End(u8),
    /// Box corner/edge: x side (-1 left, 0 none, 1 right) and y side.
    Box(i8, i8),
    /// Turns the object; it stands above it.
    Rotate,
    /// Where a counter's tail points.
    Tip,
    /// The middle of a curved arrow.
    Bend,
}

impl Object {
    /// What the object turns around: a box's centre, or where a text
    /// starts, so typing does not move it.
    pub fn pivot(&self) -> Pt {
        match &self.shape {
            Shape::Text { pos, .. } => *pos,
            s => box_rect(s).map_or((0.0, 0.0), |r| r.center()),
        }
    }

    /// Image point `p` in the object's own, unturned coordinates.
    pub fn local(&self, p: Pt) -> Pt {
        if self.angle == 0.0 { p } else { turn(p, self.pivot(), -self.angle) }
    }

    /// A point in the object's own coordinates, on the image.
    pub fn world(&self, p: Pt) -> Pt {
        if self.angle == 0.0 { p } else { turn(p, self.pivot(), self.angle) }
    }

    /// Bounds in image pixels, including stroke width; around the turned
    /// object if it is turned.
    pub fn bounds(&self) -> Rect {
        let r = self.local_bounds();
        if self.angle == 0.0 {
            return r;
        }
        let pts = [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())].map(|p| self.world(p));
        points_bounds(&pts)
    }

    /// Bounds in the object's own, unturned coordinates.
    pub fn local_bounds(&self) -> Rect {
        let pad = self.size / 2.0;
        match &self.shape {
            Shape::Pencil(p) | Shape::Marker(p) => points_bounds(p).inflate(pad),
            Shape::Line(a, b) => Rect::from_points(*a, *b).inflate(pad),
            Shape::Arrow { a, b, kind, bend } => {
                let r = Rect::from_points(*a, *b);
                let r = if *kind == ArrowKind::Curved { r.union(&Rect::from_points(curve_control(*a, *b, *bend), *a)) } else { r };
                r.inflate(pad + arrow_reach(self).max(arrow_head(self.size).0 / 2.0))
            }
            Shape::Rect { r, filled } | Shape::Ellipse { r, filled } => {
                if *filled {
                    *r
                } else {
                    r.inflate(pad)
                }
            }
            Shape::Text { pos, text, bubble, look } => match (bubble, self.bubble_box()) {
                (Some(b), Some(bx)) => {
                    let with_tail = b.tip(bx).map_or(bx, |p| bx.union(&Rect::new(p.0, p.1, 0.0, 0.0)));
                    with_tail.inflate(self.size * BUBBLE_OUTLINE)
                }
                _ => text_rect(*pos, text, self.size, look),
            },
            Shape::Counter { c, tail, .. } => {
                let reach = tail.map_or(1.0, |t| t.len);
                let r = self.size * (reach + OUTLINE);
                Rect::new(c.0 - r, c.1 - r, r * 2.0, r * 2.0)
            }
            Shape::Image { r, .. } => r.inflate(self.size / 2.0),
            Shape::Pixelate(r) | Shape::Emoji { r, .. } => *r,
        }
    }

    /// Where a text's letters sit, in its own coordinates; None for other
    /// objects.
    pub fn text_area(&self) -> Option<Rect> {
        match &self.shape {
            Shape::Text { pos, text, look, .. } => Some(text_rect(*pos, text, self.size, look)),
            _ => None,
        }
    }

    /// The box of a speech bubble (without its tail); None for other objects.
    fn bubble_box(&self) -> Option<Rect> {
        match &self.shape {
            Shape::Text { bubble: Some(b), .. } => Some(b.rect(self.text_area()?, self.size)),
            _ => None,
        }
    }

    /// Whether (x, y) touches the object; `slop` is extra reach in image px.
    pub fn hit(&self, x: f64, y: f64, slop: f64) -> bool {
        let (x, y) = self.local((x, y));
        let reach = self.size / 2.0 + slop;
        match &self.shape {
            Shape::Pencil(p) | Shape::Marker(p) => p.windows(2).any(|w| seg_dist((x, y), w[0], w[1]) <= reach) || p.first().is_some_and(|q| dist((x, y), *q) <= reach),
            Shape::Line(a, b) => seg_dist((x, y), *a, *b) <= reach,
            Shape::Arrow { a, b, kind: ArrowKind::Curved, bend } => {
                let pts = curve_points(*a, curve_control(*a, *b, *bend), *b, 24);
                pts.windows(2).any(|w| seg_dist((x, y), w[0], w[1]) <= reach.max(arrow_reach(self)))
            }
            Shape::Arrow { a, b, .. } => seg_dist((x, y), *a, *b) <= reach.max(arrow_reach(self)),
            Shape::Rect { r, filled } => {
                if *filled {
                    r.inflate(slop).contains(x, y)
                } else {
                    r.inflate(reach).contains(x, y) && !r.inflate(-reach).contains(x, y)
                }
            }
            Shape::Ellipse { r, filled } => {
                let (cx, cy) = r.center();
                let (rx, ry) = (r.w / 2.0, r.h / 2.0);
                if rx < 1.0 || ry < 1.0 {
                    return r.inflate(reach).contains(x, y);
                }
                // Normalised radius; approximate distance to the outline.
                let d = (((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)).sqrt();
                if *filled { d <= 1.0 + slop / rx.min(ry) } else { (d - 1.0).abs() * rx.min(ry) <= reach }
            }
            Shape::Counter { c, tail, .. } => dist((x, y), *c) <= self.size + slop || tail.is_some_and(|t| seg_dist((x, y), *c, t.tip(*c, self.size)) <= self.size * 0.3 + slop),
            _ => self.local_bounds().inflate(slop).contains(x, y),
        }
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        let m = |p: &mut Pt| {
            p.0 += dx;
            p.1 += dy;
        };
        match &mut self.shape {
            Shape::Pencil(p) | Shape::Marker(p) => p.iter_mut().for_each(m),
            Shape::Line(a, b) | Shape::Arrow { a, b, .. } => {
                m(a);
                m(b);
            }
            Shape::Rect { r, .. } | Shape::Ellipse { r, .. } | Shape::Pixelate(r) | Shape::Image { r, .. } | Shape::Emoji { r, .. } => *r = r.translate(dx, dy),
            Shape::Text { pos, .. } => m(pos),
            Shape::Counter { c, .. } => m(c),
        }
    }

    /// The handles this object offers, with their positions.
    pub fn handles(&self) -> Vec<(Handle, Pt)> {
        match &self.shape {
            Shape::Arrow { a, b, kind: ArrowKind::Curved, bend } => {
                vec![(Handle::End(0), *a), (Handle::End(1), *b), (Handle::Bend, curve_apex(*a, *b, *bend))]
            }
            Shape::Line(a, b) | Shape::Arrow { a, b, .. } => vec![(Handle::End(0), *a), (Handle::End(1), *b)],
            // At the tail's tip; a hidden tail's handle waits on the rim.
            Shape::Counter { c, tail, .. } => {
                let at = match tail {
                    Some(t) => t.tip(*c, self.size),
                    None => polar(*c, self.size, Tail::DEFAULT.angle),
                };
                vec![(Handle::Tip, at)]
            }
            // A hidden tail's handle waits at the bottom edge.
            Shape::Text { bubble: Some(b), .. } => {
                let bx = self.bubble_box().expect("a bubble");
                vec![(Handle::Tip, b.tip(bx).unwrap_or((bx.x + self.size, bx.bottom())))]
            }
            // Plain text: its corners scale the font.
            Shape::Text { bubble: None, .. } => {
                let r = self.text_area().expect("text");
                box_handles(r).into_iter().filter(|(h, _)| matches!(h, Handle::Box(sx, sy) if *sx != 0 && *sy != 0)).map(|(h, p)| (h, self.world(p))).collect()
            }
            s => box_rect(s).map(box_handles).unwrap_or_default().into_iter().map(|(h, p)| (h, self.world(p))).collect(),
        }
    }

    /// A plain text's corner dragged to (x, y): the font size that fits and
    /// where the text then starts, with the opposite corner held still.
    fn scaled_text(&self, sx: i8, sy: i8, x: f64, y: f64) -> Option<(Pt, f64)> {
        let (Shape::Text { pos, .. }, Some(r0)) = (&self.shape, self.text_area()) else { return None };
        let (lx, ly) = self.local((x, y));
        let r = drag_box(r0, sx, sy, lx, ly, true);
        if r0.h <= 0.0 || r.h <= 0.0 {
            return None;
        }
        let size = (self.size * r.h / r0.h).clamp(TEXT_MIN, TEXT_MAX);
        let k = size / self.size;
        let held = (side(r0.x, r0.right(), -sx), side(r0.y, r0.bottom(), -sy));
        let mut at = (held.0 + (pos.0 - held.0) * k, held.1 + (pos.1 - held.1) * k);
        if self.angle != 0.0 {
            // Text turns round where it starts, which just moved: shift it
            // so the held corner stays where it was on screen.
            let (was, now) = (self.world(held), turn(held, at, self.angle));
            at = (at.0 + was.0 - now.0, at.1 + was.1 - now.1);
        }
        Some((at, size))
    }

    /// Where the turning handle of a selected object stands: `gap` image px
    /// above the middle of its top. None if it cannot turn.
    pub fn rotate_handle(&self, gap: f64) -> Option<Pt> {
        if !self.shape.rotates() {
            return None;
        }
        let r = self.local_bounds();
        Some(self.world((r.center().0, r.y - gap)))
    }

    /// Move a handle to (x, y). `start` is the object as it was when the drag
    /// began, so the opposite side stays put.
    pub fn drag_handle(&mut self, start: &Object, h: Handle, x: f64, y: f64) {
        if let (Shape::Text { bubble: None, .. }, Handle::Box(sx, sy)) = (&start.shape, h) {
            if let (Some((at, size)), Shape::Text { pos, .. }) = (start.scaled_text(sx, sy, x, y), &mut self.shape) {
                *pos = at;
                self.size = size;
            }
            return;
        }
        let size = self.size;
        let bubble_box = if h == Handle::Tip { self.bubble_box() } else { None };
        match (&mut self.shape, &start.shape, h) {
            (Shape::Line(a, b) | Shape::Arrow { a, b, .. }, Shape::Line(a0, b0) | Shape::Arrow { a: a0, b: b0, .. }, Handle::End(i)) => {
                (*a, *b) = if i == 0 { ((x, y), *b0) } else { (*a0, (x, y)) };
            }
            (Shape::Arrow { a, b, bend, .. }, _, Handle::Bend) => {
                // How far (x, y) stands left of a→b, in lengths: the inverse of `curve_apex`.
                let (m, n) = (mid(*a, *b), left_normal(*a, *b));
                *bend = ((x - m.0) * n.0 + (y - m.1) * n.1) / (n.0 * n.0 + n.1 * n.1).max(1e-12);
            }
            (Shape::Counter { c, tail, .. }, _, Handle::Tip) => *tail = Tail::to(*c, size, (x, y)),
            (Shape::Text { bubble: Some(b), .. }, _, Handle::Tip) => {
                if let Some(bx) = bubble_box {
                    b.aim(bx, size, (x, y));
                }
            }
            (shape, start_shape, Handle::Box(sx, sy)) => {
                let Some(r0) = box_rect(start_shape) else { return };
                let (lx, ly) = start.local((x, y));
                let mut r = drag_box(r0, sx, sy, lx, ly, shape.keeps_aspect());
                if start.angle != 0.0 {
                    // A turned box turns round its new centre: shift it so
                    // the side held still stays where it was on screen.
                    let held = |r: Rect| (side(r.x, r.right(), -sx), side(r.y, r.bottom(), -sy));
                    let was = start.world(held(r0));
                    let now = turn(held(r), r.center(), start.angle);
                    r = r.translate(was.0 - now.0, was.1 - now.1);
                }
                if let Some(target) = box_rect_mut(shape) {
                    *target = r;
                }
            }
            _ => {}
        }
    }

    /// Feed everything that affects how the object looks into `h`. Two
    /// objects with equal fingerprints render identically, which is what the
    /// editor's render cache relies on.
    pub fn fingerprint(&self, h: &mut impl Hasher) {
        let f = |h: &mut dyn Hasher, v: f64| h.write_u64(v.to_bits());
        let pt = |h: &mut dyn Hasher, p: Pt| {
            f(h, p.0);
            f(h, p.1);
        };
        let rect = |h: &mut dyn Hasher, r: Rect| [r.x, r.y, r.w, r.h].into_iter().for_each(|v| f(h, v));
        std::mem::discriminant(&self.shape).hash(h);
        f(h, self.size);
        f(h, self.angle);
        [self.color.red(), self.color.green(), self.color.blue(), self.color.alpha()].into_iter().for_each(|c| h.write_u32(c.to_bits()));
        match &self.shape {
            Shape::Pencil(p) | Shape::Marker(p) => p.iter().for_each(|&q| pt(h, q)),
            Shape::Line(a, b) => {
                pt(h, *a);
                pt(h, *b);
            }
            Shape::Arrow { a, b, kind, bend } => {
                pt(h, *a);
                pt(h, *b);
                kind.hash(h);
                f(h, *bend);
            }
            Shape::Rect { r, filled } | Shape::Ellipse { r, filled } => {
                rect(h, *r);
                filled.hash(h);
            }
            Shape::Text { pos, text, bubble, look } => {
                pt(h, *pos);
                text.hash(h);
                look.hash(h);
                bubble.map(|b| b.tail.map(|t| (t.0.to_bits(), t.1.to_bits()))).hash(h);
            }
            Shape::Counter { c, n, tail } => {
                pt(h, *c);
                tail.map(|t| (t.angle.to_bits(), t.len.to_bits())).hash(h);
                n.hash(h);
            }
            Shape::Pixelate(r) => rect(h, *r),
            Shape::Image { r, image, framed } => {
                rect(h, *r);
                std::ptr::hash(Arc::as_ptr(image), h);
                framed.hash(h);
            }
            Shape::Emoji { r, index } => {
                rect(h, *r);
                index.hash(h);
            }
        }
    }

    /// Paint onto `px`; `t` maps image pixels to `px` pixels. `base` is the
    /// screenshot, which pixelation samples.
    pub fn render(&self, px: &mut PixmapMut, t: Transform, base: &Pixmap) {
        let t = if self.angle == 0.0 {
            t
        } else {
            let (cx, cy) = self.pivot();
            t.pre_rotate_at(self.angle as f32, cx as f32, cy as f32)
        };
        // Blending in keeps to the screen's pixel grid; turned text cannot.
        if let Shape::Text { look, .. } = &self.shape
            && look.blends()
            && self.angle == 0.0
        {
            return super::blend::draw(self, px, t, base);
        }
        self.render_plain(px, t, base);
    }

    /// [`Self::render`] without a text's blend-in effects.
    pub fn render_plain(&self, px: &mut PixmapMut, t: Transform, base: &Pixmap) {
        let color = self.color;
        let w = self.size as f32;
        match &self.shape {
            Shape::Pencil(p) => stroke(px, polyline(p), color, w, t),
            Shape::Marker(p) => {
                // A highlighter: translucent, so text below stays legible on
                // light and dark screenshots alike (multiply vanishes on dark).
                let mut c = color;
                c.set_alpha(0.4);
                let s = Stroke { width: w, line_cap: LineCap::Square, line_join: LineJoin::Round, ..Stroke::default() };
                if let Some(path) = polyline(p) {
                    px.stroke_path(&path, &paint::paint(c), &s, t, None);
                }
            }
            Shape::Line(a, b) => stroke(px, line(*a, *b), color, w, t),
            Shape::Arrow { a, b, kind, bend } => draw_arrow(px, (*a, *b), *kind, *bend, self.size, color, t),
            Shape::Rect { r, filled } => {
                let path = r.to_skia().map(PathBuilder::from_rect);
                if *filled { fill(px, path, color, t) } else { stroke_join(px, path, color, w, t) }
            }
            Shape::Ellipse { r, filled } => {
                let path = r.to_skia().and_then(PathBuilder::from_oval);
                if *filled { fill(px, path, color, t) } else { stroke(px, path, color, w, t) }
            }
            Shape::Text { pos, text: s, bubble, look } => {
                let face = look.face();
                let color = match (bubble, self.bubble_box()) {
                    (Some(b), Some(bx)) => {
                        b.render(px, bx, self.size, color, t);
                        contrast(color)
                    }
                    _ => color,
                };
                let size = self.size as f32;
                let lh = text::line_height(size);
                let asc = text::ascent(size, face);
                for (i, l) in s.split('\n').enumerate() {
                    let base_y = pos.1 as f32 + asc + lh * i as f32;
                    fill(px, text::line_path(l, size, face, pos.0 as f32, base_y), color, t);
                }
            }
            Shape::Counter { c, n, tail } => {
                let r = self.size as f32;
                let (cx, cy) = (c.0 as f32, c.1 as f32);
                let ring = r * OUTLINE as f32;
                let tail = tail.and_then(|t| t.path(*c, self.size));
                // Bubble and tail share one white outline, then one colour.
                fill(px, paint::circle(cx, cy, r + ring), Color::WHITE, t);
                ringed(px, tail, ring, color, t);
                fill(px, paint::circle(cx, cy, r), color, t);
                let label = n.to_string();
                let mut fs = r * 1.15;
                while text::width(&label, fs, Weight::Bold) > r * 1.5 {
                    fs *= 0.9;
                }
                let tw = text::width(&label, fs, Weight::Bold);
                let base = cy + fs * 0.36;
                fill(px, text::line_path(&label, fs, Weight::Bold, cx - tw / 2.0, base), contrast(color), t);
            }
            Shape::Pixelate(r) => {
                // Fill the rect with the blocks as a pattern: clipped for free,
                // no full-surface mask.
                if let (Some(p), Some(rect)) = (pixelate(base, *r, self.size), r.to_skia()) {
                    let block = pixel_block(self.size) as f32;
                    let place = Transform::from_translate(r.x.floor() as f32, r.y.floor() as f32).pre_scale(block, block);
                    let shader = Pattern::new(p.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, place);
                    px.fill_rect(rect, &Paint { shader, ..Paint::default() }, t, None);
                }
            }
            Shape::Image { r, image, .. } => {
                let sx = r.w as f32 / image.width() as f32;
                let sy = r.h as f32 / image.height() as f32;
                let tt = t.pre_translate(r.x as f32, r.y as f32).pre_scale(sx, sy);
                let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
                px.draw_pixmap(0, 0, image.as_ref().as_ref(), &paint, tt, None);
                // A border only when the size control gives it one.
                if self.size > 0.0 {
                    stroke_join(px, r.to_skia().map(PathBuilder::from_rect), color, w, t);
                }
            }
            Shape::Emoji { r, index } => super::emoji::draw(px, *index, *r, t),
        }
    }
}

/// A counter's white outline, as a fraction of its radius.
const OUTLINE: f64 = 0.12;

/// A counter's tail: which way it points and how far it reaches.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tail {
    /// Radians, y down.
    pub angle: f64,
    /// From the bubble's centre to the tip, in radii, so the tail scales
    /// with the bubble. Kept within [`Tail::MIN_LEN`]..=[`Tail::MAX_LEN`].
    pub len: f64,
}

pub(super) fn polar(c: Pt, len: f64, angle: f64) -> Pt {
    (c.0 + len * angle.cos(), c.1 + len * angle.sin())
}

impl Tail {
    /// A click's tail: short, down and to the left.
    pub const DEFAULT: Tail = Tail { angle: 3.0 * std::f64::consts::FRAC_PI_4, len: 1.85 };
    /// How short and how long a tail may be, in radii.
    const MIN_LEN: f64 = 1.4;
    const MAX_LEN: f64 = 3.5;

    /// The tail that reaches for `p` from a bubble of radius `r` at `c`,
    /// as far as it may; None (no tail) when `p` is inside the bubble.
    pub fn to(c: Pt, r: f64, p: Pt) -> Option<Tail> {
        let d = dist(c, p);
        (d > r).then(|| Tail { angle: (p.1 - c.1).atan2(p.0 - c.0), len: (d / r).clamp(Self::MIN_LEN, Self::MAX_LEN) })
    }

    pub fn tip(self, c: Pt, r: f64) -> Pt {
        polar(c, r * self.len, self.angle)
    }

    /// Two straight sides from the tip, each tangent to the bubble where
    /// it touches it, so the outline runs on without a corner. Closed
    /// across the bubble, which is painted over it.
    fn path(self, c: Pt, r: f64) -> Option<Path> {
        let tip = self.tip(c, r);
        // A tangent from the tip touches the circle acos(r/d) either side
        // of the line to the tip.
        let spread = (1.0 / self.len).acos();
        triangle(polar(c, r, self.angle - spread), tip, polar(c, r, self.angle + spread))
    }
}

/// A speech bubble's white outline, as a fraction of the font size.
const BUBBLE_OUTLINE: f64 = 0.1;

/// The speech bubble around a text. Its tail's tip is kept relative to the
/// bubble's bottom-left corner, so it follows the bubble as the text grows.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Bubble {
    pub tail: Option<Pt>,
}

impl Bubble {
    /// A click's bubble: a short tail at 45°, down and left from its
    /// bottom-left corner (the tail leaves from a point half a font size
    /// inside the corner, so this tip lies on that diagonal).
    pub fn new(size: f64) -> Bubble {
        Bubble { tail: Some((-size * 0.6, size * 0.6)) }
    }

    /// The bubble around text occupying `text`.
    pub fn rect(self, text: Rect, size: f64) -> Rect {
        let (px, py) = (size * 0.5, size * 0.3);
        Rect::new(text.x - px, text.y - py, text.w + 2.0 * px, text.h + 2.0 * py)
    }

    pub fn tip(self, bx: Rect) -> Option<Pt> {
        self.tail.map(|(dx, dy)| (bx.x + dx, bx.bottom() + dy))
    }

    /// Point the tail at `p`, reaching at most four font sizes out of the
    /// bubble; inside the bubble hides it.
    fn aim(&mut self, bx: Rect, size: f64, p: Pt) {
        let q = (p.0.clamp(bx.x, bx.right()), p.1.clamp(bx.y, bx.bottom()));
        let d = dist(q, p);
        if d < 1e-6 {
            self.tail = None;
            return;
        }
        let k = (size * 4.0 / d).min(1.0);
        let p = (q.0 + (p.0 - q.0) * k, q.1 + (p.1 - q.1) * k);
        self.tail = Some((p.0 - bx.x, p.1 - bx.bottom()));
    }

    /// White outline, then the tail and box in `color`: the tail's base is
    /// hidden inside the box, so the two read as one shape.
    fn render(self, px: &mut PixmapMut, bx: Rect, size: f64, color: Color, t: Transform) {
        let radius = (size * 0.6).min(bx.h / 2.0) as f32;
        let ring = (size * BUBBLE_OUTLINE) as f32;
        let rr = |r: Rect, k: f32| paint::rrect(r.x as f32 - k, r.y as f32 - k, r.w as f32 + 2.0 * k, r.h as f32 + 2.0 * k, radius + k);
        let tail = self.tip(bx).filter(|p| !bx.contains(p.0, p.1)).and_then(|tip| {
            // Leave from the nearest point well inside the box.
            let k = (size * 0.5).min(bx.w / 2.0).min(bx.h / 2.0);
            let a = (tip.0.clamp(bx.x + k, bx.right() - k), tip.1.clamp(bx.y + k, bx.bottom() - k));
            let d = dist(a, tip).max(1e-6);
            let (nx, ny) = (-(tip.1 - a.1) / d * size * 0.4, (tip.0 - a.0) / d * size * 0.4);
            triangle((a.0 + nx, a.1 + ny), tip, (a.0 - nx, a.1 - ny))
        });
        fill(px, rr(bx, ring), Color::WHITE, t);
        ringed(px, tail, ring, color, t);
        fill(px, rr(bx, 0.0), color, t);
    }
}

/// Where a text's lines sit, at least a little wide so an empty one shows.
fn text_rect(pos: Pt, text: &str, size: f64, look: &TextLook) -> Rect {
    let (w, h) = text_extent(text, size, look.face());
    Rect::new(pos.0, pos.1, w.max(size * 0.5), h)
}

/// Edge length of one pixelation block for a given tool size.
pub fn pixel_block(size: f64) -> u32 {
    (size.round() as u32).clamp(4, 64)
}

/// Average `r` of `base` into blocks; one output pixel per block.
fn pixelate(base: &Pixmap, r: Rect, size: f64) -> Option<Pixmap> {
    let block = pixel_block(size) as i64;
    let (x0, y0) = (r.x.floor() as i64, r.y.floor() as i64);
    let bw = ((r.right().ceil() as i64 - x0) as f64 / block as f64).ceil() as u32;
    let bh = ((r.bottom().ceil() as i64 - y0) as f64 / block as f64).ceil() as u32;
    let mut out = Pixmap::new(bw.max(1), bh.max(1))?;
    let (iw, ih) = (base.width() as i64, base.height() as i64);
    let src = base.data();
    for by in 0..bh as i64 {
        for bx in 0..bw as i64 {
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for y in (y0 + by * block).max(0)..(y0 + (by + 1) * block).min(ih) {
                for x in (x0 + bx * block).max(0)..(x0 + (bx + 1) * block).min(iw) {
                    let i = ((y * iw + x) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += src[i + c] as u64;
                    }
                    n += 1;
                }
            }
            let i = ((by * bw as i64 + bx) * 4) as usize;
            for (o, a) in out.data_mut()[i..i + 4].iter_mut().zip(acc) {
                // A block entirely off the image (n = 0) stays clear.
                if let Some(v) = a.checked_div(n) {
                    *o = v as u8;
                }
            }
        }
    }
    Some(out)
}

/// Arrow head (length, width) for a stroke width.
fn arrow_head(size: f64) -> (f64, f64) {
    (6.0 + size * 3.0, 4.0 + size * 2.4)
}

/// How far from its line an arrow still counts as hit (beyond half its width).
fn arrow_reach(o: &Object) -> f64 {
    match &o.shape {
        Shape::Arrow { kind: ArrowKind::Tapered, .. } => tapered(o.size).2 * 0.6,
        Shape::Arrow { kind: ArrowKind::Block, .. } => block(o.size).1,
        _ => arrow_head(o.size).1 / 3.0,
    }
}

/// A tapered arrow's half-widths at the tail and at the neck, its head's
/// half-width, and its head's length.
fn tapered(size: f64) -> (f64, f64, f64, f64) {
    ((size * 0.2).max(0.6), 1.0 + size * 0.9, 4.0 + size * 2.0, 8.0 + size * 3.6)
}

/// A block arrow's shaft and head half-widths, head length, and outline width.
fn block(size: f64) -> (f64, f64, f64, f64) {
    (2.0 + size * 1.5, 5.0 + size * 3.2, 7.0 + size * 3.6, (size * 0.5).max(1.5))
}

fn mid(a: Pt, b: Pt) -> Pt {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

/// The normal to the left of a→b, as long as a→b.
fn left_normal(a: Pt, b: Pt) -> (f64, f64) {
    (b.1 - a.1, a.0 - b.0)
}

/// The middle of a curved arrow, `bend` lengths left of the straight line:
/// where its bend handle sits.
fn curve_apex(a: Pt, b: Pt, bend: f64) -> Pt {
    let (m, n) = (mid(a, b), left_normal(a, b));
    (m.0 + n.0 * bend, m.1 + n.1 * bend)
}

/// The control point of the quadratic curve that passes through the apex
/// (a quadratic's middle lies halfway to its control point).
fn curve_control(a: Pt, b: Pt, bend: f64) -> Pt {
    curve_apex(a, b, bend * 2.0)
}

/// `n` + 1 points along the quadratic curve a–c–b.
fn curve_points(a: Pt, c: Pt, b: Pt, n: usize) -> Vec<Pt> {
    (0..=n).map(|i| quad_at(a, c, b, i as f64 / n as f64)).collect()
}

fn quad_at(a: Pt, c: Pt, b: Pt, t: f64) -> Pt {
    let u = 1.0 - t;
    (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)
}

/// The direction from `from` to `to`, and the distance.
fn unit(from: Pt, to: Pt) -> (f64, f64, f64) {
    let len = dist(from, to);
    let d = len.max(1e-6);
    ((to.0 - from.0) / d, (to.1 - from.1) / d, len)
}

/// A filled triangular head with its tip at `tip`, pointing along `u`,
/// shortened to `room`. Returns where the shaft should stop: inside the
/// head, so a round cap never pokes out.
fn plain_head(px: &mut PixmapMut, tip: Pt, u: (f64, f64), room: f64, size: f64, color: Color, t: Transform) -> Pt {
    let (head_len, head_w) = arrow_head(size);
    let hl = head_len.min(room);
    let base = (tip.0 - u.0 * hl, tip.1 - u.1 * hl);
    let hw = head_w / 2.0 * (hl / head_len);
    let tri = triangle(tip, (base.0 - u.1 * hw, base.1 + u.0 * hw), (base.0 + u.1 * hw, base.1 - u.0 * hw));
    // Round the tip a little, like a drawn arrow.
    fill_rounded(px, tri, color, (size as f32 * 0.5).max(1.0), t);
    (tip.0 - u.0 * hl * 0.6, tip.1 - u.1 * hl * 0.6)
}

/// The outline of a straight arrow from `a` to `b`: a shaft narrowing from
/// half-width `w0` at the tail to `w1` at the neck, then a head of half-width
/// `hw` and length `hl` (both shrunk to fit a short arrow).
fn arrow_outline(a: Pt, b: Pt, w0: f64, w1: f64, hw: f64, hl: f64) -> Option<Path> {
    let (ux, uy, len) = unit(a, b);
    let k = (len * 0.6 / hl).min(1.0);
    let (hl, hw) = (hl * k, hw.max(w1) * k.max(0.4));
    let neck = (b.0 - ux * hl, b.1 - uy * hl);
    let at = |p: Pt, w: f64| ((p.0 - uy * w) as f32, (p.1 + ux * w) as f32);
    let mut pb = PathBuilder::new();
    let p = at(a, w0);
    pb.move_to(p.0, p.1);
    for (q, w) in [(neck, w1), (neck, hw)] {
        let p = at(q, w);
        pb.line_to(p.0, p.1);
    }
    pb.line_to(b.0 as f32, b.1 as f32);
    for (q, w) in [(neck, -hw), (neck, -w1), (a, -w0)] {
        let p = at(q, w);
        pb.line_to(p.0, p.1);
    }
    pb.close();
    pb.finish()
}

fn draw_arrow(px: &mut PixmapMut, (a, b): (Pt, Pt), kind: ArrowKind, bend: f64, size: f64, color: Color, t: Transform) {
    let w = size as f32;
    let (ux, uy, len) = unit(a, b);
    match kind {
        ArrowKind::Plain => {
            let end = plain_head(px, b, (ux, uy), len, size, color, t);
            if len > arrow_head(size).0 {
                stroke(px, line(a, end), color, w, t);
            }
        }
        ArrowKind::Double => {
            let end = plain_head(px, b, (ux, uy), len / 2.0, size, color, t);
            let start = plain_head(px, a, (-ux, -uy), len / 2.0, size, color, t);
            if len > arrow_head(size).0 * 2.0 {
                stroke(px, line(start, end), color, w, t);
            }
        }
        ArrowKind::Curved => {
            let c = curve_control(a, b, bend);
            // The head follows the curve's direction where it ends.
            let (tx, ty, _) = unit(c, b);
            let end = plain_head(px, b, (tx, ty), len, size, color, t);
            // Stop the curve where the shaft should end: split it there.
            let cut = 1.0 - (dist(end, b) / (dist(a, c) + dist(c, b)).max(1e-6)).min(1.0);
            let p01 = (a.0 + (c.0 - a.0) * cut, a.1 + (c.1 - a.1) * cut);
            let tip = quad_at(a, c, b, cut);
            let mut pb = PathBuilder::new();
            pb.move_to(a.0 as f32, a.1 as f32);
            pb.quad_to(p01.0 as f32, p01.1 as f32, tip.0 as f32, tip.1 as f32);
            stroke(px, pb.finish(), color, w, t);
        }
        ArrowKind::Tapered => {
            let (w0, w1, hw, hl) = tapered(size);
            fill_rounded(px, arrow_outline(a, b, w0, w1, hw, hl), color, 1.0, t);
        }
        ArrowKind::Block => {
            let (sw, hw, hl, line_w) = block(size);
            stroke_join(px, arrow_outline(a, b, sw, sw, hw, hl), color, line_w as f32, t);
        }
    }
}

fn text_extent(s: &str, size: f64, face: text::Face) -> (f64, f64) {
    let size = size as f32;
    let w = s.split('\n').map(|l| text::width(l, size, face)).fold(0.0f32, f32::max);
    let lines = s.split('\n').count() as f32;
    (w as f64, (text::line_height(size) * lines) as f64)
}

/// White or near-black, whichever reads better on `c`.
pub fn contrast(c: Color) -> Color {
    let l = 0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue();
    if l > 0.62 { Color::from_rgba8(20, 20, 24, 255) } else { Color::WHITE }
}

/// The eight handles of a box: corners and edge midpoints.
pub fn box_handles(r: Rect) -> Vec<(Handle, Pt)> {
    let mut v = Vec::with_capacity(8);
    for sy in -1..=1i8 {
        for sx in -1..=1i8 {
            if sx != 0 || sy != 0 {
                let x = r.x + r.w * (sx as f64 + 1.0) / 2.0;
                let y = r.y + r.h * (sy as f64 + 1.0) / 2.0;
                v.push((Handle::Box(sx, sy), (x, y)));
            }
        }
    }
    v
}

/// `r0` with the side(s) picked by (`sx`, `sy`) moved to (x, y); dragging
/// past the opposite side flips rather than going negative. With
/// `keep_aspect` the result keeps `r0`'s proportions, anchored opposite.
pub fn drag_box(r0: Rect, sx: i8, sy: i8, x: f64, y: f64, keep_aspect: bool) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (r0.x, r0.y, r0.right(), r0.bottom());
    match sx {
        -1 => x0 = x,
        1 => x1 = x,
        _ => {}
    }
    match sy {
        -1 => y0 = y,
        1 => y1 = y,
        _ => {}
    }
    let r = Rect::from_points((x0, y0), (x1, y1));
    if !keep_aspect {
        return r;
    }
    let aspect = r0.w / r0.h.max(1.0);
    let (w, h) = if sx == 0 || (sy != 0 && r.w / r.h > aspect) { (r.h * aspect, r.h) } else { (r.w, r.w / aspect) };
    let ax = if sx < 0 {
        r0.right() - w
    } else if sx > 0 {
        r0.x
    } else {
        r0.center().0 - w / 2.0
    };
    let ay = if sy < 0 {
        r0.bottom() - h
    } else if sy > 0 {
        r0.y
    } else {
        r0.center().1 - h / 2.0
    };
    Rect::new(ax, ay, w, h)
}

fn box_rect(s: &Shape) -> Option<Rect> {
    match s {
        Shape::Rect { r, .. } | Shape::Ellipse { r, .. } | Shape::Pixelate(r) | Shape::Image { r, .. } | Shape::Emoji { r, .. } => Some(*r),
        _ => None,
    }
}

fn box_rect_mut(s: &mut Shape) -> Option<&mut Rect> {
    match s {
        Shape::Rect { r, .. } | Shape::Ellipse { r, .. } | Shape::Pixelate(r) | Shape::Image { r, .. } | Shape::Emoji { r, .. } => Some(r),
        _ => None,
    }
}

fn points_bounds(p: &[Pt]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in p {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if p.is_empty() { Rect::default() } else { Rect::from_points((x0, y0), (x1, y1)) }
}

/// `p` turned `deg` degrees clockwise (on screen) around `c`, as
/// tiny-skia's rotation turns it.
pub fn turn(p: Pt, c: Pt, deg: f64) -> Pt {
    let (s, k) = deg.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * k - dy * s, c.1 + dx * s + dy * k)
}

/// `lo` for side -1, `hi` for 1, the middle for 0.
pub(super) fn side(lo: f64, hi: f64, s: i8) -> f64 {
    match s {
        ..0 => lo,
        0 => (lo + hi) / 2.0,
        _ => hi,
    }
}

/// The font sizes a text's corner handles can reach, image px.
const TEXT_MIN: f64 = 4.0;
const TEXT_MAX: f64 = 400.0;

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

fn polyline(p: &[Pt]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = p.split_first()?;
    pb.move_to(first.0 as f32, first.1 as f32);
    if rest.is_empty() {
        // A click: a dot.
        pb.line_to(first.0 as f32 + 0.01, first.1 as f32);
    }
    for q in rest {
        pb.line_to(q.0 as f32, q.1 as f32);
    }
    pb.finish()
}

fn line(a: Pt, b: Pt) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0 as f32, a.1 as f32);
    pb.line_to(b.0 as f32 + if a == b { 0.01 } else { 0.0 }, b.1 as f32);
    pb.finish()
}

fn triangle(p0: Pt, p1: Pt, p2: Pt) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(p0.0 as f32, p0.1 as f32);
    pb.line_to(p1.0 as f32, p1.1 as f32);
    pb.line_to(p2.0 as f32, p2.1 as f32);
    pb.close();
    pb.finish()
}

/// Fill, with corners rounded by a stroke of width `w` round the edge.
fn fill_rounded(px: &mut PixmapMut, path: Option<Path>, c: Color, w: f32, t: Transform) {
    fill(px, path.clone(), c, t);
    stroke_join(px, path, c, w, t);
}

/// Fill in `c` inside a white ring `ring` wide: a tail sharing its
/// counter's or bubble's outline.
fn ringed(px: &mut PixmapMut, path: Option<Path>, ring: f32, c: Color, t: Transform) {
    stroke_join(px, path.clone(), Color::WHITE, ring * 2.0, t);
    fill(px, path, c, t);
}

/// A part of `src`: `w`×`h` from (x, y), clear where it runs off the edge.
pub(super) fn crop_pixmap(src: &Pixmap, x: i32, y: i32, w: u32, h: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(w, h)?;
    out.draw_pixmap(-x, -y, src.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    Some(out)
}

/// Stroke with butt ends and round joins (crisp box corners).
fn stroke_join(px: &mut PixmapMut, path: Option<Path>, c: Color, w: f32, t: Transform) {
    if let Some(p) = path {
        let s = Stroke { width: w, line_join: LineJoin::Round, ..Stroke::default() };
        px.stroke_path(&p, &paint::paint(c), &s, t, None);
    }
}

/// The objects and crop: one undo snapshot.
#[derive(Clone, Default)]
pub struct State {
    pub objects: Vec<Object>,
    /// Export only this part of the image (image pixels). It may reach past
    /// the screenshot: that grows the canvas.
    pub crop: Option<Rect>,
    /// What fills the canvas past the screenshot.
    pub expand: Expand,
}

#[derive(Clone)]
pub struct Document {
    base: Pixmap,
    /// The screenshot's edge colours, read when first needed.
    edges: OnceLock<Edges>,
    pub state: State,
    undo: VecDeque<State>,
    redo: Vec<State>,
}

const UNDO_LIMIT: usize = 200;

impl Document {
    pub fn new(base: Pixmap, expand: Expand) -> Self {
        let state = State { expand, ..State::default() };
        Document { base, edges: OnceLock::new(), state, undo: VecDeque::new(), redo: Vec::new() }
    }

    /// The screenshot (or opened file) under the objects.
    pub fn base(&self) -> &Pixmap {
        &self.base
    }

    /// Record the current state before changing it.
    pub fn checkpoint(&mut self) {
        self.undo.push_back(self.state.clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    /// Drop the last checkpoint when the change it guarded turned out a no-op.
    pub fn discard_checkpoint(&mut self) {
        self.undo.pop_back();
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop_back() {
            Some(s) => {
                self.redo.push(std::mem::replace(&mut self.state, s));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(s) => {
                self.undo.push_back(std::mem::replace(&mut self.state, s));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn is_modified(&self) -> bool {
        !self.state.objects.is_empty() || self.state.crop.is_some()
    }

    /// Topmost object under (x, y).
    pub fn object_at(&self, x: f64, y: f64, slop: f64) -> Option<usize> {
        self.state.objects.iter().rposition(|o| o.hit(x, y, slop))
    }

    /// The object under (x, y) next below `from`, wrapping round to the
    /// topmost: repeated calls cycle through everything stacked there.
    pub fn object_below(&self, x: f64, y: f64, slop: f64, from: Option<usize>) -> Option<usize> {
        let objs = &self.state.objects;
        let hit = |o: &Object| o.hit(x, y, slop);
        let end = from.filter(|&i| objs.get(i).is_some_and(hit)).unwrap_or(0);
        objs[..end].iter().rposition(hit).or_else(|| objs.iter().rposition(hit))
    }

    /// Where object `i` goes when raised (`up`) or lowered: one step means
    /// past the next object it overlaps, so the change always shows; `all`
    /// means the very front or back. None when it is already there.
    pub fn restack_target(&self, i: usize, up: bool, all: bool) -> Option<usize> {
        let objs = &self.state.objects;
        let b = objs.get(i)?.bounds();
        let mut toward: Box<dyn Iterator<Item = usize>> = if up { Box::new(i + 1..objs.len()) } else { Box::new((0..i).rev()) };
        if all { toward.last() } else { toward.find(|&j| objs[j].bounds().intersect(&b).is_some()) }
    }

    /// Move object `i` to stack position `to` (0 is the back).
    pub fn restack(&mut self, i: usize, to: usize) {
        let o = self.state.objects.remove(i);
        self.state.objects.insert(to, o);
    }

    pub fn next_counter(&self) -> u32 {
        self.state.objects.iter().filter_map(|o| if let Shape::Counter { n, .. } = o.shape { Some(n) } else { None }).max().unwrap_or(0) + 1
    }

    pub fn image_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.base().width() as f64, self.base().height() as f64)
    }

    pub fn edges(&self) -> &Edges {
        self.edges.get_or_init(|| Edges::of(&self.base))
    }

    /// What copy and save produce, in image pixels: the crop in whole pixels,
    /// else the screenshot.
    pub fn canvas(&self) -> Rect {
        match self.state.crop {
            Some(c) => {
                let (x, y) = (c.x.round(), c.y.round());
                Rect::new(x, y, (c.right().round() - x).max(1.0), (c.bottom().round() - y).max(1.0))
            }
            None => self.image_rect(),
        }
    }

    /// Hold a crop to the screenshot grown by half its longer side each way.
    pub fn crop_limit(&self, r: Rect) -> Option<Rect> {
        let img = self.image_rect();
        r.intersect(&img.inflate(img.w.max(img.h) / 2.0))
    }

    /// The final picture: the canvas with the screenshot and the objects.
    pub fn flatten(&self) -> Option<Pixmap> {
        let c = self.canvas();
        let mut out = Pixmap::new(c.w as u32, c.h as u32)?;
        let t = Transform::from_translate(-c.x as f32, -c.y as f32);
        let mut px = out.as_mut();
        if self.state.expand == Expand::Edge && super::canvas::grown(c, self.image_rect()) {
            super::canvas::paint_edges(&mut px, c, self.image_rect(), self.edges(), t);
        }
        px.draw_pixmap(-c.x as i32, -c.y as i32, self.base.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        for o in &self.state.objects {
            o.render(&mut px, t, &self.base);
        }
        Some(out)
    }

    /// Copy part of the screenshot (no annotations) for a region clone.
    pub fn cut(&self, r: Rect) -> Option<Arc<Pixmap>> {
        let r = r.intersect(&self.image_rect())?;
        let (x, y) = (r.x.round() as i32, r.y.round() as i32);
        crop_pixmap(self.base(), x, y, r.w.round().max(1.0) as u32, r.h.round().max(1.0) as u32).map(Arc::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(shape: Shape) -> Object {
        Object { shape, color: Color::BLACK, size: 4.0, angle: 0.0 }
    }

    #[test]
    fn outline_rect_hits_only_near_its_border() {
        let o = obj(Shape::Rect { r: Rect::new(10.0, 10.0, 100.0, 100.0), filled: false });
        assert!(o.hit(10.0, 50.0, 2.0));
        assert!(!o.hit(60.0, 60.0, 2.0));
        let f = obj(Shape::Rect { r: Rect::new(10.0, 10.0, 100.0, 100.0), filled: true });
        assert!(f.hit(60.0, 60.0, 2.0));
    }

    #[test]
    fn line_hit_and_translate() {
        let mut o = obj(Shape::Line((0.0, 0.0), (100.0, 0.0)));
        assert!(o.hit(50.0, 3.0, 2.0));
        assert!(!o.hit(50.0, 20.0, 2.0));
        o.translate(0.0, 20.0);
        assert!(o.hit(50.0, 20.0, 2.0));
    }

    #[test]
    fn box_handle_keeps_opposite_corner() {
        let start = obj(Shape::Rect { r: Rect::new(0.0, 0.0, 10.0, 10.0), filled: false });
        let mut o = start.clone();
        o.drag_handle(&start, Handle::Box(1, 1), 30.0, 20.0);
        assert!(matches!(o.shape, Shape::Rect { r, .. } if r == Rect::new(0.0, 0.0, 30.0, 20.0)));
        // Dragging past the opposite side flips instead of going negative.
        o.drag_handle(&start, Handle::Box(-1, 0), 15.0, 0.0);
        assert!(matches!(o.shape, Shape::Rect { r, .. } if r == Rect::new(10.0, 0.0, 5.0, 10.0)));
    }

    #[test]
    fn clone_resize_keeps_aspect() {
        let img = Arc::new(Pixmap::new(20, 10).unwrap());
        let start = obj(Shape::Image { r: Rect::new(0.0, 0.0, 20.0, 10.0), image: img, framed: true });
        let mut o = start.clone();
        o.drag_handle(&start, Handle::Box(1, 1), 40.0, 40.0);
        let Shape::Image { r, .. } = o.shape else { panic!() };
        assert!((r.w / r.h - 2.0).abs() < 1e-9);
    }

    #[test]
    fn undo_redo_round_trip() {
        let mut d = Document::new(Pixmap::new(4, 4).unwrap(), Expand::Edge);
        d.checkpoint();
        d.state.objects.push(obj(Shape::Counter { c: (1.0, 1.0), n: 1, tail: None }));
        assert_eq!(d.next_counter(), 2);
        assert!(d.undo());
        assert!(d.state.objects.is_empty());
        assert!(d.redo());
        assert_eq!(d.state.objects.len(), 1);
        assert!(!d.redo());
    }

    #[test]
    fn flatten_applies_crop() {
        let mut d = Document::new(Pixmap::new(100, 50).unwrap(), Expand::Edge);
        d.state.crop = Some(Rect::new(10.0, 10.0, 30.0, 20.0));
        let out = d.flatten().unwrap();
        assert_eq!((out.width(), out.height()), (30, 20));
    }

    #[test]
    fn pixelate_averages_blocks() {
        let mut base = Pixmap::new(8, 8).unwrap();
        // Left half white, right half black: a block straddling both is grey.
        for y in 0..8 {
            for x in 0..4 {
                let i = (y * 8 + x) * 4;
                base.data_mut()[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let p = pixelate(&base, Rect::new(2.0, 0.0, 4.0, 4.0), 4.0).unwrap();
        assert_eq!((p.width(), p.height()), (1, 1));
        assert_eq!(p.data()[0], 127);
    }

    /// Three filled squares: A and C overlap B but not each other, D sits apart.
    fn stack() -> Document {
        let sq = |x: f64| obj(Shape::Rect { r: Rect::new(x, 0.0, 20.0, 20.0), filled: true });
        let mut d = Document::new(Pixmap::new(200, 50).unwrap(), Expand::Edge);
        d.state.objects = vec![sq(0.0), sq(10.0), sq(25.0), sq(100.0)];
        d
    }

    #[test]
    fn restack_target_steps_past_the_next_overlapping_object() {
        let d = stack();
        assert_eq!(d.restack_target(0, true, false), Some(1), "A goes above B");
        assert_eq!(d.restack_target(2, false, false), Some(1), "C goes below B");
        assert_eq!(d.restack_target(1, true, false), Some(2));
        assert_eq!(d.restack_target(2, true, false), None, "nothing above C overlaps it");
        assert_eq!(d.restack_target(0, false, false), None);
        assert_eq!(d.restack_target(0, true, true), Some(3), "to the front, overlapping or not");
        assert_eq!(d.restack_target(3, true, true), None);
        assert_eq!(d.restack_target(3, false, true), Some(0));
    }

    #[test]
    fn restack_moves_one_object() {
        let mut d = stack();
        let x = |d: &Document| d.state.objects.iter().map(|o| o.bounds().x as i32).collect::<Vec<_>>();
        d.restack(0, 1);
        assert_eq!(x(&d), [10, 0, 25, 100]);
        d.restack(1, 3);
        assert_eq!(x(&d), [10, 25, 100, 0]);
    }

    #[test]
    fn object_below_cycles_through_the_stack() {
        let d = stack();
        let at = |from| d.object_below(15.0, 10.0, 0.0, from);
        assert_eq!(d.object_at(15.0, 10.0, 0.0), Some(1));
        assert_eq!(at(Some(1)), Some(0));
        assert_eq!(at(Some(0)), Some(1), "wraps round to the top");
        assert_eq!(at(None), Some(1));
        assert_eq!(at(Some(3)), Some(1), "a selection elsewhere starts from the top");
    }
}

#[cfg(test)]
mod arrow_preview {
    #[test]
    fn render_arrows() {
        let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") else { return };
        let mut px = tiny_skia::Pixmap::new(900, 420).unwrap();
        px.fill(tiny_skia::Color::from_rgba8(240, 240, 240, 255));
        for (i, size) in [1.0, 2.0, 4.0, 8.0, 16.0].into_iter().enumerate() {
            let y = 40.0 + i as f64 * 80.0;
            let o = super::Object {
                shape: super::Shape::Arrow { a: (40.0, y), b: (820.0, y), kind: crate::config::ArrowKind::Plain, bend: 0.0 },
                color: tiny_skia::Color::from_rgba8(255, 59, 48, 255),
                size,
                angle: 0.0,
            };
            let base = px.clone();
            o.render(&mut px.as_mut(), tiny_skia::Transform::identity(), &base);
        }
        px.save_png(format!("{dir}/{}.png", std::env::var("ARROW_NAME").unwrap_or("arrows".into()))).unwrap();
    }
}
