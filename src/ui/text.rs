//! Text as vector paths from the embedded font, so it stays crisp at any
//! zoom or scale and needs no fontconfig/freetype. Annotations may also use
//! an installed font, found through fontdb the first time one is asked for.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use ab_glyph::{Font, FontRef, OutlineCurve, ScaleFont, VariableFont};
use tiny_skia::{Path, PathBuilder};

pub static DATA: &[u8] = include_bytes!("../../assets/AdwaitaSans-Regular.ttf");

fn weight(w: f32) -> FontRef<'static> {
    let mut f = FontRef::try_from_slice(DATA).expect("embedded font is valid");
    f.set_variation(b"wght", w);
    f
}

static REGULAR: LazyLock<FontRef<'static>> = LazyLock::new(|| weight(450.0));
static BOLD: LazyLock<FontRef<'static>> = LazyLock::new(|| weight(700.0));

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Weight {
    Regular,
    Bold,
}

/// A typeface: the built-in Adwaita Sans at a weight, or an installed font
/// (an index into the fonts loaded so far; see [`face`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    Sans(Weight),
    System(usize),
}

/// The built-in font's family name.
pub const BUILTIN_FONT: &str = "Adwaita Sans";

impl From<Weight> for Face {
    fn from(w: Weight) -> Face {
        Face::Sans(w)
    }
}

static SYSTEM: LazyLock<fontdb::Database> = LazyLock::new(|| {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    db
});

/// Installed fonts asked for so far, by family; None for one that could
/// not be loaded, so it is not searched for again. They live as long as the
/// program: few are ever picked, and paths borrow them.
static LOADED: Mutex<Vec<(String, Option<&'static FontRef<'static>>)>> = Mutex::new(Vec::new());

/// The installed font families, sorted; reading them the first time scans
/// the font folders.
pub fn families() -> &'static [String] {
    static FAMILIES: LazyLock<Vec<String>> = LazyLock::new(|| {
        let mut v: Vec<String> = SYSTEM.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect();
        v.sort_by_key(|n| n.to_lowercase());
        v.dedup();
        v
    });
    &FAMILIES
}

/// The face for an installed `family` (its regular style); the built-in
/// font when `family` is empty or cannot be loaded.
pub fn face(family: &str) -> Face {
    let regular = Face::Sans(Weight::Regular);
    if family.is_empty() {
        return regular;
    }
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let i = match loaded.iter().position(|(f, _)| f == family) {
        Some(i) => i,
        None => {
            let query = fontdb::Query { families: &[fontdb::Family::Name(family)], ..fontdb::Query::default() };
            let font = SYSTEM.query(&query).and_then(|id| {
                SYSTEM.with_face_data(id, |data, index| {
                    let data: &'static [u8] = Box::leak(data.to_vec().into_boxed_slice());
                    FontRef::try_from_slice_and_index(data, index).ok()
                })
            });
            loaded.push((family.to_string(), font.flatten().map(|f| &*Box::leak(Box::new(f)))));
            loaded.len() - 1
        }
    };
    if loaded[i].1.is_some() { Face::System(i) } else { regular }
}

fn font(face: impl Into<Face>) -> &'static FontRef<'static> {
    match face.into() {
        Face::Sans(Weight::Regular) => &REGULAR,
        Face::Sans(Weight::Bold) => &BOLD,
        Face::System(i) => LOADED.lock().unwrap_or_else(|e| e.into_inner())[i].1.expect("only loaded fonts get a Face"),
    }
}

/// Distance between baselines of consecutive lines.
pub fn line_height(size: f32) -> f32 {
    size * 1.25
}

/// Ascent above the baseline, for placing the first line.
pub fn ascent(size: f32, w: impl Into<Face>) -> f32 {
    font(w).as_scaled(size).ascent()
}

/// How far a caret reaches above and below the baseline: from the top of a
/// capital to the bottom of a descender, as the font actually draws them.
pub fn caret_span(size: f32, w: impl Into<Face>) -> (f32, f32) {
    let f = font(w);
    let k = f.as_scaled(size).v_scale_factor(); // px per font unit
    // Outline bounds are in font units, y up, with the top in `min.y` and
    // the bottom in `max.y` (ab_glyph's order).
    let ink = |c: char| f.outline(f.glyph_id(c)).map(|o| o.bounds);
    let top = ink('H').map_or(size * 0.7, |b| b.min.y * k);
    let bottom = ink('g').map_or(size * 0.2, |b| -b.max.y * k);
    (top, bottom)
}

/// `s`, cut with an ellipsis to fit `w` pixels at `size`.
pub fn fit(s: &str, w: f32, size: f32, face: impl Into<Face> + Copy) -> String {
    let fits = |s: &str| width(s, size, face) <= w;
    if fits(s) {
        return s.to_string();
    }
    let mut out = s.to_string();
    while !out.is_empty() && !fits(&format!("{out}…")) {
        out.pop();
    }
    out + "…"
}

pub fn width(text: &str, size: f32, w: impl Into<Face>) -> f32 {
    let f = font(w).as_scaled(size);
    let mut x = 0.0;
    let mut prev = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = prev {
            x += f.kern(p, id);
        }
        x += f.h_advance(id);
        prev = Some(id);
    }
    x
}

/// Outline of one line of text with its baseline starting at (x, y).
/// Outlines are cached per (text, size, weight): the toolbar, tooltips and
/// labels repaint the same strings on every frame.
pub fn line_path(text: &str, size: f32, w: impl Into<Face>, x: f32, y: f32) -> Option<Path> {
    let w = w.into();
    thread_local! {
        static CACHE: RefCell<HashMap<(String, u32, Face), Option<Path>>> = RefCell::new(HashMap::new());
    }
    let at_origin = CACHE.with_borrow_mut(|c| {
        if c.len() > 512 {
            c.clear(); // a bound, not an LRU: hits come from a small working set
        }
        c.entry((text.to_string(), size.to_bits(), w)).or_insert_with(|| outline(text, size, w)).clone()
    })?;
    at_origin.transform(tiny_skia::Transform::from_translate(x, y))
}

/// Uncached [`line_path`] with the baseline starting at (0, 0).
fn outline(text: &str, size: f32, w: Face) -> Option<Path> {
    let (x, y) = (0.0, 0.0);
    let font = font(w);
    let f = font.as_scaled(size);
    let (sx, sy) = (f.h_scale_factor(), f.v_scale_factor());
    let mut pb = PathBuilder::new();
    let mut pen = x;
    let mut prev = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = prev {
            pen += f.kern(p, id);
        }
        if let Some(outline) = font.outline(id) {
            let pt = |p: ab_glyph::Point| (pen + p.x * sx, y - p.y * sy);
            let mut last: Option<ab_glyph::Point> = None;
            for curve in &outline.curves {
                let (start, end) = match curve {
                    OutlineCurve::Line(a, b) => (*a, *b),
                    OutlineCurve::Quad(a, _, b) => (*a, *b),
                    OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
                };
                if last != Some(start) {
                    if last.is_some() {
                        pb.close();
                    }
                    let (px, py) = pt(start);
                    pb.move_to(px, py);
                }
                match curve {
                    OutlineCurve::Line(_, b) => {
                        let (bx, by) = pt(*b);
                        pb.line_to(bx, by);
                    }
                    OutlineCurve::Quad(_, c, b) => {
                        let ((cx, cy), (bx, by)) = (pt(*c), pt(*b));
                        pb.quad_to(cx, cy, bx, by);
                    }
                    OutlineCurve::Cubic(_, c1, c2, b) => {
                        let ((ax, ay), (cx, cy), (bx, by)) = (pt(*c1), pt(*c2), pt(*b));
                        pb.cubic_to(ax, ay, cx, cy, bx, by);
                    }
                }
                last = Some(end);
            }
            if last.is_some() {
                pb.close();
            }
        }
        pen += f.h_advance(id);
        prev = Some(id);
    }
    pb.finish()
}

#[cfg(test)]
mod caret_tests {
    use super::*;

    #[test]
    fn the_caret_spans_capitals_to_descenders() {
        let (up, down) = caret_span(100.0, Weight::Regular);
        // Adwaita Sans: capitals ~70 % of the size, descenders ~20 %.
        assert!((60.0..80.0).contains(&up), "cap height {up}");
        assert!((12.0..28.0).contains(&down), "descender {down}");
        assert!(up < ascent(100.0, Weight::Regular));
    }
}

#[cfg(test)]
mod face_tests {
    use super::*;

    #[test]
    fn installed_fonts_load_and_unknown_ones_fall_back() {
        assert_eq!(face(""), Face::Sans(Weight::Regular));
        assert_eq!(face("No Such Font 12345"), Face::Sans(Weight::Regular));
        // Whatever is installed: the first family loads and draws.
        let Some(family) = families().first() else { return };
        let f = face(family);
        assert!(matches!(f, Face::System(_)), "{family} did not load");
        assert_eq!(face(family), f, "loaded once");
        assert!(width("Hello", 20.0, f) > 0.0);
    }
}
