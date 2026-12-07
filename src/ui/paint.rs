//! Theme colours and drawing helpers shared by the overlay and the editor:
//! rounded panels, soft shadows, labels and the line-art icons.

use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect as SkRect, Stroke, Transform};

use super::text::{self, Weight};

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    // SAFETY: every component is a u8 divided by 255, so within 0..=1.
    unsafe { Color::from_rgba_unchecked(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0) }
}

pub const ACCENT: Color = rgba(124, 92, 255, 255);
pub const PANEL: Color = rgba(30, 31, 40, 240);
pub const PANEL_BORDER: Color = rgba(255, 255, 255, 22);
pub const HOVER: Color = rgba(255, 255, 255, 26);
pub const TEXT: Color = rgba(236, 237, 243, 255);
pub const TEXT_DIM: Color = rgba(150, 153, 170, 255);
pub const WINDOW_BG: Color = rgba(21, 22, 28, 255);
pub const WHITE: Color = rgba(255, 255, 255, 255);

pub fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    let mut c = c;
    c.set_alpha(c.alpha() * a);
    c
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r <= 0.0 {
        return SkRect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    // Quarter circles as cubics (kappa = 0.5523).
    let k = r * 0.4477;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + k, x + k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn circle(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
}

pub fn fill(px: &mut PixmapMut, path: Option<Path>, c: Color, t: Transform) {
    if let Some(p) = path {
        px.fill_path(&p, &paint(c), FillRule::Winding, t, None);
    }
}

pub fn stroke(px: &mut PixmapMut, path: Option<Path>, c: Color, width: f32, t: Transform) {
    if let Some(p) = path {
        let s = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        px.stroke_path(&p, &paint(c), &s, t, None);
    }
}

/// A rounded panel with a soft drop shadow and a hairline border.
pub fn panel(px: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, r: f32, t: Transform) {
    for i in 1..=6 {
        let d = i as f32 * 1.5;
        fill(px, rrect(x - d, y - d + 3.0, w + 2.0 * d, h + 2.0 * d, r + d), rgba(0, 0, 0, 14), t);
    }
    fill(px, rrect(x, y, w, h, r), PANEL, t);
    stroke(px, rrect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, r), PANEL_BORDER, 1.0, t);
}

/// One line of UI text; (x, y) is the top-left of the line box.
#[allow(clippy::too_many_arguments)] // one call per string drawn; a struct would only rename them
pub fn label(px: &mut PixmapMut, s: &str, x: f32, y: f32, size: f32, weight: Weight, c: Color, t: Transform) {
    let base = y + (text::line_height(size) + text::ascent(size, weight) - size * 0.25) / 2.0;
    fill(px, text::line_path(s, size, weight, x, base), c, t);
}

/// A dark pill with centred text: tooltips, size readouts, toasts.
/// Returns its width.
pub fn pill(px: &mut PixmapMut, s: &str, cx: f32, y: f32, size: f32, t: Transform) -> f32 {
    let w = text::width(s, size, Weight::Regular) + size * 1.4;
    let h = text::line_height(size) + size * 0.6;
    panel(px, cx - w / 2.0, y, w, h, h / 2.0, t);
    label(px, s, cx - w / 2.0 + size * 0.7, y + size * 0.3, size, Weight::Regular, TEXT, t);
    w
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Select,
    Pencil,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Marker,
    Text,
    Counter,
    Bubble,
    Snap,
    Soft,
    Noise,
    Pixelate,
    Clone,
    Crop,
    Fill,
    Eyedropper,
    Emoji,
    Open,
    Raise,
    Lower,
    Undo,
    Redo,
    Copy,
    Save,
}

/// Icons on a 24×24 grid: (path data, filled?). Path data is a small SVG
/// subset: absolute M L H V Q C Z, plus `O cx cy r` (circle) and
/// `R x y w h r` (rounded rect).
fn icon_paths(i: Icon) -> &'static [(&'static str, bool)] {
    match i {
        Icon::Select => &[("M6 3.5 L6 18.5 L10 14.8 L12.8 20.5 L15.2 19.4 L12.5 13.8 L17.8 13.8 Z", false)],
        Icon::Pencil => &[("M4.5 19.5 L5.3 15.6 L15.6 5.3 Q17 3.9 18.4 5.3 L18.7 5.6 Q20.1 7 18.7 8.4 L8.4 18.7 Z", false), ("M13.8 7.1 L16.9 10.2", false)],
        Icon::Line => &[("M5 19 L19 5", false)],
        Icon::Arrow => &[("M5 19 L18.5 5.5", false), ("M10 5 L19 5 L19 14", false)],
        Icon::Rect => &[("R4 6 16 12 2", false)],
        Icon::Ellipse => &[("M12 6 C16.7 6 20.5 8.7 20.5 12 C20.5 15.3 16.7 18 12 18 C7.3 18 3.5 15.3 3.5 12 C3.5 8.7 7.3 6 12 6 Z", false)],
        Icon::Marker => &[("M9 15.5 L16.8 4.6 L20.2 7.4 L11.6 17.8 Z", false), ("M9 15.5 L7 19 L10.3 19 L11.6 17.8", false), ("M3.5 21 L20.5 21", false)],
        Icon::Text => &[("M5.5 6 L5.5 4.5 L18.5 4.5 L18.5 6", false), ("M12 4.5 L12 19.5", false), ("M9 19.5 L15 19.5", false)],
        Icon::Counter => &[("O12 12 8.5", false), ("M10.3 9.4 L12.6 7.8 L12.6 16.2", false)],
        // A pixel grid with one cell inked.
        Icon::Snap => &[
            ("R4 4 16 16 2", false),
            ("M9.33 4 L9.33 20", false),
            ("M14.67 4 L14.67 20", false),
            ("M4 9.33 L20 9.33", false),
            ("M4 14.67 L20 14.67", false),
            ("R9.33 9.33 5.33 5.33 0", true),
        ],
        // A dot inside two fading rings.
        Icon::Soft => &[("O12 12 3.5", true), ("O12 12 6.5", false), ("O12 12 9.5", false)],
        // Blocks of uneven shade, as JPEG leaves them.
        Icon::Noise => &[("R4 4 16 16 2", false), ("R4 4 8 8 0", true), ("R12 12 8 8 0", true), ("R14 6 3 3 0", true), ("R7 15 2.5 2.5 0", true)],
        Icon::Bubble => &[
            ("M6.5 4.5 L17.5 4.5 Q20 4.5 20 7 L20 13 Q20 15.5 17.5 15.5 L11 15.5 L7 19.5 L7.5 15.5 L6.5 15.5 Q4 15.5 4 13 L4 7 Q4 4.5 6.5 4.5 Z", false),
            ("M8 8.5 L16 8.5", false),
            ("M8 11.5 L13.5 11.5", false),
        ],
        Icon::Pixelate => &[
            ("R4 4 16 16 2", false),
            ("R4 4 5.33 5.33 0", true),
            ("R14.67 4 5.33 5.33 0", true),
            ("R9.33 9.33 5.33 5.33 0", true),
            ("R4 14.67 5.33 5.33 0", true),
            ("R14.67 14.67 5.33 5.33 0", true),
        ],
        Icon::Clone => &[("R3.5 3.5 11 11 2", false), ("R9.5 9.5 11 11 2", false), ("M15 13 L15 17 M13 15 L17 15", false)],
        Icon::Crop => &[("M7 3 L7 17 L21 17", false), ("M3 7 L17 7 L17 21", false)],
        Icon::Fill => &[("R4 4 16 16 3", false), ("R7.5 7.5 9 9 1.5", true)],
        Icon::Eyedropper => &[
            ("M5 19 L5 16.5 L12.5 9 L15 11.5 L7.5 19 Z", false),
            ("M11 7.5 L16.5 13", false),
            ("M13.75 10.25 L17.2 6.8 Q18.7 5.3 20.2 6.8 Q21.7 8.3 20.2 9.8 L16.75 13.25", false),
        ],
        Icon::Emoji => &[("O12 12 8.5", false), ("M8.3 13.8 Q12 17.8 15.7 13.8", false), ("O9.2 9.8 1.1", true), ("O14.8 9.8 1.1", true)],
        Icon::Open => &[
            ("M3.5 17.5 L3.5 6.5 Q3.5 5 5 5 L9.3 5 L11.3 7 L17.5 7 Q19 7 19 8.5 L19 10", false),
            ("M3.5 17.5 L6 11.3 Q6.4 10.3 7.5 10.3 L19.8 10.3 Q21 10.3 20.6 11.4 L18.4 17.6 Q18.1 18.5 17 18.5 L4.5 18.5 Q3.5 18.5 3.5 17.5 Z", false),
        ],
        // The filled square is the selected object, in front of or behind another.
        Icon::Raise => &[("M8 14.5 L3.5 14.5 L3.5 3.5 L14.5 3.5 L14.5 8", false), ("R9.5 9.5 11 11 2", true)],
        Icon::Lower => &[("R3.5 3.5 11 11 2", false), ("M16 9.5 L20.5 9.5 L20.5 20.5 L9.5 20.5 L9.5 16 L16 16 Z", true)],
        Icon::Undo => &[("M8.5 13.5 L4 9 L8.5 4.5", false), ("M4 9 L14.5 9 C17.5 9 20 11.5 20 14.5 C20 17.5 17.5 20 14.5 20 L10 20", false)],
        Icon::Redo => &[("M15.5 13.5 L20 9 L15.5 4.5", false), ("M20 9 L9.5 9 C6.5 9 4 11.5 4 14.5 C4 17.5 6.5 20 9.5 20 L14 20", false)],
        Icon::Copy => &[("R5.5 5 13 16 2.5", false), ("R9 3 6 4 1.5", false), ("M9 12 L15 12 M9 16 L13 16", false)],
        Icon::Save => &[("M12 4 L12 15", false), ("M7.5 10.5 L12 15 L16.5 10.5", false), ("M4 15 L4 18.5 Q4 20 5.5 20 L18.5 20 Q20 20 20 18.5 L20 15", false)],
    }
}

fn parse(d: &str) -> Option<Path> {
    let toks: Vec<&str> = d.split(|c: char| c.is_whitespace()).filter(|s| !s.is_empty()).collect();
    let mut pb = PathBuilder::new();
    let (mut i, mut cur) = (0, (0.0f32, 0.0f32));
    let num = |i: &mut usize, s: &str| -> f32 {
        let v = s.parse().unwrap_or(0.0);
        *i += 1;
        v
    };
    while i < toks.len() {
        let (cmd, first) = toks[i].split_at(1);
        // The number may be glued to the command letter ("M6").
        let mut args: Vec<f32> = Vec::new();
        if !first.is_empty() {
            args.push(first.parse().ok()?);
        }
        i += 1;
        while i < toks.len() && !toks[i].starts_with(|c: char| c.is_ascii_alphabetic()) {
            let t = toks[i];
            args.push(num(&mut i, t));
        }
        match (cmd, args.as_slice()) {
            ("M", [x, y]) => {
                pb.move_to(*x, *y);
                cur = (*x, *y);
            }
            ("L", [x, y]) => {
                pb.line_to(*x, *y);
                cur = (*x, *y);
            }
            ("H", [x]) => {
                pb.line_to(*x, cur.1);
                cur.0 = *x;
            }
            ("V", [y]) => {
                pb.line_to(cur.0, *y);
                cur.1 = *y;
            }
            ("Q", [a, b, x, y]) => {
                pb.quad_to(*a, *b, *x, *y);
                cur = (*x, *y);
            }
            ("C", [a, b, c, d, x, y]) => {
                pb.cubic_to(*a, *b, *c, *d, *x, *y);
                cur = (*x, *y);
            }
            ("Z", []) => pb.close(),
            ("O", [x, y, r]) => pb.push_circle(*x, *y, *r),
            ("R", [x, y, w, h, r]) => pb.push_path(&rrect(*x, *y, *w, *h, *r)?),
            _ => return None,
        }
    }
    pb.finish()
}

/// Draw an icon centred at (cx, cy), `size` logical pixels square.
pub fn icon(px: &mut PixmapMut, i: Icon, cx: f32, cy: f32, size: f32, c: Color, t: Transform) {
    let k = size / 24.0;
    let t = t.pre_translate(cx - size / 2.0, cy - size / 2.0).pre_scale(k, k);
    for (d, filled) in icon_paths(i) {
        let path = parse(d);
        if *filled {
            fill(px, path, c, t);
        } else {
            stroke(px, path, c, 1.8, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_parses() {
        use Icon::*;
        for i in [Select, Pencil, Line, Arrow, Rect, Ellipse, Marker, Text, Counter, Bubble, Snap, Soft, Noise, Pixelate, Clone, Fill, Undo, Redo, Copy, Save] {
            for (d, _) in icon_paths(i) {
                assert!(parse(d).is_some(), "{i:?}: {d}");
            }
        }
    }
}
