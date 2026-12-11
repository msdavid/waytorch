//! Pointer and keyboard: what each press, drag, release and key does.

use std::time::{Duration, Instant};

use super::doc::{self, Handle, Object, Pt, Shape};
use super::tool::{Click, Tool};
use super::toolbar::{Action, Item};
use super::{Drag, Editor};
use crate::config::EnterAction;
use crate::geom::Rect;
use crate::ui::{Button, Cursor, Flow, Keysym, Mods};

/// Below this drag distance (logical px) a press counts as a click.
const CLICK: f64 = 3.0;
/// How close (logical px) the pointer must be to grab a handle.
const HANDLE_REACH: f64 = 10.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How far (logical px) the turning handle stands above an object.
const ROTATE_GAP: f64 = 26.0;
/// Shift turns in steps of this many degrees.
const ROTATE_STEP: f64 = 15.0;
/// Esc a second time within this closes without copying.
const CONFIRM_FOR: Duration = Duration::from_secs(3);

impl Editor {
    /// The first handle in `handles` (image coordinates) within reach of the
    /// scene point (x, y).
    fn handle_near(&self, handles: Vec<(Handle, Pt)>, x: f64, y: f64) -> Option<Handle> {
        handles.into_iter().find_map(|(h, p)| {
            let s = self.to_scene(p);
            ((s.0 - x).abs() <= HANDLE_REACH && (s.1 - y).abs() <= HANDLE_REACH).then_some(h)
        })
    }

    /// Objects whose handles show and can be dragged: the selection, and
    /// with the numbered-step or bubble tool, every object it makes (their
    /// tails), topmost first.
    pub(super) fn with_handles(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.selected.into_iter().collect();
        if self.tool.shows_all_handles() {
            let objs = &self.doc.state.objects;
            v.extend((0..objs.len()).rev().filter(|&i| Some(i) != self.selected && Tool::for_shape(&objs[i].shape) == self.tool));
        }
        v
    }

    /// Object `idx`'s handles, with the turning handle if it is selected.
    pub(super) fn handles_of(&self, idx: usize) -> Vec<(Handle, Pt)> {
        let o = &self.doc.state.objects[idx];
        let mut v = o.handles();
        // A text's corners sit on the box drawn round it, clear of the letters.
        if let (Shape::Text { bubble: None, .. }, Some(r)) = (&o.shape, o.text_area()) {
            let r = r.inflate(self.img_len(super::render::TEXT_BOX_PAD));
            for (h, p) in &mut v {
                if let Handle::Box(sx, sy) = *h {
                    *p = o.world((doc::side(r.x, r.right(), sx), doc::side(r.y, r.bottom(), sy)));
                }
            }
        }
        if Some(idx) == self.selected {
            v.extend(o.rotate_handle(self.img_len(ROTATE_GAP)).map(|p| (Handle::Rotate, p)));
        }
        v
    }

    fn handle_at(&self, x: f64, y: f64) -> Option<(usize, Handle)> {
        self.with_handles().into_iter().find_map(|i| Some((i, self.handle_near(self.handles_of(i), x, y)?)))
    }

    fn crop_handle_at(&self, x: f64, y: f64) -> Option<Handle> {
        self.handle_near(doc::box_handles(self.doc.state.crop?), x, y)
    }

    fn is_text(&self, i: usize) -> bool {
        self.doc.state.objects[i].text_area().is_some()
    }

    /// What a text tool, or a click on the selection, finds on object `hit`
    /// at `p`: `Some(true)` on a text's letters (type into it), `Some(false)`
    /// on a text's border with a text tool in hand (move it).
    fn text_spot(&self, hit: Option<usize>, p: Pt) -> Option<(usize, bool)> {
        let i = hit.filter(|&i| self.tool.is_text() || self.tool == Tool::Select || Some(i) == self.selected)?;
        if self.on_letters(i, p) { Some((i, true)) } else { (self.tool.is_text() && self.is_text(i)).then_some((i, false)) }
    }

    pub(super) fn press(&mut self, x: f64, y: f64, button: Button, mods: Mods) -> Flow {
        if button == Button::Middle || (button == Button::Left && mods.alt) {
            self.drag = Drag::Pan { from: (x, y), pan0: self.pan };
            return Flow::Idle;
        }
        if self.emoji_grid.take().is_some() {
            // The chooser is modal: a click picks from it or just closes it.
            if let (Button::Left, Some(i)) = (button, self.grid().at(x, y)) {
                self.emoji = i;
            }
            return Flow::RedrawAll;
        }
        // The font list: a click on a font picks it; anywhere else closes it.
        if let Some(f) = self.fonts.take() {
            if f.contains(x, y) {
                if let (Button::Left, Some(fam), Some(super::toolbar::Options::Text { tool, mut look })) = (button, f.at(x, y), self.options()) {
                    look.font = fam.unwrap_or_default().to_string();
                    self.set_look(tool, look);
                } else {
                    self.fonts = Some(f);
                }
                return Flow::RedrawAll;
            }
            // The font button again: just close.
            if self.toolbar.item_at(x, y, Some(super::toolbar::Bar::Text)).is_some_and(|(i, _)| i == Item::Opt(super::toolbar::Opt::Font)) {
                return Flow::RedrawAll;
            }
        }
        if button == Button::Right {
            // Back to selecting, a quick escape from any tool.
            self.set_tool(Tool::Select);
            return Flow::RedrawAll;
        }
        if let Some((item, _)) = self.toolbar.item_at(x, y, self.bar()) {
            return self.click_item(item, mods);
        }
        let p = self.to_image(x, y);
        if let Some((idx, _)) = self.handle_at(x, y) {
            // Aiming the tail of the text being typed keeps typing; any other
            // handle finishes it first. Finishing can remove an empty text and
            // shift the others, so look again.
            if Some(idx) != self.editing {
                self.commit_text();
            }
        }
        if let Some((idx, handle)) = self.handle_at(x, y) {
            self.doc.checkpoint();
            if handle == Handle::Rotate {
                // A double-click on the turning handle stands the object straight.
                let double = self.last_click.is_some_and(|(j, t)| j == idx && t.elapsed() < DOUBLE_CLICK);
                self.last_click = Some((idx, Instant::now()));
                if double {
                    self.doc.state.objects[idx].angle = 0.0;
                    return Flow::RedrawAll;
                }
            }
            let start = self.doc.state.objects[idx].clone();
            let grab = start.handles().into_iter().find(|(h, _)| *h == handle).map_or((0.0, 0.0), |(_, hp)| (p.0 - hp.0, p.1 - hp.1));
            self.drag = Drag::Handle { idx, handle, start, from: p, grab };
            return Flow::RedrawAll;
        }
        if self.tool == Tool::Crop {
            self.commit_text();
            self.doc.checkpoint();
            self.drag = match (self.crop_handle_at(x, y), self.doc.state.crop) {
                (Some(handle), Some(start)) => Drag::CropHandle { handle, start },
                _ => Drag::Crop { start: p },
            };
            return Flow::RedrawAll;
        }
        let slop = self.img_len(4.0);
        let hit = self.doc.object_at(p.0, p.1, slop);
        // The text being edited: its letters keep the caret, its border moves it.
        if let Some(i) = hit.filter(|&i| Some(i) == self.editing) {
            if !self.on_letters(i, p) {
                self.start_move(i, p);
            }
            return Flow::Idle;
        }
        let was_editing = self.editing.is_some();
        self.commit_text();
        // Committing may have removed an empty text, so look again.
        let hit = self.doc.object_at(p.0, p.1, slop);
        match self.text_spot(hit, p) {
            // On a text's letters: type into it.
            Some((i, true)) => {
                self.edit_text(i);
                return Flow::RedrawAll;
            }
            // On its border: move it.
            Some((i, false)) => {
                self.selected = Some(i);
                self.start_move(i, p);
                return Flow::RedrawAll;
            }
            None if self.tool.is_text() => {
                // The first click after typing only finishes the text.
                if !was_editing {
                    self.start_text(p, self.tool);
                }
                return Flow::RedrawAll;
            }
            None => {}
        }
        // Ctrl+click reaches under: each click picks the next object down.
        let hit = if mods.ctrl { self.doc.object_below(p.0, p.1, slop, self.selected) } else { hit };
        if let Some(i) = hit.filter(|&i| self.tool == Tool::Select || mods.ctrl || Some(i) == self.selected) {
            // Double-clicking text edits it again.
            let double = self.last_click.is_some_and(|(j, t)| j == i && t.elapsed() < DOUBLE_CLICK);
            self.last_click = Some((i, Instant::now()));
            if double && self.is_text(i) {
                self.edit_text(i);
                return Flow::RedrawAll;
            }
            self.selected = Some(i);
            self.start_move(i, p);
            return Flow::RedrawAll;
        }
        self.selected = None;
        if self.tool == Tool::Clone {
            self.drag = Drag::CloneSource { start: p, r: Rect::new(p.0, p.1, 0.0, 0.0) };
        } else if let Some(shape) = self.tool.start_shape(p, self.filled, self.doc.next_counter(), self.emoji, self.arrow) {
            let mut draft = self.new_object(shape);
            if self.tool.on_click() == Click::Place {
                update_draft(&mut draft, p, p, mods); // a click alone gives the defaults
            }
            self.draft = Some(draft);
            self.drag = Drag::Draw { start: p, moved: false, hit };
        }
        Flow::RedrawAll
    }

    pub(super) fn motion(&mut self, x: f64, y: f64, mods: Mods) -> Flow {
        self.mouse = (x, y);
        let bar = self.bar();
        let hover = if matches!(self.drag, Drag::None) { self.toolbar.item_at(x, y, bar).map(|(i, _)| i) } else { None };
        let mut flow = Flow::Idle;
        if let Some(f) = &mut self.fonts {
            let hot = f.at(x, y);
            if hot != f.hot {
                f.hot = hot;
                flow = Flow::RedrawAll;
            }
        }
        if let Some(cell) = self.emoji_grid {
            let now = self.grid().at(x, y);
            if now != cell {
                self.emoji_grid = Some(now);
                flow = Flow::RedrawAll;
            }
        }
        if hover != self.hover {
            self.hover = hover;
            self.hover_since = Instant::now();
            flow = Flow::RedrawAll;
        }
        let p = self.to_image(x, y);
        let px_len = self.img_len(1.0);
        let moved_enough = |a: Pt| doc::dist(a, p) / px_len > CLICK;
        match &mut self.drag {
            Drag::None => return flow,
            Drag::Pan { from, pan0 } => {
                self.pan = (pan0.0 + x - from.0, pan0.1 + y - from.1);
                if self.zoom.is_none() {
                    self.zoom = Some(self.view_scale() * self.img_scale);
                }
            }
            Drag::Move { idx, from, moved } => {
                if !*moved && !moved_enough(*from) {
                    return flow;
                }
                *moved = true;
                self.doc.state.objects[*idx].translate(p.0 - from.0, p.1 - from.1);
                *from = p;
            }
            Drag::Handle { idx, handle: Handle::Rotate, start, from, .. } => {
                let c = start.pivot();
                let bearing = |q: Pt| (q.0 - c.0).atan2(c.1 - q.1).to_degrees();
                let mut a = start.angle + bearing(p) - bearing(*from);
                if mods.shift {
                    a = (a / ROTATE_STEP).round() * ROTATE_STEP;
                }
                self.doc.state.objects[*idx].angle = a.rem_euclid(360.0);
            }
            Drag::Handle { idx, handle, start, grab, .. } => {
                let p = (p.0 - grab.0, p.1 - grab.1);
                let q = if mods.shift { snap_angle(start, *handle, p) } else { p };
                let start = start.clone();
                self.doc.state.objects[*idx].drag_handle(&start, *handle, q.0, q.1);
            }
            Drag::Crop { start } => {
                self.doc.state.crop = self.doc.crop_limit(Rect::from_points(*start, p));
            }
            Drag::CropHandle { handle: Handle::Box(sx, sy), start } => {
                let r = doc::drag_box(*start, *sx, *sy, p.0, p.1, false);
                self.doc.state.crop = self.doc.crop_limit(r);
            }
            Drag::CropHandle { .. } => {}
            Drag::CloneSource { start, r } => *r = Rect::from_points(*start, if mods.shift { crate::geom::square_to(*start, p) } else { p }),
            Drag::Draw { start, moved, .. } => {
                *moved |= moved_enough(*start);
                if let Some(d) = &mut self.draft {
                    update_draft(d, *start, p, mods);
                }
            }
        }
        Flow::RedrawAll
    }

    pub(super) fn release(&mut self) -> Flow {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None | Drag::Pan { .. } => return Flow::Idle,
            Drag::Move { moved, .. } => {
                if !moved {
                    self.doc.discard_checkpoint();
                }
            }
            Drag::Handle { .. } => {}
            Drag::Crop { .. } | Drag::CropHandle { .. } => {
                // A click without a real rectangle clears the crop.
                if self.doc.state.crop.is_some_and(|c| c.w < 2.0 || c.h < 2.0) {
                    self.doc.state.crop = None;
                }
            }
            Drag::CloneSource { r, .. } => {
                if let Some(obj) = self.make_clone(r) {
                    self.add_object(obj);
                }
            }
            Drag::Draw { moved, hit, .. } => {
                let Some(draft) = self.draft.take() else { return Flow::RedrawAll };
                let click = self.tool.on_click();
                if !moved && click != Click::Place {
                    if let Some(i) = hit {
                        // A click on an object selects it, whatever the tool.
                        self.selected = Some(i);
                        return Flow::RedrawAll;
                    }
                    if click == Click::Nothing {
                        return Flow::RedrawAll;
                    }
                }
                self.add_object(draft);
            }
        }
        Flow::RedrawAll
    }

    /// Whether `p` is on text object `i`'s letters rather than its border:
    /// a bubble's padding is its border; plain text gets a thin band.
    fn on_letters(&self, i: usize, p: Pt) -> bool {
        let o = &self.doc.state.objects[i];
        let Shape::Text { bubble, .. } = &o.shape else { return false };
        let Some(r) = o.text_area() else { return false };
        let band = if bubble.is_some() { 0.0 } else { self.img_len(5.0) };
        let p = o.local(p);
        r.inflate(-band).contains(p.0, p.1)
    }

    /// Object `i` follows the pointer from `p` if it is dragged; a press
    /// that does not move leaves no undo step.
    fn start_move(&mut self, i: usize, p: Pt) {
        self.doc.checkpoint();
        self.drag = Drag::Move { idx: i, from: p, moved: false };
    }

    /// Commit a new object, selected: the tool in hand can reshape, move or
    /// restyle it at once, and a press elsewhere draws the next one. Freehand
    /// strokes stay unselected, as the next stroke often starts on the last.
    pub(super) fn add_object(&mut self, obj: Object) {
        let select = !matches!(obj.shape, Shape::Pencil(_) | Shape::Marker(_));
        self.doc.checkpoint();
        self.doc.state.objects.push(obj);
        if select {
            self.selected = Some(self.doc.state.objects.len() - 1);
        }
    }

    /// Copy the region `r` into a pasted object, offset so it does not hide
    /// its source. Drag it where it belongs.
    fn make_clone(&mut self, r: Rect) -> Option<Object> {
        if r.w < 1.0 || r.h < 1.0 {
            return None;
        }
        let image = self.doc.cut(r)?;
        let off = self.img_len(24.0);
        let obj = self.new_object(Shape::Image { r: r.translate(off, off), image, framed: true });
        self.show_toast("Copied the region: drag it into place".into());
        Some(obj)
    }

    fn click_item(&mut self, item: Item, mods: Mods) -> Flow {
        match item {
            Item::Tool(t) => self.choose_tool(t),
            // Options change the text being typed: no commit.
            Item::Opt(o) => self.click_opt(o, if mods.shift { -1 } else { 1 }),
            Item::Pick => self.pick_screen_color(),
            Item::Action(Action::Open) => self.open_dialog(),
            Item::Fill => self.toggle_fill(),
            Item::Color(i) => self.set_color(i),
            Item::Size => self.change_size(1.0),
            Item::Action(Action::Raise) => self.restack(true, mods.shift),
            Item::Action(Action::Lower) => self.restack(false, mods.shift),
            Item::Action(Action::Undo) => self.undo(false),
            Item::Action(Action::Redo) => self.undo(true),
            Item::Action(Action::Copy) => return self.export(false),
            Item::Action(Action::Save) => return self.export(true),
        }
        Flow::RedrawAll
    }

    /// Keys while the font list is open: Esc closes it, Backspace and
    /// typing work its filter. True if used.
    fn fonts_key(&mut self, sym: Keysym, text: Option<&str>) -> bool {
        let Some(f) = &mut self.fonts else { return false };
        match sym {
            Keysym::Escape => self.fonts = None,
            Keysym::BackSpace => f.backspace(),
            _ => match text.filter(|t| t.chars().all(|c| !c.is_control())) {
                Some(t) => f.type_text(t),
                None => return false,
            },
        }
        true
    }

    /// Typing into the text being edited. False if the key is not for it.
    fn type_key(&mut self, sym: Keysym, text: Option<String>, mods: Mods) -> bool {
        let Some(i) = self.editing else { return false };
        let Some(Shape::Text { text: s, .. }) = self.doc.state.objects.get_mut(i).map(|o| &mut o.shape) else {
            return false;
        };
        match sym {
            Keysym::Escape => self.commit_text(),
            Keysym::Return | Keysym::KP_Enter if mods.ctrl => self.commit_text(),
            Keysym::Return | Keysym::KP_Enter => s.push('\n'),
            Keysym::BackSpace if mods.ctrl => {
                let trimmed = s.trim_end_matches(|c: char| !c.is_whitespace()).len();
                let cut = s[..trimmed].trim_end().len();
                s.truncate(if trimmed == s.len() { cut } else { trimmed });
            }
            Keysym::BackSpace => {
                s.pop();
            }
            _ => match text {
                Some(t) if !mods.ctrl => s.push_str(&t),
                // Ctrl shortcuts (copy, save, undo) still work while typing.
                _ => return false,
            },
        }
        self.caret_since = Instant::now();
        true
    }

    pub(super) fn key(&mut self, sym: Keysym, text: Option<String>, mods: Mods) -> Flow {
        // The font list first: while it is open, typing filters it.
        if self.fonts_key(sym, text.as_deref()) {
            return Flow::RedrawAll;
        }
        if self.type_key(sym, text, mods) {
            return Flow::RedrawAll;
        }
        // The emoji chooser is modal: any key closes it (Esc does nothing more).
        if self.emoji_grid.take().is_some() && sym == Keysym::Escape {
            return Flow::RedrawAll;
        }
        let ctrl = mods.ctrl;
        match sym {
            Keysym::c | Keysym::C if ctrl => return self.export(false),
            Keysym::s | Keysym::S if ctrl => return self.export(true),
            // Enter while cropping applies the crop: back to the tool before.
            Keysym::Return | Keysym::KP_Enter if self.tool == Tool::Crop => self.set_tool(self.prev_tool),
            Keysym::Return | Keysym::KP_Enter => return self.export(self.after.enter == EnterAction::Save),
            Keysym::z | Keysym::Z if ctrl => self.undo(mods.shift),
            Keysym::y | Keysym::Y if ctrl => self.undo(true),
            Keysym::_0 | Keysym::KP_0 if ctrl => self.fit(),
            Keysym::o | Keysym::O if ctrl => self.open_dialog(),
            Keysym::v | Keysym::V if ctrl => self.paste_image(),
            Keysym::_1 if ctrl => {
                let c = self.canvas_area().center();
                self.zoom_at(1.0 / (self.view_scale() * self.img_scale), c);
            }
            Keysym::plus | Keysym::equal | Keysym::KP_Add if ctrl => self.zoom_at(1.25, self.canvas_area().center()),
            Keysym::minus | Keysym::KP_Subtract if ctrl => self.zoom_at(0.8, self.canvas_area().center()),
            Keysym::Escape => {
                if self.selected.is_some() {
                    self.selected = None;
                } else if self.doc.state.crop.is_some() && self.tool == Tool::Crop {
                    self.doc.checkpoint();
                    self.doc.state.crop = None;
                } else if !self.has_unexported() || self.confirm_discard.is_some_and(|t| t.elapsed() < CONFIRM_FOR) {
                    return Flow::Quit;
                } else {
                    self.confirm_discard = Some(Instant::now());
                    self.show_toast("Press Esc again to close without copying".into());
                }
            }
            Keysym::Delete | Keysym::BackSpace => {
                self.delete_selected();
            }
            Keysym::Page_Up | Keysym::KP_Page_Up => self.restack(true, false),
            Keysym::Page_Down | Keysym::KP_Page_Down => self.restack(false, false),
            Keysym::Home | Keysym::KP_Home => self.restack(true, true),
            Keysym::End | Keysym::KP_End => self.restack(false, true),
            Keysym::F1 | Keysym::question => self.show_hint(),
            Keysym::bracketleft => self.change_size(-1.0),
            Keysym::bracketright => self.change_size(1.0),
            Keysym::Left | Keysym::Right | Keysym::Up | Keysym::Down => {
                if let Some(i) = self.selected {
                    let step = self.img_len(if mods.shift { 10.0 } else { 1.0 });
                    let (dx, dy) = match sym {
                        Keysym::Left => (-step, 0.0),
                        Keysym::Right => (step, 0.0),
                        Keysym::Up => (0.0, -step),
                        _ => (0.0, step),
                    };
                    self.doc.checkpoint();
                    self.doc.state.objects[i].translate(dx, dy);
                }
            }
            _ if ctrl || mods.alt => return Flow::Idle,
            _ => {
                if let Some(d) = sym.key_char().and_then(|c| c.to_digit(10)) {
                    if (1..=self.palette.len() as u32).contains(&d) {
                        self.set_color(d as usize - 1);
                    }
                } else if sym == Keysym::f || sym == Keysym::F {
                    self.toggle_fill();
                } else if sym == Keysym::i || sym == Keysym::I {
                    self.pick_screen_color();
                } else if let Some(t) = Tool::from_key(sym) {
                    self.choose_tool(t);
                } else {
                    return Flow::Idle;
                }
            }
        }
        Flow::RedrawAll
    }

    pub(super) fn pointer_cursor(&self, mods: Mods) -> Cursor {
        let (x, y) = self.mouse;
        match &self.drag {
            Drag::Pan { .. } => return Cursor::Grabbing,
            Drag::Move { .. } => return Cursor::Move,
            Drag::Handle { handle, .. } | Drag::CropHandle { handle, .. } => return handle_cursor(*handle),
            Drag::None => {}
            _ => return Cursor::Crosshair,
        }
        // The emoji chooser is modal: a cell picks, anywhere else closes.
        if let Some(cell) = self.emoji_grid {
            return if cell.is_some() { Cursor::Pointer } else { Cursor::Default };
        }
        if let Some(f) = self.fonts.as_ref().filter(|f| f.contains(x, y)) {
            return if f.at(x, y).is_some() { Cursor::Pointer } else { Cursor::Default };
        }
        if self.toolbar.item_at(x, y, self.bar()).is_some() {
            return Cursor::Pointer;
        }
        if mods.alt {
            return Cursor::Grab; // Alt+drag pans
        }
        let handle = self.handle_at(x, y).map(|(_, h)| h);
        let handle = handle.or_else(|| if self.tool == Tool::Crop { self.crop_handle_at(x, y) } else { None });
        if let Some(h) = handle {
            return handle_cursor(h);
        }
        let p = self.to_image(x, y);
        let hit = self.doc.object_at(p.0, p.1, self.img_len(4.0));
        match (self.text_spot(hit, p), self.tool) {
            (Some((_, true)), _) => Cursor::Text,
            (Some((_, false)), _) => Cursor::Move,
            (None, Tool::Select) if hit.is_some() => Cursor::Move,
            (None, Tool::Select) => Cursor::Default,
            _ if hit.is_some() && hit == self.selected => Cursor::Move,
            (None, t) if t.is_text() => Cursor::Text,
            _ => Cursor::Crosshair,
        }
    }
}

/// Box handles show which way they stretch; point handles just move.
fn handle_cursor(h: Handle) -> Cursor {
    match h {
        Handle::Box(0, _) => Cursor::NsResize,
        Handle::Box(_, 0) => Cursor::EwResize,
        Handle::Box(sx, sy) if sx == sy => Cursor::NwseResize,
        Handle::Box(..) => Cursor::NeswResize,
        Handle::End(_) | Handle::Tip | Handle::Bend | Handle::Rotate => Cursor::Move,
    }
}

fn update_draft(d: &mut Object, start: Pt, p: Pt, mods: Mods) {
    let size = d.size;
    match &mut d.shape {
        Shape::Pencil(pts) | Shape::Marker(pts) => {
            if mods.shift {
                // Shift: a straight stroke.
                pts.truncate(1);
                pts.push(p);
            } else if pts.last().is_none_or(|l| doc::dist(*l, p) >= 0.75) {
                pts.push(p);
            }
        }
        Shape::Line(_, b) | Shape::Arrow { b, .. } => *b = if mods.shift { snap45(start, p) } else { p },
        Shape::Rect { r, .. } | Shape::Ellipse { r, .. } | Shape::Pixelate(r) => {
            *r = Rect::from_points(start, if mods.shift { crate::geom::square_to(start, p) } else { p });
        }
        // Stays where pressed; dragging aims and stretches the tail, a click
        // gives the default one.
        Shape::Counter { c, tail, .. } => *tail = doc::Tail::to(*c, size, p).or(Some(doc::Tail::DEFAULT)),
        // Grows from where it was pressed; a click gives the default size.
        Shape::Emoji { r, .. } => {
            let half = (p.0 - start.0).abs().max((p.1 - start.1).abs()).max(size / 2.0);
            *r = Rect::new(start.0 - half, start.1 - half, half * 2.0, half * 2.0);
        }
        Shape::Text { .. } | Shape::Image { .. } => {}
    }
}

/// Snap `p` so the segment from `a` is a multiple of 45°.
fn snap45(a: Pt, p: Pt) -> Pt {
    use std::f64::consts::FRAC_PI_4;
    let ang = ((p.1 - a.1).atan2(p.0 - a.0) / FRAC_PI_4).round() * FRAC_PI_4;
    doc::polar(a, doc::dist(a, p), ang)
}

fn snap_angle(start: &Object, h: Handle, p: Pt) -> Pt {
    match (&start.shape, h) {
        (Shape::Line(a, b) | Shape::Arrow { a, b, .. }, Handle::End(i)) => snap45(if i == 0 { *b } else { *a }, p),
        _ => p,
    }
}
