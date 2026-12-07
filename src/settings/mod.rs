//! `waytorch config`: the settings window. Every change is checked and
//! written to config.toml at once, so there is no Save button to forget.
//! Esc closes; Up/Down switch pages.

pub(crate) mod widgets;

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::Result;
use tiny_skia::{PixmapMut, Transform};

use crate::config::{self, Capture, Config, EnterAction, Mode, Protocol, Rgb, Sizes};
use crate::editor::Tool;
use crate::geom::Rect;
use crate::ui::paint::{self, ACCENT, HOVER, Icon, PANEL_BORDER, TEXT, TEXT_DIM, WHITE, WINDOW_BG, rgba};
use crate::ui::text::Weight;
use crate::ui::{Button, Cursor, Flow, Input, Keysym, Mods, Scene, View};
use widgets::{ERROR, Field};

const SIZE: (u32, u32) = (840, 720);
const SIDEBAR: f64 = 200.0;
const PAD: f64 = 32.0;
const FOOTER: f64 = 56.0;
const CARET_BLINK: Duration = Duration::from_millis(530);
/// How long "Saved" stays in the footer.
const SAVED_FOR: Duration = Duration::from_millis(1500);

pub fn run(cfg: Config, problem: Option<String>) -> Result<()> {
    let place = match crate::wm::focused_monitor() {
        Some(m) => crate::wm::place_editor(&m, SIZE.0, SIZE.1),
        None => Box::new(|| true),
    };
    let window = crate::ui::app::Surfaces::Window { title: "waytorch settings".into(), size: SIZE, scale: 1.0, place };
    crate::ui::app::run(Settings::new(cfg, problem), window)?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Saving,
    After,
    Editor,
    Capture,
}

impl Page {
    const ALL: [Page; 4] = [Page::Saving, Page::After, Page::Editor, Page::Capture];

    fn title(self) -> &'static str {
        match self {
            Page::Saving => "Saving",
            Page::After => "After capture",
            Page::Editor => "Editor",
            Page::Capture => "Capture",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Page::Saving => Icon::Save,
            Page::After => Icon::Copy,
            Page::Editor => Icon::Pencil,
            Page::Capture => Icon::Crop,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flag {
    Close,
    Fill,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Enter,
    Mode,
    Protocol,
}

impl Choice {
    fn labels(self) -> &'static [&'static str] {
        match self {
            Choice::Enter => &["Copy", "Save & copy"],
            Choice::Mode => &["Region", "Full", "Screen"],
            Choice::Protocol => &["Auto", "ext", "wlr"],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Num {
    Size(Tool),
    Delay,
    Dim,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TextKind {
    Folder,
    Filename,
    Hex,
}

/// What a point of the window does when clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Page(Page),
    Toggle(Flag),
    Choice(Choice, usize),
    Field(TextKind),
    /// A whole stepper, for scrolling over it.
    Stepper(Num),
    Step(Num, i8),
    Tool(Tool),
    Swatch(usize),
    Reset,
}

struct Status {
    text: String,
    problem: bool,
    since: Instant,
}

pub struct Settings {
    cfg: Config,
    page: Page,
    /// The text box being typed in, and what it holds (possibly invalid).
    focus: Option<(TextKind, String)>,
    /// Clickable areas from the last frame, topmost last.
    hits: Vec<(Rect, Hit)>,
    mouse: Option<(f64, f64)>,
    hot: Option<Hit>,
    status: Option<Status>,
    caret_since: Instant,
    caret_shown: bool,
}

impl Settings {
    fn new(cfg: Config, problem: Option<String>) -> Self {
        let status = problem.map(|p| Status { text: format!("{p}. Changes here will replace the file."), problem: true, since: Instant::now() });
        Settings { cfg, page: Page::Saving, focus: None, hits: Vec::new(), mouse: None, hot: None, status, caret_since: Instant::now(), caret_shown: true }
    }

    fn hit_at(&self, x: f64, y: f64) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }

    fn hit(&mut self, r: Rect, h: Hit) -> bool {
        self.hits.push((r, h));
        self.hot == Some(h)
    }

    /// Write the file after a change; say how it went in the footer.
    fn changed(&mut self) {
        let (text, problem) = match config::save(&self.cfg) {
            Ok(()) => ("Saved".to_string(), false),
            Err(e) => (format!("Cannot save: {e:#}"), true),
        };
        self.status = Some(Status { text, problem, since: Instant::now() });
    }

    // ---- values -----------------------------------------------------------

    fn choice(&self, c: Choice) -> usize {
        match c {
            Choice::Enter => (self.cfg.after.enter == EnterAction::Save) as usize,
            Choice::Mode => self.cfg.capture.mode as usize,
            Choice::Protocol => self.cfg.capture.protocol as usize,
        }
    }

    fn set_choice(&mut self, c: Choice, i: usize) {
        match c {
            Choice::Enter => self.cfg.after.enter = [EnterAction::Copy, EnterAction::Save][i],
            Choice::Mode => self.cfg.capture.mode = [Mode::Region, Mode::Full, Mode::Screen][i],
            Choice::Protocol => self.cfg.capture.protocol = [Protocol::Auto, Protocol::Ext, Protocol::Wlr][i],
        }
    }

    fn num_label(&self, n: Num) -> String {
        match n {
            Num::Size(t) => format!("{:.0}", self.cfg.editor.sizes.get(t)),
            Num::Delay if self.cfg.capture.delay == 0 => "Off".into(),
            Num::Delay => format!("{} s", self.cfg.capture.delay),
            Num::Dim => format!("{} %", self.cfg.capture.dim),
        }
    }

    fn step(&mut self, n: Num, dir: i8) {
        let d = dir as i64;
        match n {
            Num::Size(t) => {
                if let Some(s) = self.cfg.editor.sizes.get_mut(t) {
                    // Same steps as [ and ] in the editor.
                    let step = if *s >= 20.0 { 2.0 } else { 1.0 };
                    *s = (*s + d as f64 * step).clamp(Sizes::MIN, Sizes::MAX);
                }
            }
            Num::Delay => self.cfg.capture.delay = (self.cfg.capture.delay as i64 + d).clamp(0, Capture::MAX_DELAY as i64) as u32,
            Num::Dim => self.cfg.capture.dim = (self.cfg.capture.dim as i64 + d * 5).clamp(0, Capture::MAX_DIM as i64) as u32,
        }
    }

    fn text_value(&self, k: TextKind) -> String {
        match k {
            TextKind::Folder => self.cfg.save.dir.clone(),
            TextKind::Filename => self.cfg.save.filename.clone(),
            TextKind::Hex => self.cfg.editor.palette[self.cfg.editor.color - 1].into(),
        }
    }

    /// What the box shows: the typed text while focused, else the setting.
    fn shown_text(&self, k: TextKind) -> String {
        match &self.focus {
            Some((f, s)) if *f == k => s.clone(),
            _ => self.text_value(k),
        }
    }

    fn text_ok(k: TextKind, s: &str) -> bool {
        match k {
            TextKind::Folder => true,
            TextKind::Filename => config::filename_ok(s),
            TextKind::Hex => Rgb::try_from(s.to_string()).is_ok(),
        }
    }

    /// Take the focused box's text into the settings if it is valid.
    fn apply_text(&mut self) {
        let Some((k, s)) = self.focus.clone() else { return };
        if !Self::text_ok(k, &s) || s == self.text_value(k) {
            return;
        }
        match k {
            TextKind::Folder => self.cfg.save.dir = s.trim().to_string(),
            TextKind::Filename => self.cfg.save.filename = s,
            TextKind::Hex => self.cfg.editor.palette[self.cfg.editor.color - 1] = Rgb::try_from(s).expect("checked"),
        }
        self.changed();
    }

    fn reset_page(&mut self) {
        let d = Config::default();
        match self.page {
            Page::Saving => self.cfg.save = d.save,
            Page::After => self.cfg.after = d.after,
            Page::Editor => self.cfg.editor = d.editor,
            Page::Capture => self.cfg.capture = d.capture,
        }
        self.focus = None;
        self.changed();
    }

    // ---- input ------------------------------------------------------------

    fn click(&mut self, h: Option<Hit>) -> Flow {
        if !matches!(h, Some(Hit::Field(_))) {
            self.focus = None;
        }
        let Some(h) = h else { return Flow::RedrawAll };
        match h {
            Hit::Page(p) => {
                self.page = p;
                return Flow::RedrawAll;
            }
            Hit::Field(k) => {
                if self.focus.as_ref().is_none_or(|(f, _)| *f != k) {
                    self.focus = Some((k, self.text_value(k)));
                }
                self.caret_since = Instant::now();
                return Flow::RedrawAll;
            }
            Hit::Reset => {
                self.reset_page();
                return Flow::RedrawAll;
            }
            Hit::Stepper(_) => return Flow::Idle,
            Hit::Toggle(Flag::Close) => self.cfg.after.close = !self.cfg.after.close,
            Hit::Toggle(Flag::Fill) => self.cfg.editor.filled = !self.cfg.editor.filled,
            Hit::Choice(c, i) => self.set_choice(c, i),
            Hit::Step(n, d) => self.step(n, d),
            Hit::Tool(t) => self.cfg.editor.tool = t,
            Hit::Swatch(i) => self.cfg.editor.color = i + 1,
        }
        self.changed();
        Flow::RedrawAll
    }

    fn type_key(&mut self, sym: Keysym, text: Option<String>, mods: Mods) -> Flow {
        let Some((_, buf)) = &mut self.focus else { return Flow::Idle };
        match sym {
            Keysym::Escape | Keysym::Return | Keysym::KP_Enter | Keysym::Tab => {
                self.focus = None;
                return Flow::RedrawAll;
            }
            Keysym::BackSpace if mods.ctrl => buf.clear(),
            Keysym::BackSpace => {
                buf.pop();
            }
            Keysym::u | Keysym::U if mods.ctrl => buf.clear(),
            Keysym::v | Keysym::V if mods.ctrl => buf.push_str(paste().lines().next().unwrap_or("")),
            _ if mods.ctrl || mods.alt => return Flow::Idle,
            _ => match text {
                Some(t) if !t.chars().any(char::is_control) => buf.push_str(&t),
                _ => return Flow::Idle,
            },
        }
        self.caret_since = Instant::now();
        self.apply_text();
        Flow::RedrawAll
    }

    // ---- drawing ----------------------------------------------------------

    fn draw_sidebar(&mut self, px: &mut PixmapMut, h: f64, t: Transform) {
        paint::fill(px, paint::rrect(0.0, 0.0, SIDEBAR as f32, h as f32, 0.0), rgba(255, 255, 255, 7), t);
        paint::fill(px, paint::rrect(SIDEBAR as f32 - 1.0, 0.0, 1.0, h as f32, 0.0), PANEL_BORDER, t);
        paint::label(px, "Settings", 24.0, 24.0, 19.0, Weight::Bold, TEXT, t);
        for (i, p) in Page::ALL.into_iter().enumerate() {
            let r = Rect::new(12.0, 76.0 + i as f64 * 44.0, SIDEBAR - 24.0, 38.0);
            let hot = self.hit(r, Hit::Page(p));
            let on = p == self.page;
            if on {
                paint::fill(px, paint::rrect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, 9.0), paint::with_alpha(ACCENT, 0.28), t);
            } else if hot {
                paint::fill(px, paint::rrect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, 9.0), HOVER, t);
            }
            let c = if on { WHITE } else { TEXT };
            paint::icon(px, p.icon(), (r.x + 22.0) as f32, r.center().1 as f32, 17.0, c, t);
            let weight = if on { Weight::Bold } else { Weight::Regular };
            paint::label(px, p.title(), (r.x + 42.0) as f32, (r.y + 10.0) as f32, 14.0, weight, c, t);
        }
        let version = concat!("waytorch ", env!("CARGO_PKG_VERSION"));
        paint::label(px, version, 24.0, (h - 36.0) as f32, 12.0, Weight::Regular, TEXT_DIM, t);
    }

    /// Label and hint for a row starting at `y`.
    fn row_text(px: &mut PixmapMut, x: f64, y: f64, label: &str, hint: &str, hint_color: tiny_skia::Color, t: Transform) {
        paint::label(px, label, x as f32, (y + 14.0) as f32, 14.5, Weight::Regular, TEXT, t);
        paint::label(px, hint, x as f32, (y + 37.0) as f32, 12.5, Weight::Regular, hint_color, t);
    }

    fn separator(px: &mut PixmapMut, x0: f64, right: f64, y: f64, t: Transform) {
        paint::fill(px, paint::rrect(x0 as f32, y as f32, (right - x0) as f32, 1.0, 0.0), rgba(255, 255, 255, 14), t);
    }

    /// A row with the control on the right. Returns the next row's y.
    fn inline_row(
        &mut self,
        px: &mut PixmapMut,
        (x0, right, y): (f64, f64, f64),
        label: &str,
        hint: &str,
        t: Transform,
        control: impl FnOnce(&mut Self, &mut PixmapMut, f64),
    ) -> f64 {
        Self::row_text(px, x0, y, label, hint, TEXT_DIM, t);
        control(self, px, y + 36.0);
        Self::separator(px, x0, right, y + 76.0, t);
        y + 77.0
    }

    fn segmented(&mut self, px: &mut PixmapMut, right: f64, cy: f64, c: Choice, t: Transform) {
        let hot = match self.hot {
            Some(Hit::Choice(h, i)) if h == c => Some(i),
            _ => None,
        };
        for (i, r) in widgets::segmented(px, right, cy, c.labels(), self.choice(c), hot, t).into_iter().enumerate() {
            self.hits.push((r, Hit::Choice(c, i)));
        }
    }

    fn stepper(&mut self, px: &mut PixmapMut, right: f64, cy: f64, n: Num, t: Transform) {
        let hot = match self.hot {
            Some(Hit::Step(h, d)) if h == n => Some(d),
            _ => None,
        };
        let (all, minus, plus) = widgets::stepper(px, right, cy, &self.num_label(n), hot, t);
        self.hits.extend([(all, Hit::Stepper(n)), (minus, Hit::Step(n, -1)), (plus, Hit::Step(n, 1))]);
    }

    fn toggle(&mut self, px: &mut PixmapMut, right: f64, cy: f64, f: Flag, on: bool, t: Transform) {
        let r = Rect::new(right - 44.0, cy - 12.0, 44.0, 24.0);
        let hot = self.hit(r, Hit::Toggle(f));
        widgets::toggle(px, right, cy, on, hot, t);
    }

    fn text_box(&mut self, px: &mut PixmapMut, r: Rect, k: TextKind, placeholder: &str, t: Transform) {
        let text = self.shown_text(k);
        let focused = self.focus.as_ref().is_some_and(|(f, _)| *f == k);
        let hot = self.hit(r, Hit::Field(k));
        let f = Field { text: &text, placeholder, focused, valid: Self::text_ok(k, &text), caret: self.caret_shown, hot };
        widgets::text_field(px, r, &f, t);
    }

    fn draw_page(&mut self, px: &mut PixmapMut, x0: f64, right: f64, t: Transform) {
        let w = right - x0;
        let mut y = 76.0;
        match self.page {
            Page::Saving => {
                let folder = tilde(&config::Save::default().folder());
                Self::row_text(px, x0, y, "Folder", "Where Ctrl+S and --no-edit save. Leave empty for your Screenshots folder.", TEXT_DIM, t);
                self.text_box(px, Rect::new(x0, y + 62.0, w, 36.0), TextKind::Folder, &folder, t);
                Self::separator(px, x0, right, y + 118.0, t);
                y += 119.0;
                let pattern = self.shown_text(TextKind::Filename);
                let (hint, color) = if config::filename_ok(&pattern) {
                    (format!("Next file: {}.png", crate::export::file_stamp(&pattern)), TEXT_DIM)
                } else {
                    ("Not a valid pattern: use date codes like %Y %m %d %H %M %S".to_string(), ERROR)
                };
                Self::row_text(px, x0, y, "File name", &hint, color, t);
                self.text_box(px, Rect::new(x0, y + 62.0, w, 36.0), TextKind::Filename, config::DEFAULT_FILENAME, t);
            }
            Page::After => {
                y = self.inline_row(px, (x0, right, y), "Enter key", "What Enter does in the editor", t, |s, px, cy| s.segmented(px, right, cy, Choice::Enter, t));
                let on = self.cfg.after.close;
                self.inline_row(px, (x0, right, y), "Close the editor afterwards", "Off keeps it open after copying or saving", t, |s, px, cy| {
                    s.toggle(px, right, cy, Flag::Close, on, t)
                });
            }
            Page::Editor => {
                // Starting tool: the hovered one names itself.
                let named = match self.hot {
                    Some(Hit::Tool(h)) => h,
                    _ => self.cfg.editor.tool,
                };
                let (_, name, key) = named.info();
                Self::row_text(px, x0, y, "Starting tool", &format!("{name}   ({key})"), TEXT_DIM, t);
                for (i, tool) in Tool::ALL.into_iter().enumerate() {
                    let r = Rect::new(x0 + i as f64 * 44.0, y + 60.0, 38.0, 38.0);
                    let hot = self.hit(r, Hit::Tool(tool));
                    widgets::icon_button(px, r, tool.info().0, tool == self.cfg.editor.tool, hot, t);
                }
                Self::separator(px, x0, right, y + 116.0, t);
                y += 117.0;

                let on = self.cfg.editor.filled;
                y = self.inline_row(px, (x0, right, y), "Filled shapes", "Rectangles and ellipses start filled", t, |s, px, cy| s.toggle(px, right, cy, Flag::Fill, on, t));

                Self::row_text(px, x0, y, "Colours", "Click one to start with it; type a hex code to change it", TEXT_DIM, t);
                let cy = y + 78.0;
                for (i, c) in self.cfg.editor.palette.into_iter().enumerate() {
                    let cx = x0 + 16.0 + i as f64 * 40.0;
                    let hot = self.hit(Rect::new(cx - 17.0, cy - 17.0, 34.0, 34.0), Hit::Swatch(i));
                    widgets::swatch(px, (cx, cy), 13.0, c.color(), i + 1 == self.cfg.editor.color, hot, t);
                }
                self.text_box(px, Rect::new(x0 + 16.0 + 8.0 * 40.0, cy - 17.0, 120.0, 34.0), TextKind::Hex, "#RRGGBB", t);
                Self::separator(px, x0, right, y + 114.0, t);
                y += 115.0;

                Self::row_text(px, x0, y, "Starting sizes", "Line width, text size or marker size, in pixels", TEXT_DIM, t);
                let sized: Vec<Tool> = Tool::ALL.into_iter().filter(|t| t.has_size()).collect();
                let col_w = (w - 24.0) / 2.0;
                for (i, tool) in sized.into_iter().enumerate() {
                    let cx = x0 + (i % 2) as f64 * (col_w + 24.0);
                    let cy = y + 76.0 + (i / 2) as f64 * 40.0;
                    let (icon, name, _) = tool.info();
                    paint::icon(px, icon, (cx + 10.0) as f32, cy as f32, 17.0, TEXT_DIM, t);
                    paint::label(px, name, (cx + 30.0) as f32, (cy - 9.0) as f32, 13.5, Weight::Regular, TEXT, t);
                    self.stepper(px, cx + col_w, cy, Num::Size(tool), t);
                }
            }
            Page::Capture => {
                y = self.inline_row(px, (x0, right, y), "With no command", "What plain `waytorch` captures", t, |s, px, cy| s.segmented(px, right, cy, Choice::Mode, t));
                y = self.inline_row(px, (x0, right, y), "Delay", "Seconds before the screens freeze; -d overrides", t, |s, px, cy| s.stepper(px, right, cy, Num::Delay, t));
                y = self.inline_row(px, (x0, right, y), "Dim the screens", "How dark the region picker makes them", t, |s, px, cy| s.stepper(px, right, cy, Num::Dim, t));
                self.inline_row(px, (x0, right, y), "Capture protocol", "Auto prefers ext-image-copy-capture", t, |s, px, cy| s.segmented(px, right, cy, Choice::Protocol, t));
            }
        }
    }

    fn draw_footer(&mut self, px: &mut PixmapMut, x0: f64, right: f64, h: f64, t: Transform) {
        let top = h - FOOTER;
        Self::separator(px, x0, right, top, t);
        let cy = top + FOOTER / 2.0;
        let reset = widgets::button(px, right, cy, "Reset this page", self.hot == Some(Hit::Reset), t);
        self.hits.push((reset, Hit::Reset));
        let (text, color) = match &self.status {
            Some(s) if s.problem => (s.text.clone(), ERROR),
            Some(s) => (s.text.clone(), ACCENT),
            None => (format!("Changes save as you make them, to {}", tilde(&config::path())), TEXT_DIM),
        };
        let shown = crate::ui::text::fit(&text, (reset.x - x0 - 16.0) as f32, 12.5, Weight::Regular);
        paint::label(px, &shown, x0 as f32, (cy - 9.0) as f32, 12.5, Weight::Regular, color, t);
    }
}

impl Scene for Settings {
    fn draw(&mut self, px: &mut PixmapMut, view: &View) {
        let k = view.scale as f32;
        let t = Transform::from_scale(k, k);
        let (w, h) = view.size;
        self.hits.clear();
        px.fill(WINDOW_BG);
        self.draw_sidebar(px, h, t);
        let (x0, right) = (SIDEBAR + PAD, w - PAD);
        paint::label(px, self.page.title(), x0 as f32, 22.0, 21.0, Weight::Bold, TEXT, t);
        self.draw_page(px, x0, right, t);
        self.draw_footer(px, x0, right, h, t);
        self.hot = self.mouse.and_then(|(x, y)| self.hit_at(x, y));
    }

    fn input(&mut self, ev: Input, mods: Mods) -> Flow {
        match ev {
            Input::Move { x, y } => {
                self.mouse = Some((x, y));
                let h = self.hit_at(x, y);
                if h == self.hot {
                    return Flow::Idle;
                }
                self.hot = h;
                Flow::RedrawAll
            }
            Input::Leave => {
                self.mouse = None;
                self.hot = None;
                Flow::RedrawAll
            }
            Input::Press { x, y, button: Button::Left } => self.click(self.hit_at(x, y)),
            Input::Scroll { x, y, steps } => match self.hit_at(x, y) {
                Some(Hit::Stepper(n) | Hit::Step(n, _)) => {
                    self.step(n, if steps < 0.0 { 1 } else { -1 });
                    self.changed();
                    Flow::RedrawAll
                }
                _ => Flow::Idle,
            },
            Input::Key { sym, text } if self.focus.is_some() => self.type_key(sym, text, mods),
            Input::Key { sym, .. } => {
                let i = Page::ALL.iter().position(|p| *p == self.page).unwrap_or(0);
                match sym {
                    Keysym::Escape => Flow::Quit,
                    Keysym::w | Keysym::W | Keysym::q | Keysym::Q if mods.ctrl => Flow::Quit,
                    Keysym::Up => {
                        self.page = Page::ALL[(i + 3) % 4];
                        Flow::RedrawAll
                    }
                    Keysym::Down => {
                        self.page = Page::ALL[(i + 1) % 4];
                        Flow::RedrawAll
                    }
                    _ => Flow::Idle,
                }
            }
            Input::Press { .. } | Input::Release { .. } | Input::Files(_) => Flow::Idle,
        }
    }

    fn cursor(&self, _: Mods) -> Cursor {
        match self.hot {
            Some(Hit::Field(_)) => Cursor::Text,
            Some(Hit::Stepper(_)) | None => Cursor::Default,
            Some(_) => Cursor::Pointer,
        }
    }

    fn tick(&mut self) -> Flow {
        let mut flow = Flow::Idle;
        let caret = self.focus.is_some() && (self.caret_since.elapsed().as_millis() / CARET_BLINK.as_millis()).is_multiple_of(2);
        if caret != self.caret_shown {
            self.caret_shown = caret;
            flow = Flow::RedrawAll;
        }
        if self.status.as_ref().is_some_and(|s| !s.problem && s.since.elapsed() > SAVED_FOR) {
            self.status = None;
            flow = Flow::RedrawAll;
        }
        flow
    }
}

/// `p` with the home folder shown as `~`.
fn tilde(p: &Path) -> String {
    match p.strip_prefix(config::home()) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

/// The clipboard's text, or nothing.
fn paste() -> String {
    let bytes = crate::import::clipboard(wl_clipboard_rs::paste::MimeType::Text).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    //! Renders every page offscreen: `WAYTORCH_PREVIEW=dir cargo test settings`.
    use super::*;

    fn frame(s: &mut Settings) -> tiny_skia::Pixmap {
        let mut px = tiny_skia::Pixmap::new(SIZE.0, SIZE.1).unwrap();
        s.draw(&mut px.as_mut(), &View { size: (SIZE.0 as f64, SIZE.1 as f64), scale: 1.0, ..View::default() });
        px
    }

    fn click_on(s: &mut Settings, h: Hit) {
        let (r, _) = *s.hits.iter().find(|(_, x)| *x == h).unwrap_or_else(|| panic!("{h:?} not on screen"));
        let (x, y) = r.center();
        s.input(Input::Press { x, y, button: Button::Left }, Mods::default());
        frame(s);
    }

    #[test]
    fn settings_pages_render_and_respond() {
        let mut s = Settings::new(Config::default(), None);
        // Never write the real config from a test.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", std::env::temp_dir().join(format!("waytorch-settings-{}", std::process::id()))) };
        for p in Page::ALL {
            s.page = p;
            let px = frame(&mut s);
            if let Ok(dir) = std::env::var("WAYTORCH_PREVIEW") {
                px.save_png(format!("{dir}/settings_{p:?}.png")).unwrap();
            }
        }
        s.page = Page::Capture;
        frame(&mut s);
        click_on(&mut s, Hit::Step(Num::Delay, 1));
        click_on(&mut s, Hit::Choice(Choice::Mode, 1));
        assert_eq!((s.cfg.capture.delay, s.cfg.capture.mode), (1, Mode::Full));
        s.page = Page::Editor;
        frame(&mut s);
        click_on(&mut s, Hit::Swatch(4));
        click_on(&mut s, Hit::Field(TextKind::Hex));
        for _ in 0..7 {
            s.input(Input::Key { sym: Keysym::BackSpace, text: None }, Mods::default());
        }
        s.input(Input::Key { sym: Keysym::from_char('#'), text: Some("#00ff00".into()) }, Mods::default());
        assert_eq!(s.cfg.editor.palette[4], Rgb(0, 255, 0));
        assert_eq!(config::load().0, s.cfg, "every change is on disk");
    }
}
