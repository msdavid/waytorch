//! The compositor's own IPC, for what Wayland will not tell a client: which
//! monitor has focus, where the windows are (to snap a selection to one), and
//! floating the editor on tiling compositors. All best effort: with no known
//! IPC (labwc, Wayfire, COSMIC, ...) waytorch works, minus these touches.

mod hyprland;
mod niri;
mod sway;

use crate::geom::Rect;

/// The Wayland app id ("class" on Hyprland) of the editor window.
pub const APP_ID: &str = "waytorch";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Wm {
    Hyprland,
    Sway,
    Niri,
    Other,
}

/// Each compositor exports its IPC socket in an environment variable. When a
/// session inherits more than one (one compositor nested in another),
/// `XDG_CURRENT_DESKTOP` says which is ours.
fn detect() -> Wm {
    let known = [(Wm::Hyprland, hyprland::ENV, "hyprland"), (Wm::Sway, sway::ENV, "sway"), (Wm::Niri, niri::ENV, "niri")];
    let has = |var: &str| std::env::var_os(var).is_some_and(|v| !v.is_empty());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    known.iter().find(|(_, var, name)| has(var) && desktop.contains(name)).or_else(|| known.iter().find(|(_, var, _)| has(var))).map_or(Wm::Other, |k| k.0)
}

/// The name of the monitor with keyboard focus.
pub fn focused_monitor() -> Option<String> {
    match detect() {
        Wm::Hyprland => hyprland::focused_monitor(),
        Wm::Sway => sway::focused_monitor(),
        Wm::Niri => niri::focused_monitor(),
        Wm::Other => None,
    }
}

/// A window on screen, in logical coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub rect: Rect,
    /// Its ext-foreign-toplevel identifier, for capturing the window itself;
    /// `None` where the compositor's IPC does not say.
    pub id: Option<String>,
    pub focused: bool,
}

/// Visible windows in logical coordinates, topmost first.
pub fn visible_windows() -> Vec<Window> {
    match detect() {
        Wm::Hyprland => hyprland::visible_windows(),
        Wm::Sway => sway::visible_windows(),
        Wm::Niri => niri::visible_windows(),
        Wm::Other => Vec::new(),
    }
}

/// Call before opening the editor: arranges for it to float, `width`×`height`,
/// centred on `monitor`. Returns what to run once the window is mapped.
/// Stacking desktops float windows anyway, so elsewhere this does nothing.
///
/// The returned step runs once the window is mapped and then again on the
/// event loop (every 100 ms, for up to a second) until it returns true:
/// tiling compositors lay a new window out tiled first and can undo a
/// resize sent before that settles, so placing is "apply, then check".
pub fn place_editor(monitor: &str, width: u32, height: u32) -> Placement {
    match detect() {
        Wm::Hyprland => hyprland::place_editor(monitor, width, height),
        Wm::Sway => sway::place_editor(monitor, width, height),
        Wm::Niri => niri::place_editor(monitor, width, height),
        Wm::Other => Box::new(|| true),
    }
}

/// A window as a backend reports it, for [`topmost_first`].
struct Candidate {
    floating: bool,
    /// Lower = focused more recently.
    recency: f64,
    window: Window,
}

/// The order a click should search windows in: floating ones (drawn above
/// tiles) first, then most recently focused first. Stable, so equal keys
/// keep the backend's order.
fn topmost_first(mut windows: Vec<Candidate>) -> Vec<Window> {
    windows.sort_by(|a, b| (!a.floating).cmp(&!b.floating).then(a.recency.total_cmp(&b.recency)));
    windows.into_iter().map(|c| c.window).collect()
}

/// One placement attempt; true once the window is where it should be (or
/// placing cannot work, so retrying is pointless).
pub type Placement = Box<dyn FnMut() -> bool>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_then_most_recent_first() {
        let c = |floating, recency, x| Candidate { floating, recency, window: Window { rect: Rect::new(x, 0.0, 1.0, 1.0), id: None, focused: false } };
        let order = topmost_first(vec![c(false, 0.0, 1.0), c(true, 5.0, 2.0), c(false, -1.0, 3.0), c(true, 1.0, 4.0)]);
        assert_eq!(order.iter().map(|w| w.rect.x).collect::<Vec<_>>(), [4.0, 2.0, 3.0, 1.0]);
    }
}

#[cfg(test)]
mod live {
    //! `WAYTORCH_WM_PROBE=1 cargo test wm_probe -- --nocapture` inside a session.
    #[test]
    fn wm_probe() {
        if std::env::var("WAYTORCH_WM_PROBE").is_err() {
            return;
        }
        println!("focused={:?}", super::focused_monitor());
        println!("windows={:?}", super::visible_windows());
    }
}
