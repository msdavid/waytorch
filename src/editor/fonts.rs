//! The font list that slides out to the left of the options bar's font
//! button: the built-in font and every installed family, filtered by typing.

use tiny_skia::{PixmapMut, Transform};

use crate::geom::Rect;
use crate::settings::widgets::{self, Field};
use crate::ui::paint::{self, ACCENT, HOVER, TEXT};
use crate::ui::text::{self, BUILTIN_FONT as BUILTIN, Weight};

/// An entry: an installed family, or None for the built-in font.
pub type Family = Option<&'static str>;

pub struct FontList {
    pub filter: String,
    scroll: usize,
    /// The font button it belongs to, in scene coordinates.
    anchor: Rect,
    win: (f64, f64),
    pub hot: Option<Family>,
    rows: Vec<(Rect, Family)>,
    /// The entries the filter lets through.
    shown: Vec<Family>,
}

const W: f64 = 280.0;
const PAD: f64 = 12.0;
const FIELD_H: f64 = 32.0;
const ROW: f64 = 28.0;
const ROWS: usize = 12;

impl FontList {
    pub fn new(anchor: Rect, win: (f64, f64)) -> FontList {
        let mut f = FontList { filter: String::new(), scroll: 0, anchor, win, hot: None, rows: Vec::new(), shown: Vec::new() };
        f.refilter();
        f
    }

    /// Left of the button, its top level with the button's, kept on screen.
    pub fn rect(&self) -> Rect {
        let h = PAD * 3.0 + FIELD_H + ROWS as f64 * ROW;
        let x = (self.anchor.x - 10.0 - W).max(8.0);
        let y = self.anchor.y.min(self.win.1 - h - 8.0).max(8.0);
        Rect::new(x, y, W, h)
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.rect().contains(x, y)
    }

    /// The entry at (x, y), as last drawn.
    pub fn at(&self, x: f64, y: f64) -> Option<Family> {
        self.rows.iter().find(|(r, _)| r.contains(x, y)).map(|(_, f)| *f)
    }

    /// List the built-in font, then installed families matching the filter.
    fn refilter(&mut self) {
        let filter = self.filter.to_lowercase();
        let builtin = filter.is_empty() || format!("{BUILTIN} built-in").to_lowercase().contains(&filter);
        let found = text::families().iter().filter(|f| f.to_lowercase().contains(&filter)).map(|f| Some(f.as_str()));
        self.shown = builtin.then_some(None).into_iter().chain(found).collect();
        self.scroll = 0;
    }

    pub fn type_text(&mut self, s: &str) {
        self.filter.push_str(s);
        self.refilter();
    }

    pub fn backspace(&mut self) {
        self.filter.pop();
        self.refilter();
    }

    pub fn scroll(&mut self, steps: f64) {
        let max = self.shown.len().saturating_sub(ROWS);
        self.scroll = (self.scroll as f64 + steps.signum() * 3.0).clamp(0.0, max as f64) as usize;
    }

    /// Draw it, marking `current` (the font in use).
    pub fn draw(&mut self, px: &mut PixmapMut, current: Family, t: Transform) {
        let r = self.rect();
        paint::panel(px, r.x as f32, r.y as f32, r.w as f32, r.h as f32, 14.0, t);
        let (x0, right) = (r.x + PAD, r.right() - PAD);
        let field = Field { text: &self.filter, placeholder: "Type to filter fonts", focused: true, valid: true, caret: true, hot: false };
        widgets::text_field(px, Rect::new(x0, r.y + PAD, right - x0, FIELD_H), &field, t);
        let mut y = r.y + PAD * 2.0 + FIELD_H;
        self.rows.clear();
        for &fam in self.shown.iter().skip(self.scroll).take(ROWS) {
            let row = Rect::new(x0 - 6.0, y, right - x0 + 12.0, ROW);
            if self.hot == Some(fam) {
                paint::fill(px, paint::rrect(row.x as f32, row.y as f32, row.w as f32, row.h as f32, 7.0), HOVER, t);
            }
            if fam == current {
                paint::fill(px, paint::circle((row.x + 10.0) as f32, (row.y + row.h / 2.0) as f32, 3.5), ACCENT, t);
            }
            let builtin = format!("{BUILTIN} (built-in)");
            let name = fam.unwrap_or(&builtin);
            paint::label(px, &text::fit(name, (row.w - 30.0) as f32, 13.0, Weight::Regular), (row.x + 22.0) as f32, (row.y + 5.0) as f32, 13.0, Weight::Regular, TEXT, t);
            self.rows.push((row, fam));
            y += ROW;
        }
    }
}
