//! The editor window: the capture with annotation tools. Every drawing is an
//! object you can select, move, resize, restyle or delete; export flattens.
//!
//! Painless defaults: a new mark is left unselected so it looks finished
//! (only a pasted clone is selected, ready to drag); clicking an object with
//! any drawing tool selects it; Ctrl+C copies, Ctrl+S saves (and copies),
//! Enter does whichever the settings pick, and both close unless told not to.
//!
//! Layout: state and actions here, pointer and keys in `input`, painting in
//! `render`, the image↔window mapping in `view`, per-tool rules in `tool`.

mod blend;
mod canvas;
mod doc;
mod emoji;
mod fonts;
mod input;
mod render;
mod tool;
mod toolbar;
mod view;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::config::{After, ArrowKind, Config, Expand, Rgb, Save, TextLook};
use crate::geom::Rect;
use crate::ui::{Cursor, Flow, Input, Mods, Scene, View};
use doc::{Document, Handle, Object, Pt, Shape};
pub use tool::Tool;
use toolbar::{CUSTOM, Item, Toolbar};

/// Margin around the fitted image, logical px.
const MARGIN: f64 = 24.0;
/// Hover this long over a toolbar button to see its name and key.
const TOOLTIP_DELAY: Duration = Duration::from_millis(350);
const TOAST_FOR: Duration = Duration::from_millis(1800);
const CARET_BLINK: Duration = Duration::from_millis(530);
/// A hint stays this long, then fades out over the last second.
const HINT_FOR: Duration = Duration::from_secs(6);
const HINT_FADE: Duration = Duration::from_secs(1);

enum Drag {
    None,
    /// Drawing `Editor::draft` with a tool.
    Draw {
        start: Pt,
        moved: bool,
        hit: Option<usize>,
    },
    /// Picking the region the clone tool copies.
    CloneSource {
        start: Pt,
        r: Rect,
    },
    Move {
        idx: usize,
        from: Pt,
        moved: bool,
    },
    Handle {
        idx: usize,
        handle: Handle,
        start: Object,
        /// Where the press was, image px: turning follows the pointer from there.
        from: Pt,
        /// The press point less the handle's own point, so a press off the
        /// handle's centre (or on a text's box) does not jump.
        grab: Pt,
    },
    Crop {
        start: Pt,
    },
    CropHandle {
        handle: Handle,
        start: Rect,
    },
    Pan {
        from: (f64, f64),
        pan0: (f64, f64),
    },
}

pub struct Editor {
    doc: Document,
    /// Image pixels per logical pixel at 100 % zoom.
    img_scale: f64,
    save_target: Option<PathBuf>,
    save: Save,
    after: After,
    palette: [Rgb; 8],
    /// A colour picked from the screen; `color == CUSTOM` draws with it.
    custom: Option<Rgb>,
    /// Which emoji the emoji tool places.
    emoji: usize,
    /// The emoji chooser is open, with this cell under the pointer.
    emoji_grid: Option<Option<usize>>,
    win: (f64, f64),
    /// None = fit to window.
    zoom: Option<f64>,
    pan: (f64, f64),
    toolbar: Toolbar,
    tool: Tool,
    color: usize,
    /// Per-tool size, logical px, indexed by [`Tool::index`].
    sizes: [f64; Tool::ALL.len()],
    filled: bool,
    /// How new texts and bubbles look.
    looks: (TextLook, TextLook),
    /// The kind of arrow the arrow tool draws.
    arrow: ArrowKind,
    /// The font list, opened from the options bar.
    fonts: Option<fonts::FontList>,
    selected: Option<usize>,
    editing: Option<usize>,
    /// Object and time of the last select click, to spot double-clicks.
    last_click: Option<(usize, Instant)>,
    draft: Option<Object>,
    drag: Drag,
    mouse: (f64, f64),
    hover: Option<Item>,
    hover_since: Instant,
    toast: Option<(String, Instant)>,
    confirm_discard: Option<Instant>,
    /// Restarted on every keystroke so the caret shows while typing.
    caret_since: Instant,
    cache: render::Cache,
    /// Files written, in order, for the caller to report.
    saved: Vec<PathBuf>,
    /// Fingerprint of the document as last exported, so Esc then closes
    /// without nagging about unsaved marks.
    exported: Option<u64>,
    /// The file dialog, clipboard or screen picker, running off the event loop.
    fetching: Option<mpsc::Receiver<Fetched>>,
    /// The tool to go back to when a crop is applied.
    prev_tool: Tool,
    /// What the view frames while cropping; see `framed`.
    crop_frame: Rect,
    /// Whether hints show by themselves when the situation changes.
    hints: bool,
    /// The hint showing and since when; None once it has faded or is off.
    hint: Option<(String, Instant)>,
}

/// `waytorch` itself in its quiet pick mode. A separate process because
/// `ui::app::run` owns its thread's event loop: the picker needs its own
/// capture and overlay while this window's loop keeps running.
fn run_picker() -> anyhow::Result<Option<Rgb>> {
    let exe = std::env::current_exe()?;
    let out = std::process::Command::new(exe).arg(crate::PICK_QUIET_ARG).stderr(std::process::Stdio::inherit()).output()?;
    anyhow::ensure!(out.status.success(), "the colour picker failed");
    Ok(Rgb::try_from(String::from_utf8_lossy(&out.stdout).trim().to_string()).ok())
}

/// What a background fetch brings back; `None` means the user cancelled.
enum Fetched {
    Image(anyhow::Result<Option<tiny_skia::Pixmap>>),
    Color(anyhow::Result<Option<Rgb>>),
}

impl Editor {
    pub fn new(image: tiny_skia::Pixmap, img_scale: f64, save_target: Option<PathBuf>, cfg: &Config) -> Self {
        // Scan the installed fonts off the UI thread, before the font list
        // or a saved font needs them.
        std::thread::spawn(crate::ui::text::families);
        let e = &cfg.editor;
        let (image_w, image_h) = (image.width() as f64, image.height() as f64);
        Editor {
            doc: Document::new(image, cfg.editor.expand),
            img_scale,
            save_target,
            save: cfg.save.clone(),
            after: cfg.after.clone(),
            palette: e.palette,
            win: (960.0, 640.0),
            zoom: None,
            pan: (0.0, 0.0),
            toolbar: Toolbar::new(),
            tool: e.tool,
            color: e.color - 1,
            sizes: Tool::ALL.map(|t| e.sizes.get(t)),
            filled: e.filled,
            selected: None,
            editing: None,
            last_click: None,
            draft: None,
            drag: Drag::None,
            mouse: (0.0, 0.0),
            hover: None,
            hover_since: Instant::now(),
            toast: None,
            confirm_discard: None,
            caret_since: Instant::now(),
            cache: render::Cache::default(),
            saved: Vec::new(),
            exported: None,
            custom: None,
            emoji: 0,
            emoji_grid: None,
            fonts: None,
            looks: (cfg.editor.text.clone(), cfg.editor.bubble.clone()),
            arrow: cfg.editor.arrow,
            fetching: None,
            prev_tool: if e.tool == Tool::Crop { Tool::Select } else { e.tool },
            crop_frame: Rect::new(0.0, 0.0, image_w, image_h),
            hints: e.hints,
            hint: None,
        }
    }

    /// Files the user saved, in order.
    pub fn saved(self) -> Vec<PathBuf> {
        self.saved
    }

    /// Logical window size that shows the image at 100 % (or as much of the
    /// screen as allowed).
    pub fn preferred_size(&self, max_w: f64, max_h: f64) -> (u32, u32) {
        let (w, h) = (self.doc.base().width() as f64 / self.img_scale, self.doc.base().height() as f64 / self.img_scale);
        let w = (w + MARGIN * 2.0).max(820.0).min(max_w);
        let h = (h + MARGIN * 2.0 + toolbar::HEIGHT + toolbar::MARGIN * 2.0).max(420.0).min(max_h);
        (w as u32, h as u32)
    }

    // ---- tool state -------------------------------------------------------

    fn selected_obj(&self) -> Option<&Object> {
        self.selected.and_then(|i| self.doc.state.objects.get(i))
    }

    /// The object in hand: the text being typed, else the selection.
    fn focus(&self) -> Option<&Object> {
        self.editing.or(self.selected).and_then(|i| self.doc.state.objects.get(i))
    }

    /// The tool whose size the size control shows: the selected object's
    /// kind, else the current tool.
    fn size_tool(&self) -> Tool {
        match self.selected_obj() {
            Some(o) => Tool::for_shape(&o.shape),
            None => self.tool,
        }
    }

    /// The selected object's size, else the size the current tool draws
    /// with; logical px.
    fn size(&self) -> f64 {
        match self.selected_obj() {
            Some(o) => o.size / self.img_scale,
            None => self.sizes[self.tool.index()],
        }
    }

    /// Pick tool `t`. Picking the crop tool shows the whole screenshot to
    /// crop; leaving it applies the crop: the view shows just the canvas.
    fn set_tool(&mut self, t: Tool) {
        self.commit_text();
        if t == Tool::Crop && self.tool != Tool::Crop {
            self.prev_tool = self.tool;
            self.crop_frame = self.doc.image_rect().union(&self.doc.canvas());
            self.fit();
        } else if self.tool == Tool::Crop && t != Tool::Crop {
            self.fit();
        }
        self.tool = t;
        if t != Tool::Select {
            self.selected = None;
        }
    }

    fn new_object(&self, shape: Shape) -> Object {
        let size = self.sizes[Tool::for_shape(&shape).index()] * self.img_scale;
        Object { shape, color: self.current_color().color(), size, angle: 0.0 }
    }

    fn change_size(&mut self, delta: f64) {
        let tool = self.size_tool();
        if !tool.has_size() {
            return;
        }
        // Step from what is shown, so a selected object grows from its own size.
        let now = self.size().round();
        let step = if now >= 20.0 { 2.0 } else { 1.0 };
        let logical = (now + delta * step).clamp(tool.min_size(), 120.0_f64.max(now)); // a text scaled past 120 by its handles steps down from there
        self.sizes[tool.index()] = logical;
        let size = logical * self.img_scale;
        if let Some(idx) = self.selected {
            self.doc.checkpoint();
            self.doc.state.objects[idx].size = size;
        }
        self.show_toast(format!("Size {logical}"));
    }

    fn current_color(&self) -> Rgb {
        toolbar::color_of(&self.palette, self.color, self.custom)
    }

    /// Draw with palette colour `i` (or [`CUSTOM`]); a selected object takes it too.
    fn set_color(&mut self, i: usize) {
        self.color = i;
        if let Some(idx) = self.selected {
            self.doc.checkpoint();
            self.doc.state.objects[idx].color = self.current_color().color();
        }
    }

    /// Run `job` on a thread; [`Scene::tick`] picks up its result. One at a
    /// time: a second request while the first is out is ignored.
    fn fetch(&mut self, job: impl FnOnce() -> Fetched + Send + 'static) {
        if self.fetching.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(job()).ok());
        self.fetching = Some(rx);
    }

    fn fetch_image(&mut self, job: impl FnOnce() -> anyhow::Result<Option<tiny_skia::Pixmap>> + Send + 'static) {
        self.fetch(|| Fetched::Image(job()));
    }

    /// The desktop's file dialog, then the file it names.
    fn open_dialog(&mut self) {
        self.fetch_image(|| crate::import::pick_file()?.map(|p| crate::import::load_file(&p)).transpose());
    }

    fn paste_image(&mut self) {
        self.fetch_image(|| crate::import::paste().map(Some));
    }

    /// Files dropped on the window: the first one that opens.
    fn open_dropped(&mut self, paths: Vec<PathBuf>) {
        self.fetch_image(move || {
            let mut err = None;
            for p in &paths {
                match crate::import::load_file(p) {
                    Ok(img) => return Ok(Some(img)),
                    Err(e) => err = err.or(Some(e)),
                }
            }
            Err(err.unwrap_or_else(|| anyhow::anyhow!("nothing to open")))
        });
    }

    /// Freeze the screen (this window included) and pick a colour off it.
    fn pick_screen_color(&mut self) {
        self.fetch(|| Fetched::Color(run_picker()));
    }

    fn fetched(&mut self, f: Fetched) {
        match f {
            Fetched::Image(Ok(Some(img))) => self.add_picture(img),
            Fetched::Color(Ok(Some(c))) => {
                self.custom = Some(c);
                self.set_color(CUSTOM);
                self.show_toast(format!("Drawing in {}", c.name()));
            }
            Fetched::Image(Ok(None)) | Fetched::Color(Ok(None)) => {}
            Fetched::Image(Err(e)) | Fetched::Color(Err(e)) => self.show_toast(format!("{e:#}")),
        }
    }

    /// How new objects of text tool `tool` look.
    fn look(&self, tool: Tool) -> &TextLook {
        if tool == Tool::Bubble { &self.looks.1 } else { &self.looks.0 }
    }

    fn look_mut(&mut self, tool: Tool) -> &mut TextLook {
        if tool == Tool::Bubble { &mut self.looks.1 } else { &mut self.looks.0 }
    }

    /// The tool whose options bar shows: the kind of the object in hand if
    /// it has options, else the current tool if it has them.
    fn options_tool(&self) -> Option<Tool> {
        match self.focus().map(|o| Tool::for_shape(&o.shape)) {
            Some(t) if toolbar::Bar::of(t).is_some() => Some(t),
            _ => toolbar::Bar::of(self.tool).map(|_| self.tool),
        }
    }

    /// The options bar showing, if any.
    pub(super) fn bar(&self) -> Option<toolbar::Bar> {
        self.options_tool().and_then(toolbar::Bar::of)
    }

    /// What the options bar shows: the object in hand's look or kind, else
    /// what the current tool makes next.
    pub(super) fn options(&self) -> Option<toolbar::Options> {
        let tool = self.options_tool()?;
        let focus = self.focus().map(|o| &o.shape);
        Some(match toolbar::Bar::of(tool)? {
            toolbar::Bar::Text => {
                let look = match focus {
                    Some(Shape::Text { look, .. }) => look.clone(),
                    _ => self.look(tool).clone(),
                };
                toolbar::Options::Text { tool, look }
            }
            toolbar::Bar::Arrow => toolbar::Options::Arrow(match focus {
                Some(Shape::Arrow { kind, .. }) => *kind,
                _ => self.arrow,
            }),
            toolbar::Bar::Crop => toolbar::Options::Crop(self.doc.state.expand),
        })
    }

    /// A click (or, with `dir` -1, Shift+click or scroll down) on an options
    /// bar button. Stepped values wrap round past either end.
    pub(super) fn click_opt(&mut self, o: toolbar::Opt, dir: i8) {
        use toolbar::Opt;
        let Some(toolbar::Options::Text { tool, mut look }) = self.options() else {
            match o {
                Opt::Arrow(k) => self.set_arrow(k),
                Opt::Expand(e) => self.set_expand(e),
                _ => {}
            }
            return;
        };
        match o {
            Opt::Arrow(_) | Opt::Expand(_) => return,
            Opt::Font => {
                self.fonts = match self.fonts {
                    Some(_) => None,
                    None => self.toolbar.item_rect(Item::Opt(Opt::Font)).map(|r| fonts::FontList::new(r, self.win)),
                };
                return;
            }
            Opt::Snap => look.snap = !look.snap,
            Opt::Fringe => look.fringe = !look.fringe,
            Opt::Soft => {
                let steps = (TextLook::SOFT_MAX * 10.0).round() as i32 + 1; // 0, 0.1 … max
                look.soft = ((look.soft * 10.0).round() as i32 + dir as i32).rem_euclid(steps) as f64 / 10.0;
            }
            Opt::Noise => look.noise = (look.noise as i32 + dir as i32).rem_euclid(TextLook::NOISE_MAX as i32 + 1) as u8,
        }
        self.set_look(tool, look);
    }

    /// The arrow tool draws `kind` from now on; a selected arrow becomes one.
    fn set_arrow(&mut self, kind: ArrowKind) {
        self.arrow = kind;
        if let Some(i) = self.selected.filter(|&i| matches!(self.doc.state.objects[i].shape, Shape::Arrow { .. })) {
            self.doc.checkpoint();
            if let Shape::Arrow { kind: k, .. } = &mut self.doc.state.objects[i].shape {
                *k = kind;
            }
        }
        self.save_prefs();
    }

    /// The canvas past the screenshot fills like `e`, now and next time.
    fn set_expand(&mut self, e: Expand) {
        if self.doc.state.expand != e {
            self.doc.checkpoint();
            self.doc.state.expand = e;
        }
        self.save_prefs();
    }

    /// Text tool `tool` draws with `look` from now on; the text being typed
    /// or selected takes it too.
    pub(super) fn set_look(&mut self, tool: Tool, look: TextLook) {
        if let Some(i) = self.editing.or(self.selected).filter(|&i| Tool::for_shape(&self.doc.state.objects[i].shape) == tool) {
            self.doc.checkpoint();
            if let Shape::Text { look: l, .. } = &mut self.doc.state.objects[i].shape {
                *l = look.clone();
            }
        }
        *self.look_mut(tool) = look;
        self.save_prefs();
    }

    /// Remember text looks, the arrow kind and the expand fill across runs,
    /// in the settings file.
    fn save_prefs(&self) {
        let (mut cfg, problem) = crate::config::load();
        if problem.is_some() {
            return; // never replace a file we could not read with defaults
        }
        cfg.editor.text = self.look(Tool::Text).clone();
        cfg.editor.bubble = self.look(Tool::Bubble).clone();
        cfg.editor.arrow = self.arrow;
        cfg.editor.expand = self.doc.state.expand;
        if let Err(e) = crate::config::save(&cfg) {
            eprintln!("waytorch: {e:#}");
        }
    }

    fn toggle_fill(&mut self) {
        self.filled = !self.filled;
        let Some(idx) = self.selected else { return };
        if matches!(self.doc.state.objects[idx].shape, Shape::Rect { .. } | Shape::Ellipse { .. }) {
            self.doc.checkpoint();
            if let Shape::Rect { filled, .. } | Shape::Ellipse { filled, .. } = &mut self.doc.state.objects[idx].shape {
                *filled = !*filled;
            }
        }
    }

    /// What the tool in hand can do now: while typing, with a mark selected,
    /// or about to draw.
    fn hint_text(&self) -> String {
        if let Some(o) = self.editing.and_then(|i| self.doc.state.objects.get(i)) {
            return match o.shape {
                Shape::Text { bubble: Some(_), .. } => "Enter: new line  ·  Ctrl+Enter or Esc: finish  ·  Drag the tail's dot to point it  ·  Scroll: size",
                _ => "Enter: new line  ·  Ctrl+Enter or Esc: finish  ·  Ctrl+Backspace: delete a word  ·  Drag a corner or scroll: size",
            }
            .into();
        }
        if let Some(o) = self.selected_obj() {
            let mut parts = vec!["Drag to move", "Drag the handles to reshape"];
            if o.shape.rotates() {
                parts.push("Round handle: turn (Shift: 15° steps)");
            }
            parts.extend(["Arrow keys: nudge", "Del: delete", "Esc: let go"]);
            return parts.join("  ·  ");
        }
        self.tool.hint().into()
    }

    /// The hint to draw and how opaque, 0–1. A changed situation brings a
    /// fresh hint, if hints are on. A drag hides it, so it does not cover
    /// the work.
    fn hint_now(&mut self) -> Option<(String, f32)> {
        if !matches!(self.drag, Drag::None) {
            return None;
        }
        let text = self.hint_text();
        if self.hint.as_ref().is_none_or(|(t, _)| *t != text) {
            self.hint = self.hints.then(|| (text, Instant::now()));
        }
        let (text, at) = self.hint.as_ref()?;
        let left = HINT_FOR.saturating_sub(at.elapsed());
        let alpha = (left.as_secs_f32() / HINT_FADE.as_secs_f32()).min(1.0);
        (alpha > 0.0).then(|| (text.clone(), alpha))
    }

    /// After each click, drag or scroll: show the hint again for its full
    /// time, so a hint missed once comes back.
    fn wake_hint(&mut self) {
        if self.hints {
            self.show_hint();
        }
    }

    /// `?` or F1: show the hint again, even with hints off.
    fn show_hint(&mut self) {
        self.hint = Some((self.hint_text(), Instant::now()));
    }

    fn show_toast(&mut self, s: String) {
        self.toast = Some((s, Instant::now()));
    }

    // ---- text -------------------------------------------------------------

    fn commit_text(&mut self) {
        let Some(i) = self.editing.take() else { return };
        if let Some(Shape::Text { text, .. }) = self.doc.state.objects.get(i).map(|o| &o.shape)
            && text.trim().is_empty()
        {
            self.doc.state.objects.remove(i);
            self.objects_changed();
        }
    }

    /// Objects went or came back (removed, undone): drop everything that
    /// held one by index — the selection and any drag (say, Delete mid-drag).
    fn objects_changed(&mut self) {
        self.selected = None;
        self.editing = None;
        self.drag = Drag::None;
        self.draft = None;
    }

    /// Start typing at `p`: plain text, or a speech bubble for `Tool::Bubble`.
    fn start_text(&mut self, p: Pt, tool: Tool) {
        let size = self.sizes[tool.index()] * self.img_scale;
        let bubble = (tool == Tool::Bubble).then(|| doc::Bubble::new(size));
        let look = self.look(tool).clone();
        // Click lands mid-line rather than on the top edge.
        let obj = self.new_object(Shape::Text { pos: (p.0, p.1 - size * 0.6), text: String::new(), bubble, look });
        self.doc.checkpoint();
        self.doc.state.objects.push(obj);
        self.editing = Some(self.doc.state.objects.len() - 1);
        self.selected = self.editing;
        self.caret_since = Instant::now();
    }

    fn edit_text(&mut self, i: usize) {
        self.doc.checkpoint();
        self.editing = Some(i);
        self.selected = Some(i);
        self.caret_since = Instant::now();
    }

    /// The caret blinks while editing and is always on right after a key.
    fn caret_on(&self) -> bool {
        self.editing.is_some() && (self.caret_since.elapsed().as_millis() / CARET_BLINK.as_millis()).is_multiple_of(2)
    }

    fn tooltip_on(&self) -> bool {
        self.hover.is_some() && self.hover_since.elapsed() >= TOOLTIP_DELAY
    }

    // ---- actions ----------------------------------------------------------

    fn export(&mut self, save: bool) -> Flow {
        self.commit_text();
        match self.try_export(save) {
            Ok(path) => {
                self.saved.extend(path.clone());
                if self.after.close {
                    return Flow::Quit;
                }
                self.exported = Some(self.fingerprint());
                self.show_toast(match path {
                    Some(p) => format!("Saved {}", p.display()),
                    None => "Copied".into(),
                });
                Flow::RedrawAll
            }
            Err(e) => {
                self.show_toast(format!("Failed: {e:#}"));
                Flow::RedrawAll
            }
        }
    }

    fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for o in &self.doc.state.objects {
            o.fingerprint(&mut h);
        }
        self.doc.state.crop.map(|r| [r.x, r.y, r.w, r.h].map(f64::to_bits)).hash(&mut h);
        self.doc.state.expand.hash(&mut h);
        h.finish()
    }

    /// Whether closing now would lose marks the user has not exported.
    fn has_unexported(&self) -> bool {
        self.doc.is_modified() && self.exported != Some(self.fingerprint())
    }

    /// Copy, and save if asked; returns the saved file.
    fn try_export(&self, save: bool) -> anyhow::Result<Option<PathBuf>> {
        use anyhow::Context;
        let img = self.doc.flatten().context("empty image")?;
        let png = crate::export::encode_png(&img)?;
        // Saving copies as well: the next step is nearly always a paste.
        crate::export::copy_to_clipboard(&png, crate::export::Clip::Png)?;
        Ok(if save { Some(crate::export::save(&png, self.save_target.as_deref(), &self.save)?) } else { None })
    }

    fn undo(&mut self, redo: bool) {
        self.commit_text();
        if if redo { self.doc.redo() } else { self.doc.undo() } {
            self.objects_changed();
        }
    }

    /// Put a picture on the canvas as an object, centred in view and at
    /// most half the visible area, selected so it can be dragged into place.
    fn add_picture(&mut self, image: tiny_skia::Pixmap) {
        self.commit_text();
        let area = self.canvas_area();
        let (a, b) = (self.to_image(area.x, area.y), self.to_image(area.right(), area.bottom()));
        let seen = Rect::from_points(a, b).intersect(&self.doc.image_rect()).unwrap_or(self.doc.image_rect());
        let (w, h) = (image.width() as f64, image.height() as f64);
        let k = (seen.w / 2.0 / w).min(seen.h / 2.0 / h).min(1.0);
        let (cx, cy) = seen.center();
        let r = Rect::new(cx - w * k / 2.0, cy - h * k / 2.0, w * k, h * k);
        let mut obj = self.new_object(Shape::Image { r, image: std::sync::Arc::new(image), framed: false });
        obj.size = 0.0;
        self.set_tool(Tool::Select);
        self.add_object(obj);
        self.show_toast("Added the picture: drag it into place".into());
    }

    /// The emoji chooser, above the emoji tool's button.
    fn grid(&self) -> emoji::Grid {
        let anchor = self.toolbar.item_rect(Item::Tool(Tool::Emoji)).unwrap_or(self.toolbar.bounds());
        emoji::Grid::above(anchor, self.win.0)
    }

    /// Switch tools; the emoji tool opens its chooser too.
    fn choose_tool(&mut self, t: Tool) {
        self.set_tool(t);
        if t == Tool::Emoji {
            self.emoji_grid = Some(None);
        }
    }

    /// Show the whole picture again.
    fn fit(&mut self) {
        self.zoom = None;
        self.pan = (0.0, 0.0);
    }

    fn delete_selected(&mut self) -> bool {
        let Some(i) = self.selected else { return false };
        self.doc.checkpoint();
        self.doc.state.objects.remove(i);
        self.objects_changed();
        true
    }

    /// Raise (`up`) or lower the selected object one step, or (`all`) to
    /// the front or back. The selection follows it.
    fn restack(&mut self, up: bool, all: bool) {
        let Some(i) = self.selected else { return };
        let Some(to) = self.doc.restack_target(i, up, all) else {
            self.show_toast(if up { "Already at the front" } else { "Already at the back" }.into());
            return;
        };
        self.doc.checkpoint();
        self.doc.restack(i, to);
        self.selected = Some(to);
        // Editing text is always the selected object.
        self.editing = self.editing.map(|_| to);
        self.last_click = None;
    }
}

impl Scene for Editor {
    fn draw(&mut self, px: &mut tiny_skia::PixmapMut, view: &View) {
        self.paint(px, view);
    }

    fn input(&mut self, ev: Input, mods: Mods) -> Flow {
        match ev {
            Input::Move { x, y } => self.motion(x, y, mods),
            Input::Press { x, y, button } => {
                self.mouse = (x, y);
                self.press(x, y, button, mods)
            }
            Input::Release { .. } => {
                let flow = self.release();
                self.wake_hint();
                flow
            }
            Input::Scroll { x, y, steps } => {
                self.wake_hint();
                if let Some(f) = self.fonts.as_mut().filter(|f| f.contains(x, y)) {
                    f.scroll(steps);
                } else if let Some((Item::Opt(o @ (toolbar::Opt::Soft | toolbar::Opt::Noise)), _)) = self.toolbar.item_at(x, y, self.bar()) {
                    self.click_opt(o, if steps < 0.0 { 1 } else { -1 });
                } else if mods.ctrl {
                    self.zoom_at(if steps < 0.0 { 1.15 } else { 1.0 / 1.15 }, (x, y));
                } else {
                    self.change_size(-steps.signum());
                }
                Flow::RedrawAll
            }
            Input::Leave => {
                self.hover = None;
                Flow::RedrawAll
            }
            Input::Key { sym, text } => self.key(sym, text, mods),
            Input::Files(paths) => {
                self.open_dropped(paths);
                Flow::Idle
            }
        }
    }

    fn cursor(&self, mods: Mods) -> Cursor {
        self.pointer_cursor(mods)
    }

    fn resized(&mut self, w: f64, h: f64) {
        self.win = (w, h);
        self.toolbar.layout(w, h);
    }

    /// Redraw when something time-based should look different from what is
    /// on screen: the caret blinked, a tooltip is due, a toast expired, the
    /// hint faded a step.
    fn tick(&mut self) -> Flow {
        if let Some(rx) = &self.fetching {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                done => {
                    self.fetching = None;
                    if let Ok(f) = done {
                        self.fetched(f);
                        return Flow::RedrawAll;
                    }
                }
            }
        }
        if self.toast.as_ref().is_some_and(|(_, at)| at.elapsed() > TOAST_FOR) {
            self.toast = None;
        }
        let hint = render::hint_level(self.hint_now().map(|(_, a)| a));
        let want = render::Shown { caret: self.caret_on(), tooltip: self.tooltip_on(), toast: self.toast.is_some(), hint };
        if want != self.cache.shown { Flow::RedrawAll } else { Flow::Idle }
    }
}

#[cfg(test)]
mod tests;
