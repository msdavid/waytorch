//! The floating toolbar at the bottom of the editor: tools, fill, colours,
//! eyedropper, size, stacking order, and the open/undo/redo/copy/save
//! actions. Every button names its key in a tooltip. A second, vertical
//! bar of the same thickness stands at the right edge for the tools with
//! options: text and speech bubbles (font, blending in), arrows (kind) and
//! crop (what fills the canvas past the screenshot).

use tiny_skia::{PixmapMut, Transform};

use super::tool::Tool;
use crate::config::{ArrowKind, EnterAction, Expand, Rgb};
use crate::geom::Rect;
use crate::ui::paint::{self, Icon, rgba};
use crate::ui::text::{self, Weight};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Open,
    Raise,
    Lower,
    Undo,
    Redo,
    Copy,
    Save,
}

/// The options bar's buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opt {
    Font,
    Snap,
    Fringe,
    Soft,
    Noise,
    /// Draw arrows of this kind.
    Arrow(ArrowKind),
    /// Fill the canvas past the screenshot like this.
    Expand(Expand),
}

/// Which options bar stands at the right edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bar {
    /// Text and speech bubbles: font and blending in.
    Text,
    /// The arrow tool: its kinds.
    Arrow,
    /// The crop tool: what fills the canvas past the screenshot.
    Crop,
}

/// What the options bar shows: the look of text, or the kind of arrow.
#[derive(Clone, Debug)]
pub enum Options {
    /// For text tool `tool`.
    Text {
        tool: Tool,
        look: crate::config::TextLook,
    },
    Arrow(ArrowKind),
    Crop(Expand),
}

impl Options {
    pub fn bar(&self) -> Bar {
        match self {
            Options::Text { .. } => Bar::Text,
            Options::Arrow(_) => Bar::Arrow,
            Options::Crop(_) => Bar::Crop,
        }
    }

    fn look(&self) -> crate::config::TextLook {
        match self {
            Options::Text { look, .. } => look.clone(),
            Options::Arrow(_) | Options::Crop(_) => Default::default(),
        }
    }
}

impl Bar {
    const ALL: [Bar; 3] = [Bar::Text, Bar::Arrow, Bar::Crop];

    pub fn of(tool: Tool) -> Option<Bar> {
        match tool {
            t if t.is_text() => Some(Bar::Text),
            Tool::Arrow => Some(Bar::Arrow),
            Tool::Crop => Some(Bar::Crop),
            _ => None,
        }
    }

    fn opts(self) -> Vec<Opt> {
        match self {
            Bar::Text => vec![Opt::Font, Opt::Snap, Opt::Fringe, Opt::Soft, Opt::Noise],
            Bar::Arrow => ArrowKind::ALL.map(Opt::Arrow).to_vec(),
            Bar::Crop => Expand::ALL.map(Opt::Expand).to_vec(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Tool(Tool),
    /// A button on the options bar.
    Opt(Opt),
    Fill,
    Color(usize),
    /// The eyedropper, showing the colour it last picked.
    Pick,
    Size,
    Action(Action),
}

impl Item {
    pub fn tooltip(self, st: &Status) -> String {
        match self {
            Item::Tool(t) => {
                let (_, name, key) = t.info();
                format!("{name}   {key}")
            }
            Item::Opt(o) => {
                let l = st.options.as_ref().map(Options::look).unwrap_or_default();
                let onoff = |b: bool| if b { "on" } else { "off" };
                let step = "click for more, Shift+click for less, or scroll";
                match o {
                    Opt::Arrow(k) => k.name().into(),
                    Opt::Expand(e) => e.name().into(),
                    Opt::Font => format!("Font: {}", if l.font.is_empty() { text::BUILTIN_FONT } else { &l.font }),
                    Opt::Snap => format!("Snap to pixels, like screen text: {}", onoff(l.snap)),
                    Opt::Fringe => format!("Colour fringes of LCD text: {}", onoff(l.fringe)),
                    Opt::Soft if l.soft == 0.0 => format!("Softness: off  ·  {step}"),
                    Opt::Soft => format!("Softness: {} px  ·  {step}", l.soft),
                    Opt::Noise if l.noise == 0 => format!("Compression: off  ·  {step}"),
                    Opt::Noise => format!("Compression: {} of {}  ·  {step}", l.noise, crate::config::TextLook::NOISE_MAX),
                }
            }
            Item::Fill => "Filled shapes   F".into(),
            Item::Color(i) => format!("{}   {}", st.palette[i].name(), i + 1),
            Item::Pick => match st.custom {
                Some(c) => format!("Picked {}  ·  pick another from the screen   I", String::from(c)),
                None => "Pick a colour from the screen   I".into(),
            },
            Item::Action(Action::Open) => "Add a picture   Ctrl+O  ·  or paste one (Ctrl+V) or drop it here".into(),
            Item::Size => "Size: scroll anywhere, or [ and ]".into(),
            Item::Action(Action::Raise) => "Bring forward   Page Up  ·  to the front: Home or Shift+click".into(),
            Item::Action(Action::Lower) => "Send backward   Page Down  ·  to the back: End or Shift+click".into(),
            Item::Action(Action::Undo) => "Undo   Ctrl+Z".into(),
            Item::Action(Action::Redo) => "Redo   Ctrl+Shift+Z".into(),
            Item::Action(a @ (Action::Copy | Action::Save)) => {
                let save = a == Action::Save;
                let what = if save { "Save" } else { "Copy" };
                let then = if st.close { " and close" } else { "" };
                let key = if save { "Ctrl+S" } else { "Ctrl+C" };
                let enter = if (st.enter == EnterAction::Save) == save { " / Enter" } else { "" };
                format!("{what}{then}   {key}{enter}")
            }
        }
    }
}

const BTN: f64 = 36.0;
const GAP: f64 = 4.0;
const PAD: f64 = 8.0;
const SEP: f64 = 14.0;
const SWATCH: f64 = 24.0;
const SIZE_W: f64 = 52.0;
pub const HEIGHT: f64 = BTN + PAD * 2.0;
/// Distance from the window bottom.
pub const MARGIN: f64 = 14.0;

/// What the toolbar shows right now.
pub struct Status {
    pub tool: Tool,
    pub filled: bool,
    pub color: usize,
    /// The size control's value (logical px); None where size means nothing.
    pub size: Option<f64>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The selected object can go up / down the stack.
    pub can_raise: bool,
    pub can_lower: bool,
    pub palette: [Rgb; 8],
    /// The eyedropper's colour; `color == CUSTOM` selects it.
    pub custom: Option<Rgb>,
    pub enter: EnterAction,
    pub close: bool,
    /// What the options bar shows; None hides it.
    pub options: Option<Options>,
}

/// [`Status::color`] when drawing with the eyedropper's colour.
pub const CUSTOM: usize = crate::config::DEFAULT_PALETTE.len();

/// The colour `color` names: a palette entry, or [`CUSTOM`] for the picked one.
pub fn color_of(palette: &[Rgb; CUSTOM], color: usize, custom: Option<Rgb>) -> Rgb {
    palette.get(color).copied().or(custom).unwrap_or(palette[0])
}

impl Status {
    pub fn current(&self) -> Rgb {
        color_of(&self.palette, self.color, self.custom)
    }
}

pub struct Toolbar {
    /// Buttons in toolbar-local units (before `scale`).
    items: Vec<(Rect, Item)>,
    seps: Vec<f64>,
    width: f64,
    /// Toolbar → scene.
    origin: (f64, f64),
    scale: f64,
    /// Each options bar: its buttons in its own local units, its height,
    /// and where it sits (bar → scene); indexed by [`Bar`].
    bars: [OptBar; Bar::ALL.len()],
}

struct OptBar {
    opts: Vec<(Rect, Opt)>,
    h: f64,
    origin: (f64, f64),
}

impl OptBar {
    fn new(bar: Bar) -> OptBar {
        let mut opts = Vec::new();
        let mut y = PAD;
        for o in bar.opts() {
            let h = if matches!(o, Opt::Soft | Opt::Noise) { BTN + VALUE_H } else { BTN };
            opts.push((Rect::new(PAD, y, BTN, h), o));
            y += h + GAP;
        }
        OptBar { opts, h: y - GAP + PAD, origin: (0.0, 0.0) }
    }
}

/// Options bar buttons with a value under the icon are this much taller.
const VALUE_H: f64 = 14.0;

impl Toolbar {
    pub fn new() -> Self {
        let mut items = Vec::new();
        let mut seps = Vec::new();
        let mut x = PAD;
        let push = |items: &mut Vec<(Rect, Item)>, w: f64, it: Item, x: &mut f64| {
            let h = if matches!(it, Item::Color(_)) { SWATCH } else { BTN };
            items.push((Rect::new(*x, PAD + (BTN - h) / 2.0, w, h), it));
            *x += w + GAP;
        };
        for t in Tool::ALL {
            push(&mut items, BTN, Item::Tool(t), &mut x);
        }
        let sep = |seps: &mut Vec<f64>, x: &mut f64| {
            seps.push(*x - GAP + SEP / 2.0);
            *x += SEP - GAP;
        };
        sep(&mut seps, &mut x);
        push(&mut items, BTN, Item::Fill, &mut x);
        for i in 0..8 {
            push(&mut items, SWATCH, Item::Color(i), &mut x);
        }
        push(&mut items, BTN, Item::Pick, &mut x);
        push(&mut items, SIZE_W, Item::Size, &mut x);
        sep(&mut seps, &mut x);
        for a in [Action::Raise, Action::Lower] {
            push(&mut items, BTN, Item::Action(a), &mut x);
        }
        sep(&mut seps, &mut x);
        for a in [Action::Open, Action::Undo, Action::Redo, Action::Copy, Action::Save] {
            push(&mut items, BTN, Item::Action(a), &mut x);
        }
        let width = x - GAP + PAD;
        let bars = Bar::ALL.map(OptBar::new);
        Toolbar { items, seps, width, origin: (0.0, 0.0), scale: 1.0, bars }
    }

    /// Centre along the bottom of a window, shrinking to fit narrow ones.
    pub fn layout(&mut self, win_w: f64, win_h: f64) {
        self.scale = ((win_w - 16.0) / self.width).min(1.0);
        let w = self.width * self.scale;
        self.origin = ((win_w - w) / 2.0, win_h - MARGIN - HEIGHT * self.scale);
        // At the right edge, centred in the space above the bottom bar.
        let bottom = self.origin.1;
        for b in &mut self.bars {
            let h = b.h * self.scale;
            b.origin = (win_w - MARGIN - HEIGHT * self.scale, ((bottom - h) / 2.0).max(MARGIN));
        }
    }

    fn bar(&self, bar: Bar) -> &OptBar {
        &self.bars[bar as usize]
    }

    /// Scene rectangle options bar `bar` covers (when shown).
    pub fn opts_bounds(&self, bar: Bar) -> Rect {
        let b = self.bar(bar);
        Rect::new(b.origin.0, b.origin.1, HEIGHT * self.scale, b.h * self.scale)
    }

    fn opt_to_scene(&self, bar: Bar, r: Rect) -> Rect {
        scaled(r, self.bar(bar).origin, self.scale)
    }

    /// Scene rectangle the toolbar covers.
    pub fn bounds(&self) -> Rect {
        Rect::new(self.origin.0, self.origin.1, self.width * self.scale, HEIGHT * self.scale)
    }

    fn to_scene(&self, r: Rect) -> Rect {
        scaled(r, self.origin, self.scale)
    }

    /// Where `item` sits, in scene coordinates.
    pub fn item_rect(&self, item: Item) -> Option<Rect> {
        match item {
            Item::Opt(o) => Bar::ALL.into_iter().find_map(|b| self.bar(b).opts.iter().find(|(_, it)| *it == o).map(|(r, _)| self.opt_to_scene(b, *r))),
            _ => self.items.iter().find(|(_, it)| *it == item).map(|(r, _)| self.to_scene(*r)),
        }
    }

    /// The button at (x, y); an options bar counts only while it shows.
    pub fn item_at(&self, x: f64, y: f64, bar: Option<Bar>) -> Option<(Item, Rect)> {
        let main = self.items.iter().map(|(r, it)| (*it, self.to_scene(*r)));
        let side = bar.into_iter().flat_map(|b| self.bar(b).opts.iter().map(move |(r, o)| (Item::Opt(*o), self.opt_to_scene(b, *r))));
        main.chain(side).find(|(_, r)| r.inflate(GAP / 2.0).contains(x, y))
    }

    /// The options bar `st.options` asks for, if any.
    fn draw_opts(&self, px: &mut PixmapMut, t: Transform, st: &Status, hover: Option<Item>) {
        let Some(opts) = &st.options else { return };
        let ob = self.bar(opts.bar());
        let l = opts.look();
        let t = t.pre_translate(ob.origin.0 as f32, ob.origin.1 as f32).pre_scale(self.scale as f32, self.scale as f32);
        paint::panel(px, 0.0, 0.0, HEIGHT as f32, ob.h as f32, 14.0, t);
        for &(r, o) in &ob.opts {
            let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            let on = match o {
                Opt::Arrow(k) => matches!(opts, Options::Arrow(a) if *a == k),
                Opt::Expand(e) => matches!(opts, Options::Crop(x) if *x == e),
                Opt::Font => false,
                Opt::Snap => l.snap,
                Opt::Fringe => l.fringe,
                Opt::Soft => l.soft > 0.0,
                Opt::Noise => l.noise > 0,
            };
            lit(px, (x, y, w, h), on, hover == Some(Item::Opt(o)), t);
            let cx = x + w / 2.0;
            let cy = y + BTN as f32 / 2.0;
            match o {
                // A small arrow of that kind, drawn by the real renderer.
                Opt::Arrow(k) => {
                    // Drawn 2.5× and scaled down, so heads keep their real proportions.
                    let shape = super::doc::Shape::Arrow { a: (-20.0, 20.0), b: (20.0, -20.0), kind: k, bend: 0.25 };
                    let o = super::doc::Object { shape, color: paint::TEXT, size: 4.0, angle: 0.0 };
                    o.render(px, t.pre_translate(cx, cy).pre_scale(0.4, 0.4), &tiny_skia::Pixmap::new(1, 1).expect("1×1"));
                }
                // A screenshot with its canvas grown round it.
                Opt::Expand(e) => {
                    let (s, m) = (18.0, 5.0);
                    match e {
                        Expand::Edge => paint::fill(px, paint::rrect(cx - s / 2.0, cy - s / 2.0, s, s, 2.0), rgba(120, 175, 235, 255), t),
                        Expand::Transparent => {
                            for (i, j) in [(0, 0), (1, 1), (2, 2), (0, 2), (2, 0)] {
                                let q = s / 3.0;
                                let r = paint::rrect(cx - s / 2.0 + i as f32 * q, cy - s / 2.0 + j as f32 * q, q, q, 0.0);
                                paint::fill(px, r, paint::TEXT_DIM, t);
                            }
                        }
                    }
                    paint::stroke(px, paint::rrect(cx - s / 2.0, cy - s / 2.0, s, s, 2.0), paint::TEXT, 1.0, t);
                    paint::fill(px, paint::rrect(cx - s / 2.0 + m, cy - s / 2.0 + m, s - 2.0 * m, s - 2.0 * m, 1.0), paint::TEXT, t);
                }
                // "Aa" in the font itself.
                Opt::Font => {
                    let face = l.face();
                    let tw = text::width("Aa", 17.0, face);
                    let base = cy + text::caret_span(17.0, face).0 / 2.0;
                    paint::fill(px, text::line_path("Aa", 17.0, face, cx - tw / 2.0, base), paint::TEXT, t);
                }
                Opt::Snap => paint::icon(px, Icon::Snap, cx, cy, 20.0, paint::TEXT, t),
                // Three stripes in the colours of an LCD pixel.
                Opt::Fringe => {
                    for (i, c) in [rgba(255, 90, 90, 255), rgba(90, 220, 110, 255), rgba(90, 150, 255, 255)].into_iter().enumerate() {
                        let sx = cx - 7.5 + i as f32 * 5.5;
                        paint::fill(px, paint::rrect(sx, cy - 8.0, 4.0, 16.0, 1.5), c, t);
                    }
                }
                Opt::Soft | Opt::Noise => {
                    let icon = if o == Opt::Soft { Icon::Soft } else { Icon::Noise };
                    paint::icon(px, icon, cx, cy, 18.0, paint::TEXT, t);
                    let v = match o {
                        Opt::Soft if l.soft > 0.0 => format!("{}", l.soft),
                        Opt::Noise if l.noise > 0 => l.noise.to_string(),
                        _ => "off".into(),
                    };
                    let c = if on { paint::TEXT } else { paint::TEXT_DIM };
                    let tw = text::width(&v, 10.5, Weight::Bold);
                    paint::label(px, &v, cx - tw / 2.0, y + BTN as f32 - 6.0, 10.5, Weight::Bold, c, t);
                }
            }
        }
    }

    pub fn draw(&self, px: &mut PixmapMut, t: Transform, st: &Status, hover: Option<Item>) {
        self.draw_opts(px, t, st, hover);
        let t = t.pre_translate(self.origin.0 as f32, self.origin.1 as f32).pre_scale(self.scale as f32, self.scale as f32);
        paint::panel(px, 0.0, 0.0, self.width as f32, HEIGHT as f32, 14.0, t);
        for &x in &self.seps {
            let (x, y0) = (x as f32, (PAD + 8.0) as f32);
            paint::fill(px, paint::rrect(x - 0.5, y0, 1.0, (BTN - 16.0) as f32, 0.0), paint::PANEL_BORDER, t);
        }
        for &(r, it) in &self.items {
            let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let hovered = hover == Some(it);
            match it {
                Item::Opt(_) => {}
                Item::Tool(tool) => {
                    let active = st.tool == tool;
                    if active {
                        shade(px, (x, y, w, h), paint::ACCENT, t);
                    } else if hovered {
                        shade(px, (x, y, w, h), paint::HOVER, t);
                    }
                    let c = if active { paint::WHITE } else { paint::TEXT };
                    paint::icon(px, tool.info().0, cx, cy, 20.0, c, t);
                }
                Item::Fill => {
                    let usable = st.tool.has_fill() || st.tool == Tool::Select;
                    lit(px, (x, y, w, h), st.filled, hovered, t);
                    let c = if usable { paint::TEXT } else { paint::TEXT_DIM };
                    let icon = if st.filled { Icon::Fill } else { Icon::Rect };
                    paint::icon(px, icon, cx, cy, 20.0, c, t);
                }
                Item::Color(i) => {
                    let rad = w / 2.0 - 3.0;
                    let rad = if hovered { rad + 1.0 } else { rad };
                    if st.color == i {
                        paint::stroke(px, paint::circle(cx, cy, w / 2.0), paint::WHITE, 2.0, t);
                    }
                    paint::fill(px, paint::circle(cx, cy, rad), st.palette[i].color(), t);
                    paint::stroke(px, paint::circle(cx, cy, rad), rgba(0, 0, 0, 70), 1.0, t);
                }
                Item::Pick => {
                    lit(px, (x, y, w, h), false, hovered, t);
                    let mut ink = paint::TEXT;
                    if let Some(c) = st.custom {
                        let rad = SWATCH as f32 / 2.0 - 3.0;
                        if st.color == CUSTOM {
                            paint::stroke(px, paint::circle(cx, cy, SWATCH as f32 / 2.0), paint::WHITE, 2.0, t);
                        }
                        paint::fill(px, paint::circle(cx, cy, rad), c.color(), t);
                        // Dark ink on light colours, light on dark.
                        let light = 0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32 > 150.0;
                        ink = if light { rgba(0, 0, 0, 200) } else { paint::WHITE };
                    }
                    let size = if st.custom.is_some() { 13.0 } else { 20.0 };
                    paint::icon(px, Icon::Eyedropper, cx, cy, size, ink, t);
                }
                Item::Size => {
                    lit(px, (x, y, w, h), false, hovered, t);
                    let (c, s) = match st.size {
                        Some(size) => {
                            let dot = (size as f32 / 6.0).clamp(1.5, 7.0);
                            paint::fill(px, paint::circle(x + 12.0, cy, dot), st.current().color(), t);
                            (paint::TEXT, format!("{}", size.round()))
                        }
                        None => (paint::TEXT_DIM, "–".into()),
                    };
                    let tw = text::width(&s, 13.0, Weight::Bold);
                    paint::label(px, &s, x + w - 8.0 - tw, cy - text::line_height(13.0) / 2.0, 13.0, Weight::Bold, c, t);
                }
                Item::Action(a) => {
                    let enabled = match a {
                        Action::Undo => st.can_undo,
                        Action::Redo => st.can_redo,
                        Action::Raise => st.can_raise,
                        Action::Lower => st.can_lower,
                        _ => true,
                    };
                    let primary = a == Action::Copy;
                    if primary {
                        let c = if hovered { paint::with_alpha(paint::ACCENT, 0.85) } else { paint::ACCENT };
                        shade(px, (x, y, w, h), c, t);
                    } else {
                        lit(px, (x, y, w, h), false, hovered && enabled, t);
                    }
                    let icon = match a {
                        Action::Open => Icon::Open,
                        Action::Raise => Icon::Raise,
                        Action::Lower => Icon::Lower,
                        Action::Undo => Icon::Undo,
                        Action::Redo => Icon::Redo,
                        Action::Copy => Icon::Copy,
                        Action::Save => Icon::Save,
                    };
                    let c = if primary {
                        paint::WHITE
                    } else if enabled {
                        paint::TEXT
                    } else {
                        paint::TEXT_DIM
                    };
                    paint::icon(px, icon, cx, cy, 20.0, c, t);
                }
            }
        }
    }
}

/// `r`, in a bar's own units, placed at `origin` and scaled.
fn scaled(r: Rect, origin: (f64, f64), scale: f64) -> Rect {
    Rect::new(origin.0 + r.x * scale, origin.1 + r.y * scale, r.w * scale, r.h * scale)
}

/// A button's background in `c`.
fn shade(px: &mut PixmapMut, (x, y, w, h): (f32, f32, f32, f32), c: tiny_skia::Color, t: Transform) {
    paint::fill(px, paint::rrect(x, y, w, h, 10.0), c, t);
}

/// A toggle button's background: tinted while `on`, else lit under the pointer.
fn lit(px: &mut PixmapMut, r: (f32, f32, f32, f32), on: bool, hovered: bool, t: Transform) {
    if on {
        shade(px, r, paint::with_alpha(paint::ACCENT, 0.35), t);
    } else if hovered {
        shade(px, r, paint::HOVER, t);
    }
}
