//! `wl_keyboard` decoded in pure Rust (kbvm), so the binary needs no
//! libxkbcommon. Owns the keymap, modifier state and client-side key repeat.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};

use kbvm::lookup::LookupTable;
use kbvm::{Components, GroupIndex, Keycode, ModifierMask};
use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::protocol::wl_keyboard::{self, KeyState, KeymapFormat};
use wayland_client::{Connection, QueueHandle, WEnum};

use super::app::App;
use super::{Input, Keysym, Mods, Scene};

pub struct Keyboard {
    table: Option<LookupTable>,
    comps: Components,
    /// Keys per second and initial delay; rate 0 disables repeat.
    rate: u32,
    delay: Duration,
    held: Option<(Keycode, Instant)>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { table: None, comps: Components::default(), rate: 25, delay: Duration::from_millis(600), held: None }
    }
}

impl Keyboard {
    pub fn mods(&self) -> Mods {
        let m = self.comps.mods.0;
        let has = |mask: ModifierMask| m & mask.0 != 0;
        Mods { ctrl: has(ModifierMask::CONTROL), shift: has(ModifierMask::SHIFT), alt: has(ModifierMask::MOD1) }
    }

    /// The keysyms and text a key produces under the current modifiers.
    fn lookup(&self, key: Keycode) -> Vec<Input> {
        let Some(table) = &self.table else { return Vec::new() };
        table
            .lookup(self.comps.group, self.comps.mods, key)
            .into_iter()
            .map(|p| {
                let text = p.char().filter(|c| !c.is_control()).map(String::from);
                Input::Key { sym: Keysym::new(p.keysym().0), text }
            })
            .collect()
    }

    /// How long the event loop may sleep before the next repeat is due.
    pub fn next_repeat_in(&self) -> Option<Duration> {
        self.held.map(|(_, at)| at.saturating_duration_since(Instant::now()))
    }

    /// Key presses due for repetition now.
    pub fn due_repeats(&mut self) -> Vec<Input> {
        let Some((key, at)) = self.held else { return Vec::new() };
        let now = Instant::now();
        if now < at || self.rate == 0 {
            return Vec::new();
        }
        self.held = Some((key, now + Duration::from_secs(1) / self.rate));
        self.lookup(key)
    }

    fn load_keymap(&mut self, fd: std::os::fd::OwnedFd, size: u32) {
        let mut buf = vec![0u8; size as usize];
        if File::from(fd).read_exact_at(&mut buf, 0).is_err() {
            return;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        let ctx = kbvm::xkb::Context::default();
        match ctx.keymap_from_bytes(&mut Vec::new(), None, &buf) {
            Ok(map) => self.table = Some(map.to_builder().build_lookup_table()),
            Err(e) => eprintln!("waytorch: could not read the keymap: {e}"),
        }
    }
}

/// User data for our `wl_keyboard`.
pub struct KeyboardData;

impl<S: Scene + 'static> Dispatch2<wl_keyboard::WlKeyboard, App<S>> for KeyboardData {
    fn event(&self, app: &mut App<S>, _: &wl_keyboard::WlKeyboard, ev: wl_keyboard::Event, _: &Connection, _: &QueueHandle<App<S>>) {
        let kb = &mut app.kbd;
        match ev {
            wl_keyboard::Event::Keymap { format: WEnum::Value(KeymapFormat::XkbV1), fd, size } => kb.load_keymap(fd, size),
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                kb.comps.mods_pressed = ModifierMask(mods_depressed);
                kb.comps.mods_latched = ModifierMask(mods_latched);
                kb.comps.mods_locked = ModifierMask(mods_locked);
                kb.comps.group_locked = GroupIndex(group);
                kb.comps.update_effective();
                app.mods = kb.mods();
                app.update_cursor(); // e.g. Alt shows the pan hand
            }
            wl_keyboard::Event::Key { key, state, .. } => {
                let key = Keycode::from_evdev(key);
                if state == WEnum::Value(KeyState::Pressed) {
                    let repeats = kb.table.as_ref().is_some_and(|t| t.repeats(key));
                    kb.held = repeats.then(|| (key, Instant::now() + kb.delay));
                    for input in kb.lookup(key) {
                        app.feed(input);
                    }
                } else if kb.held.is_some_and(|(k, _)| k == key) {
                    kb.held = None;
                }
            }
            wl_keyboard::Event::Leave { .. } => kb.held = None,
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                kb.rate = rate.max(0) as u32;
                kb.delay = Duration::from_millis(delay.max(0) as u64);
            }
            _ => {}
        }
    }
}
