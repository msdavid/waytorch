//! Hyprland's IPC socket: which monitor has focus, where windows are, and
//! floating the editor window.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::APP_ID;
use crate::geom::Rect;

/// Set by Hyprland in every session it starts.
pub const ENV: &str = "HYPRLAND_INSTANCE_SIGNATURE";

fn socket() -> Result<PathBuf> {
    let sig = std::env::var(ENV).context("not running under Hyprland")?;
    // Hyprland moved its sockets from /tmp/hypr to $XDG_RUNTIME_DIR/hypr in 0.40.
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    [PathBuf::from(runtime), PathBuf::from("/tmp")]
        .into_iter()
        .map(|dir| dir.join("hypr").join(&sig).join(".socket.sock"))
        .find(|p| p.exists())
        .context("Hyprland's IPC socket was not found")
}

/// Send one request (`j/monitors`, `dispatch ...`, `[[BATCH]]...`) and return the reply.
fn request(cmd: &str) -> Result<String> {
    let mut s = UnixStream::connect(socket()?)?;
    s.write_all(cmd.as_bytes())?;
    let mut out = String::new();
    s.read_to_string(&mut out)?;
    Ok(out)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Monitor {
    name: String,
    focused: bool,
    #[serde(rename = "activeWorkspace")]
    active_workspace: Workspace,
    #[serde(rename = "specialWorkspace")]
    special_workspace: Workspace,
}

// Hyprland 0.57 sends `specialWorkspace` without an id: tolerate gaps.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Workspace {
    id: i64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Client {
    at: (f64, f64),
    size: (f64, f64),
    workspace: Workspace,
    mapped: bool,
    hidden: bool,
    floating: bool,
    #[serde(rename = "focusHistoryID")]
    focus_history_id: i64,
    pid: i64,
    address: String,
    /// The window's ext-foreign-toplevel identifier.
    #[serde(rename = "stableId")]
    stable_id: String,
}

pub fn focused_monitor() -> Option<String> {
    let monitors: Vec<Monitor> = serde_json::from_str(&request("j/monitors").ok()?).ok()?;
    monitors.into_iter().find(|m| m.focused).map(|m| m.name)
}

/// Visible windows in logical coordinates, topmost first (floating above
/// tiled, then most recently focused).
pub fn visible_windows() -> Vec<super::Window> {
    let get = || -> Option<Vec<super::Window>> {
        let monitors: Vec<Monitor> = serde_json::from_str(&request("j/monitors").ok()?).ok()?;
        let shown: Vec<i64> = monitors.iter().flat_map(|m| [m.active_workspace.id, m.special_workspace.id]).filter(|&id| id != 0).collect();
        let mut clients: Vec<Client> = serde_json::from_str(&request("j/clients").ok()?).ok()?;
        clients.retain(|c| c.mapped && !c.hidden && shown.contains(&c.workspace.id));
        let windows = clients.iter().map(|c| super::Candidate {
            floating: c.floating,
            recency: c.focus_history_id as f64,
            window: super::Window {
                rect: Rect::new(c.at.0, c.at.1, c.size.0, c.size.1),
                id: Some(c.stable_id.clone()).filter(|s| !s.is_empty()),
                focused: c.focus_history_id == 0,
            },
        });
        Some(super::topmost_first(windows.collect()))
    };
    get().unwrap_or_default()
}

/// Ask Hyprland to open our editor window floating, `width`×`height`,
/// centred on `monitor`. Returns false when the rule could not be set up
/// front, in which case call [`float_window`] once the window is mapped.
fn prepare_window(monitor: &str, width: u32, height: u32) -> bool {
    // Hyprland 0.55+ is configured in Lua; a named rule is replaced on re-run.
    let lua = format!(
        "hl.window_rule({{ name = \"waytorch\", match = {{ class = \"^{APP_ID}$\" }}, \
         float = true, center = true, size = \"{width} {height}\", monitor = \"{monitor}\" }})"
    );
    matches!(request(&format!("eval {lua}")), Ok(r) if r.trim() == "ok")
}

/// Hyprland tiles new windows: float ours, sized and centred on `monitor`.
/// Newer (Lua) Hyprland takes a rule before mapping, so the window never
/// flashes tiled; older (hyprlang) Hyprland is fixed up after mapping.
pub fn place_editor(monitor: &str, width: u32, height: u32) -> super::Placement {
    if prepare_window(monitor, width, height) {
        return Box::new(|| true);
    }
    let pid = std::process::id();
    Box::new(move || {
        float_window(pid, width, height);
        true
    })
}

fn float_window(pid: u32, width: u32, height: u32) {
    let Ok(clients) = request("j/clients") else { return };
    let Ok(clients) = serde_json::from_str::<Vec<Client>>(&clients) else { return };
    let Some(c) = clients.iter().find(|c| c.pid == pid as i64) else { return };
    let a = &c.address;
    let mut batch = String::from("[[BATCH]]");
    if !c.floating {
        batch += &format!("dispatch setfloating address:{a};");
    }
    batch += &format!("dispatch resizewindowpixel exact {width} {height},address:{a};");
    batch += "dispatch centerwindow;";
    let _ = request(&batch);
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_monitors_without_special_workspace_id() {
        let json = r#"[{"name":"DP-4","focused":true,"activeWorkspace":{"id":3,"name":"3"},"specialWorkspace":{"name":""}}]"#;
        let m: Vec<super::Monitor> = serde_json::from_str(json).unwrap();
        assert_eq!((m[0].name.as_str(), m[0].focused, m[0].active_workspace.id), ("DP-4", true, 3));
    }
}
