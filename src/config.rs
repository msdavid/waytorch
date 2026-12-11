//! User settings: `$XDG_CONFIG_HOME/waytorch/config.toml`, edited by hand or
//! with `waytorch config`. Every key is optional; a missing or broken file
//! means defaults, so waytorch always starts.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tiny_skia::Color;

use crate::editor::Tool;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub save: Save,
    pub after: After,
    pub editor: Editor,
    pub capture: Capture,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Save {
    /// Empty = `$XDG_PICTURES_DIR/Screenshots`. `~` is expanded.
    pub dir: String,
    /// strftime pattern; `.png` is appended.
    pub filename: String,
}

impl Default for Save {
    fn default() -> Self {
        Save { dir: String::new(), filename: DEFAULT_FILENAME.into() }
    }
}

impl Save {
    /// The folder saves go to, `~` expanded.
    pub fn folder(&self) -> PathBuf {
        let dir = self.dir.trim();
        if dir.is_empty() {
            return crate::export::screenshots_dir();
        }
        match dir.strip_prefix("~") {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => home().join(rest.trim_start_matches('/')),
            _ => PathBuf::from(dir),
        }
    }
}

pub const DEFAULT_FILENAME: &str = "Screenshot_%Y-%m-%d_%H-%M-%S";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct After {
    /// What Enter does in the editor.
    pub enter: EnterAction,
    /// Close the editor after copying or saving.
    pub close: bool,
}

impl Default for After {
    fn default() -> Self {
        After { enter: EnterAction::Copy, close: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum EnterAction {
    Copy,
    /// Save to a file (and copy, as saving always does).
    Save,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    pub tool: Tool,
    /// Starting colour, 1-based like its key.
    pub color: usize,
    pub palette: [Rgb; 8],
    pub filled: bool,
    pub sizes: Sizes,
    /// How new texts and speech bubbles look.
    pub text: TextLook,
    pub bubble: TextLook,
    /// The kind of arrow the arrow tool draws.
    pub arrow: ArrowKind,
    /// What fills the canvas where a crop reaches past the screenshot.
    pub expand: Expand,
    /// Show what the tool in hand can do, above the toolbar, for a few
    /// seconds after it changes. `?` or F1 shows it either way.
    pub hints: bool,
}

/// What fills the canvas where the crop reaches past the screenshot.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Expand {
    /// Each side takes the colour most of the screenshot's edge there has.
    #[default]
    Edge,
    Transparent,
}

impl Expand {
    pub const ALL: [Expand; 2] = [Expand::Edge, Expand::Transparent];

    pub fn name(self) -> &'static str {
        match self {
            Expand::Edge => "Expand with the edge colour: drag the crop past the screenshot",
            Expand::Transparent => "Expand with transparency: drag the crop past the screenshot",
        }
    }
}

/// What an arrow looks like.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum ArrowKind {
    /// A line with a filled head.
    #[default]
    Plain,
    /// One solid shape, thin at the tail and wide at the head.
    Tapered,
    /// Heads at both ends.
    Double,
    /// A bendable arc.
    Curved,
    /// A wide outlined arrow, hollow inside.
    Block,
}

impl ArrowKind {
    pub const ALL: [ArrowKind; 5] = [ArrowKind::Plain, ArrowKind::Tapered, ArrowKind::Double, ArrowKind::Curved, ArrowKind::Block];

    pub fn name(self) -> &'static str {
        match self {
            ArrowKind::Plain => "Arrow",
            ArrowKind::Tapered => "Tapered arrow",
            ArrowKind::Double => "Double-headed arrow",
            ArrowKind::Curved => "Curved arrow: drag its middle dot to bend it",
            ArrowKind::Block => "Block arrow",
        }
    }
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            tool: Tool::Arrow,
            color: 1,
            palette: DEFAULT_PALETTE.map(|(c, _)| c),
            filled: false,
            sizes: Sizes::default(),
            text: TextLook::default(),
            bubble: TextLook::default(),
            arrow: ArrowKind::default(),
            expand: Expand::default(),
            hints: true,
        }
    }
}

/// A text's font, and how much it imitates text captured in the
/// screenshot rather than drawn on it. Everything off is plain, sharp text.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct TextLook {
    /// An installed font family; empty for the built-in Adwaita Sans.
    pub font: String,
    /// Line letters up on whole pixels, as a screen does.
    pub snap: bool,
    /// The red and blue edges of LCD (ClearType-style) text.
    pub fringe: bool,
    /// Blur, in image pixels (0 to 1.5, in tenths).
    pub soft: f64,
    /// JPEG compression, 0 (none) to 20 (heavy).
    pub noise: u8,
}

impl TextLook {
    /// Softness goes in steps of a tenth of a pixel up to this.
    pub const SOFT_MAX: f64 = 1.5;
    pub const NOISE_MAX: u8 = 20;

    /// Whether any effect is on, so it must be rendered as a captured patch.
    pub fn blends(&self) -> bool {
        self.snap || self.fringe || self.soft > 0.0 || self.noise > 0
    }

    pub fn face(&self) -> crate::ui::text::Face {
        crate::ui::text::face(&self.font)
    }

    fn sanitized(mut self) -> Self {
        self.soft = if self.soft.is_finite() { ((self.soft * 10.0).round() / 10.0).clamp(0.0, Self::SOFT_MAX) } else { 0.0 };
        self.noise = self.noise.min(Self::NOISE_MAX);
        self
    }

    pub fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        use std::hash::Hash;
        (&self.font, self.snap, self.fringe, self.soft.to_bits(), self.noise).hash(h);
    }
}

pub const DEFAULT_PALETTE: [(Rgb, &str); 8] = [
    (Rgb(255, 59, 48), "Red"),
    (Rgb(255, 149, 0), "Orange"),
    (Rgb(255, 214, 10), "Yellow"),
    (Rgb(52, 199, 89), "Green"),
    (Rgb(10, 132, 255), "Blue"),
    (Rgb(175, 82, 222), "Purple"),
    (Rgb(28, 28, 30), "Black"),
    (Rgb(255, 255, 255), "White"),
];

/// Starting size per tool, logical px (stroke width, font size or radius).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Sizes {
    pub pencil: f64,
    pub line: f64,
    pub arrow: f64,
    pub rect: f64,
    pub ellipse: f64,
    pub marker: f64,
    pub text: f64,
    pub bubble: f64,
    pub counter: f64,
    pub pixelate: f64,
}

impl Default for Sizes {
    fn default() -> Self {
        let d = Tool::default_size;
        Sizes {
            pencil: d(Tool::Pencil),
            line: d(Tool::Line),
            arrow: d(Tool::Arrow),
            rect: d(Tool::Rect),
            ellipse: d(Tool::Ellipse),
            marker: d(Tool::Marker),
            text: d(Tool::Text),
            bubble: d(Tool::Bubble),
            counter: d(Tool::Counter),
            pixelate: d(Tool::Pixelate),
        }
    }
}

impl Sizes {
    pub const MIN: f64 = 1.0;
    pub const MAX: f64 = 120.0;

    /// The size setting for `t`; None for tools without one.
    pub fn get_mut(&mut self, t: Tool) -> Option<&mut f64> {
        Some(match t {
            Tool::Pencil => &mut self.pencil,
            Tool::Line => &mut self.line,
            Tool::Arrow => &mut self.arrow,
            Tool::Rect => &mut self.rect,
            Tool::Ellipse => &mut self.ellipse,
            Tool::Marker => &mut self.marker,
            Tool::Text => &mut self.text,
            Tool::Bubble => &mut self.bubble,
            Tool::Counter => &mut self.counter,
            Tool::Pixelate => &mut self.pixelate,
            Tool::Select | Tool::Clone | Tool::Emoji | Tool::Crop => return None,
        })
    }

    pub fn get(&self, t: Tool) -> f64 {
        self.clone().get_mut(t).map_or(t.default_size(), |s| *s)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Capture {
    /// What `waytorch` does with no command.
    pub mode: Mode,
    /// Seconds to wait before the screens freeze.
    pub delay: u32,
    /// How much the region picker darkens the screens, in percent.
    pub dim: u32,
    pub protocol: Protocol,
}

impl Default for Capture {
    fn default() -> Self {
        Capture { mode: Mode::Region, delay: 0, dim: 55, protocol: Protocol::Auto }
    }
}

impl Capture {
    pub const MAX_DELAY: u32 = 60;
    pub const MAX_DIM: u32 = 90;
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Region,
    Full,
    Screen,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    /// ext-image-copy-capture when offered, else wlr-screencopy.
    Auto,
    Ext,
    Wlr,
}

/// An opaque colour, written `"#RRGGBB"`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn color(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, 255)
    }

    /// The colour's name if it is one of the defaults, else its hex.
    pub fn name(self) -> String {
        DEFAULT_PALETTE.iter().find(|(c, _)| *c == self).map_or_else(|| self.into(), |(_, n)| n.to_string())
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        let hex = s.trim().trim_start_matches('#');
        let v = (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten();
        v.map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)).ok_or_else(|| format!("{s:?} is not a #RRGGBB colour"))
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> String {
        format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)
    }
}

/// Whether `pattern` is a strftime pattern chrono can format (an invalid one
/// would panic at save time) that yields a usable file name.
pub fn filename_ok(pattern: &str) -> bool {
    use chrono::format::{Item, StrftimeItems};
    !pattern.trim().is_empty() && !StrftimeItems::new(pattern).any(|i| matches!(i, Item::Error))
}

impl Config {
    /// Pull hand-edited values into range. Saving through the UI never needs it.
    fn sanitized(mut self) -> Self {
        let d = Config::default();
        if !filename_ok(&self.save.filename) {
            self.save.filename = d.save.filename;
        }
        self.editor.color = self.editor.color.clamp(1, 8);
        for t in Tool::ALL {
            if let Some(s) = self.editor.sizes.get_mut(t) {
                *s = s.clamp(Sizes::MIN, Sizes::MAX);
            }
        }
        self.editor.text = self.editor.text.sanitized();
        self.editor.bubble = self.editor.bubble.sanitized();
        self.capture.delay = self.capture.delay.min(Capture::MAX_DELAY);
        self.capture.dim = self.capture.dim.min(Capture::MAX_DIM);
        self
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into()))
}

pub fn path() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"));
    config.join("waytorch").join("config.toml")
}

/// The settings, and a message if the file exists but could not be used.
pub fn load() -> (Config, Option<String>) {
    load_from(&path())
}

fn load_from(path: &Path) -> (Config, Option<String>) {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Config::default(), None),
        Err(e) => (Config::default(), Some(format!("cannot read {}: {e}", path.display()))),
        Ok(s) => match toml::from_str::<Config>(&s) {
            Ok(c) => (c.sanitized(), None),
            Err(e) => (Config::default(), Some(format!("{}: {}", path.display(), e.message()))),
        },
    }
}

/// Write atomically, so a crash never leaves half a file.
pub fn save(cfg: &Config) -> Result<()> {
    save_to(cfg, &path())
}

fn save_to(cfg: &Config, path: &Path) -> Result<()> {
    let dir = path.parent().context("config path has no folder")?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, toml::to_string(cfg)?).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("waytorch-cfg-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join("config.toml")
    }

    #[test]
    fn round_trips() {
        let p = tmp("rt");
        let mut c = Config::default();
        c.editor.palette[2] = Rgb(1, 2, 3);
        c.editor.tool = Tool::Pixelate;
        c.after.enter = EnterAction::Save;
        c.capture.delay = 3;
        save_to(&c, &p).unwrap();
        assert_eq!(load_from(&p), (c, None));
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let p = tmp("partial");
        std::fs::write(&p, "[capture]\ndelay = 5\n").unwrap();
        let (c, err) = load_from(&p);
        assert!(err.is_none());
        assert_eq!(c.capture.delay, 5);
        assert_eq!(c.editor, Editor::default());
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let p = tmp("clamp");
        std::fs::write(&p, "[capture]\ndelay = 999\ndim = 100\n[editor]\ncolor = 0\nsizes = { text = 500 }\n[save]\nfilename = \"%Q\"\n").unwrap();
        let (c, err) = load_from(&p);
        assert!(err.is_none());
        assert_eq!((c.capture.delay, c.capture.dim, c.editor.color), (60, 90, 1));
        assert_eq!(c.editor.sizes.text, Sizes::MAX);
        assert_eq!(c.save.filename, DEFAULT_FILENAME);
    }

    #[test]
    fn broken_file_falls_back_with_a_message() {
        let p = tmp("broken");
        std::fs::write(&p, "[editor]\npalette = [\"#nothex\"]\n").unwrap();
        let (c, err) = load_from(&p);
        assert_eq!(c, Config::default());
        assert!(err.unwrap().contains("config.toml"));
    }

    #[test]
    fn text_looks_load_and_are_clamped() {
        let p = tmp("looks");
        std::fs::write(&p, "[editor]\ntext = { font = \"DejaVu Sans\", snap = true, soft = 9.0, noise = 40 }\nbubble = { fringe = true }\n").unwrap();
        let (c, err) = load_from(&p);
        assert!(err.is_none(), "{err:?}");
        assert_eq!(c.editor.text, TextLook { font: "DejaVu Sans".into(), snap: true, fringe: false, soft: TextLook::SOFT_MAX, noise: TextLook::NOISE_MAX });
        assert!(c.editor.bubble.fringe && c.editor.bubble.blends());
    }

    #[test]
    fn missing_file_is_silent() {
        assert_eq!(load_from(Path::new("/nonexistent/waytorch.toml")), (Config::default(), None));
    }
}
