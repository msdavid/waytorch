//! niri's IPC: one JSON request per line, one `{"Ok": ...}` / `{"Err": ...}`
//! reply per line. Shapes follow the `niri-ipc` crate (checked against 26.4).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::geom::Rect;

/// Send requests over one connection; returns each reply's `Ok` payload.
/// niri's IPC socket path.
pub const ENV: &str = "NIRI_SOCKET";

fn requests(reqs: &[Value]) -> Result<Vec<Value>> {
    let path = std::env::var(ENV).context("NIRI_SOCKET is not set")?;
    let stream = UnixStream::connect(path)?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut out = Vec::new();
    for req in reqs {
        writeln!(writer, "{req}")?;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut reply: Value = serde_json::from_str(&line)?;
        match reply.get_mut("Ok") {
            Some(ok) => out.push(ok.take()),
            None => return Err(anyhow!("niri: {}", reply["Err"])),
        }
    }
    Ok(out)
}

/// One request; `kind` is the Response variant to unwrap (e.g. "Windows").
fn get<T: for<'de> Deserialize<'de>>(kind: &str) -> Option<T> {
    let mut reply = requests(&[json!(kind)]).ok()?.pop()?;
    serde_json::from_value(reply.get_mut(kind)?.take()).ok()
}

#[derive(Deserialize)]
struct Output {
    name: String,
    logical: Option<Logical>,
}

#[derive(Deserialize)]
struct Logical {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
struct Workspace {
    id: u64,
    output: Option<String>,
    is_active: bool,
}

#[derive(Deserialize)]
struct Window {
    id: u64,
    pid: Option<i64>,
    workspace_id: Option<u64>,
    is_floating: bool,
    is_focused: bool,
    focus_timestamp: Option<Timestamp>,
    layout: Layout,
}

#[derive(Deserialize)]
struct Timestamp {
    secs: u64,
    nanos: u32,
}

#[derive(Deserialize)]
struct Layout {
    tile_size: (f64, f64),
    tile_pos_in_workspace_view: Option<(f64, f64)>,
}

pub fn focused_monitor() -> Option<String> {
    get::<Option<Output>>("FocusedOutput").flatten().map(|o| o.name)
}

/// Windows on each monitor's active workspace, floating first, then most
/// recently focused. Needs niri 25.08+, which reports window positions.
pub fn visible_windows() -> Vec<super::Window> {
    let get_all = || -> Option<Vec<super::Window>> {
        let outputs: HashMap<String, Output> = get("Outputs")?;
        let workspaces: Vec<Workspace> = get("Workspaces")?;
        let windows: Vec<Window> = get("Windows")?;
        // Workspace id -> its monitor's top-left in the global layout.
        let origin: HashMap<u64, (f64, f64)> = workspaces
            .iter()
            .filter(|w| w.is_active)
            .filter_map(|w| {
                let l = outputs.get(w.output.as_ref()?)?.logical.as_ref()?;
                Some((w.id, (l.x, l.y)))
            })
            .collect();
        let candidates = windows.iter().filter_map(|w| {
            let (ox, oy) = origin.get(&w.workspace_id?)?;
            let (x, y) = w.layout.tile_pos_in_workspace_view?;
            let (tw, th) = w.layout.tile_size;
            let recency = -w.focus_timestamp.as_ref().map_or(0.0, |t| t.secs as f64 + t.nanos as f64 * 1e-9);
            // niri's IPC names no ext-foreign-toplevel identifier: no id, so
            // its windows are cut from the screen.
            let window = super::Window { rect: Rect::new(ox + x, oy + y, tw, th), id: None, focused: w.is_focused };
            Some(super::Candidate { floating: w.is_floating, recency, window })
        });
        Some(super::topmost_first(candidates.collect()))
    };
    get_all().unwrap_or_default()
}

/// niri tiles new windows into columns; once ours is mapped, float it on
/// `monitor` and size it. `CenterWindow` centres using the size niri has
/// *now*, so later steps wait for the new size to land, then centre.
pub fn place_editor(monitor: &str, width: u32, height: u32) -> super::Placement {
    let monitor = monitor.to_string();
    let mut id = None;
    let action = |a: Value| json!({ "Action": a });
    Box::new(move || {
        let Some(w) = our_window() else { return true };
        let Some(id) = id else {
            id = Some(w.id);
            let w = w.id;
            return requests(&[
                action(json!({ "MoveWindowToMonitor": { "id": w, "output": monitor } })),
                action(json!({ "MoveWindowToFloating": { "id": w } })),
                action(json!({ "SetWindowWidth": { "id": w, "change": { "SetFixed": width } } })),
                action(json!({ "SetWindowHeight": { "id": w, "change": { "SetFixed": height } } })),
            ])
            .is_err();
        };
        if w.layout.tile_size != (width as f64, height as f64) {
            return false;
        }
        let _ = requests(&[action(json!({ "CenterWindow": { "id": id } }))]);
        true
    })
}

fn our_window() -> Option<Window> {
    let pid = std::process::id() as i64;
    get::<Vec<Window>>("Windows")?.into_iter().find(|w| w.pid == Some(pid))
}
