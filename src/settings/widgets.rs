//! The settings window's controls, drawn in the editor's style. Each takes
//! its anchor and returns the rectangles it occupies, so the caller can
//! record them for hit-testing.

use tiny_skia::{Color, PixmapMut, Transform};

use crate::geom::Rect;
use crate::ui::paint::{self, ACCENT, HOVER, PANEL_BORDER, TEXT, TEXT_DIM, WHITE, rgba};
use crate::ui::text::{self, Weight};

pub const CONTROL_H: f64 = 32.0;
const FIELD_BG: Color = rgba(0, 0, 0, 70);
const TRACK: Color = rgba(255, 255, 255, 38);
pub const ERROR: Color = rgba(255, 105, 97, 255);

fn rr(px: &mut PixmapMut, r: Rect, radius: f32, c: Color, t: Transform) {
    paint::fill(px, paint::rrect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, radius), c, t);
}

fn outline(px: &mut PixmapMut, r: Rect, radius: f32, c: Color, width: f32, t: Transform) {
    let i = width as f64 / 2.0;
    paint::stroke(px, paint::rrect((r.x + i) as f32, (r.y + i) as f32, (r.w - 2.0 * i) as f32, (r.h - 2.0 * i) as f32, radius), c, width, t);
}

/// Text centred in `r`.
fn centred(px: &mut PixmapMut, s: &str, r: Rect, size: f32, weight: Weight, c: Color, t: Transform) {
    let w = text::width(s, size, weight) as f64;
    let y = r.y + (r.h - text::line_height(size) as f64) / 2.0;
    paint::label(px, s, (r.x + (r.w - w) / 2.0) as f32, y as f32, size, weight, c, t);
}

/// An on/off switch ending at `right`, centred on `cy`.
pub fn toggle(px: &mut PixmapMut, right: f64, cy: f64, on: bool, hot: bool, t: Transform) -> Rect {
    let r = Rect::new(right - 44.0, cy - 12.0, 44.0, 24.0);
    rr(px, r, 12.0, if on { ACCENT } else { TRACK }, t);
    if hot {
        rr(px, r, 12.0, HOVER, t);
    }
    let kx = if on { r.right() - 12.0 } else { r.x + 12.0 };
    paint::fill(px, paint::circle(kx as f32, cy as f32, 9.0), WHITE, t);
    r
}

/// Width of a segmented control with these labels.
pub fn segmented_width(labels: &[&str]) -> f64 {
    labels.iter().map(|l| segment_w(l)).sum::<f64>() + 4.0
}

fn segment_w(l: &str) -> f64 {
    text::width(l, 13.0, Weight::Regular) as f64 + 28.0
}

/// One-of-several buttons ending at `right`; returns each segment's rect.
pub fn segmented(px: &mut PixmapMut, right: f64, cy: f64, labels: &[&str], selected: usize, hot: Option<usize>, t: Transform) -> Vec<Rect> {
    let w = segmented_width(labels);
    let outer = Rect::new(right - w, cy - CONTROL_H / 2.0, w, CONTROL_H);
    rr(px, outer, 9.0, FIELD_BG, t);
    outline(px, outer, 9.0, PANEL_BORDER, 1.0, t);
    let mut x = outer.x + 2.0;
    labels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let r = Rect::new(x, outer.y + 2.0, segment_w(l), CONTROL_H - 4.0);
            x += r.w;
            if i == selected {
                rr(px, r, 7.0, ACCENT, t);
            } else if hot == Some(i) {
                rr(px, r, 7.0, HOVER, t);
            }
            let (c, weight) = if i == selected { (WHITE, Weight::Bold) } else { (TEXT, Weight::Regular) };
            centred(px, l, r, 13.0, weight, c, t);
            r
        })
        .collect()
}

pub const STEPPER_W: f64 = 124.0;

/// `[−] value [+]` ending at `right`; returns (whole, minus, plus).
pub fn stepper(px: &mut PixmapMut, right: f64, cy: f64, value: &str, hot: Option<i8>, t: Transform) -> (Rect, Rect, Rect) {
    let outer = Rect::new(right - STEPPER_W, cy - CONTROL_H / 2.0, STEPPER_W, CONTROL_H);
    rr(px, outer, 9.0, FIELD_BG, t);
    outline(px, outer, 9.0, PANEL_BORDER, 1.0, t);
    let minus = Rect::new(outer.x + 2.0, outer.y + 2.0, 32.0, CONTROL_H - 4.0);
    let plus = Rect::new(outer.right() - 34.0, outer.y + 2.0, 32.0, CONTROL_H - 4.0);
    for (r, s, d) in [(minus, "−", -1), (plus, "+", 1)] {
        if hot == Some(d) {
            rr(px, r, 7.0, HOVER, t);
        }
        centred(px, s, r, 16.0, Weight::Regular, TEXT, t);
    }
    let mid = Rect::new(minus.right(), outer.y, plus.x - minus.right(), CONTROL_H);
    centred(px, value, mid, 13.5, Weight::Bold, TEXT, t);
    (outer, minus, plus)
}

pub struct Field<'a> {
    pub text: &'a str,
    pub placeholder: &'a str,
    pub focused: bool,
    pub valid: bool,
    pub caret: bool,
    pub hot: bool,
}

/// A one-line text box at `r`. Long text shows its end, where typing goes.
pub fn text_field(px: &mut PixmapMut, r: Rect, f: &Field, t: Transform) {
    rr(px, r, 8.0, FIELD_BG, t);
    let border = if !f.valid {
        ERROR
    } else if f.focused {
        ACCENT
    } else if f.hot {
        rgba(255, 255, 255, 60)
    } else {
        PANEL_BORDER
    };
    outline(px, r, 8.0, border, if f.focused || !f.valid { 1.5 } else { 1.0 }, t);
    let size = 13.5;
    let room = (r.w - 24.0) as f32;
    let (shown, color) = if f.text.is_empty() && !f.focused { (f.placeholder, TEXT_DIM) } else { (f.text, TEXT) };
    // Drop leading characters until the rest fits.
    let mut start = 0;
    while text::width(&shown[start..], size, Weight::Regular) > room {
        start += shown[start..].chars().next().map_or(1, char::len_utf8);
    }
    let shown = &shown[start..];
    let y = r.y + (r.h - text::line_height(size) as f64) / 2.0;
    paint::label(px, shown, (r.x + 12.0) as f32, y as f32, size, Weight::Regular, color, t);
    if f.focused && f.caret {
        let x = r.x + 12.0 + if f.text.is_empty() { 0.0 } else { text::width(shown, size, Weight::Regular) as f64 } + 1.0;
        rr(px, Rect::new(x, r.y + 8.0, 1.5, r.h - 16.0), 0.75, ACCENT, t);
    }
}

/// A square icon button; `on` fills it with the accent.
pub fn icon_button(px: &mut PixmapMut, r: Rect, icon: paint::Icon, on: bool, hot: bool, t: Transform) {
    if on {
        rr(px, r, 9.0, ACCENT, t);
    } else {
        rr(px, r, 9.0, FIELD_BG, t);
        if hot {
            rr(px, r, 9.0, HOVER, t);
        }
    }
    let (cx, cy) = r.center();
    paint::icon(px, icon, cx as f32, cy as f32, 18.0, if on { WHITE } else { TEXT }, t);
}

/// A colour dot of radius `rad`; the chosen one gets a ring.
pub fn swatch(px: &mut PixmapMut, (cx, cy): (f64, f64), rad: f64, c: Color, chosen: bool, hot: bool, t: Transform) {
    let (cx, cy, rad) = (cx as f32, cy as f32, rad as f32);
    if chosen {
        paint::stroke(px, paint::circle(cx, cy, rad + 4.0), WHITE, 2.0, t);
    } else if hot {
        paint::stroke(px, paint::circle(cx, cy, rad + 4.0), rgba(255, 255, 255, 70), 2.0, t);
    }
    paint::fill(px, paint::circle(cx, cy, rad), c, t);
    paint::stroke(px, paint::circle(cx, cy, rad - 0.5), rgba(255, 255, 255, 40), 1.0, t);
}

/// A quiet text button; returns its rect.
pub fn button(px: &mut PixmapMut, right: f64, cy: f64, label: &str, hot: bool, t: Transform) -> Rect {
    let w = text::width(label, 13.0, Weight::Regular) as f64 + 28.0;
    let r = Rect::new(right - w, cy - 15.0, w, 30.0);
    rr(px, r, 8.0, if hot { rgba(255, 255, 255, 34) } else { rgba(255, 255, 255, 16) }, t);
    centred(px, label, r, 13.0, Weight::Regular, TEXT, t);
    r
}
