//! Sway's i3-compatible IPC: a binary header ("i3-ipc", length, type) then JSON.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;

use crate::geom::Rect;

/// Sway's IPC socket path.
pub const ENV: &str = "SWAYSOCK";

const RUN_COMMAND: u32 = 0;
const GET_OUTPUTS: u32 = 3;
const GET_TREE: u32 = 4;
const MAGIC: &[u8; 6] = b"i3-ipc";

fn request(kind: u32, payload: &str) -> Result<String> {
    let path = std::env::var(ENV).context("SWAYSOCK is not set")?;
    let mut s = UnixStream::connect(path)?;
    let mut msg = MAGIC.to_vec();
    msg.extend((payload.len() as u32).to_ne_bytes());
    msg.extend(kind.to_ne_bytes());
    msg.extend(payload.as_bytes());
    s.write_all(&msg)?;
    let mut head = [0u8; 14];
    s.read_exact(&mut head)?;
    if &head[..6] != MAGIC {
        bail!("not an i3-ipc reply");
    }
    let len = u32::from_ne_bytes(head[6..10].try_into()?) as usize;
    let mut body = vec![0u8; len];
    s.read_exact(&mut body)?;
    Ok(String::from_utf8(body)?)
}

#[derive(Deserialize)]
struct Output {
    name: String,
    #[serde(default)]
    focused: bool,
}

pub fn focused_monitor() -> Option<String> {
    let outputs: Vec<Output> = serde_json::from_str(&request(GET_OUTPUTS, "").ok()?).ok()?;
    outputs.into_iter().find(|o| o.focused).map(|o| o.name)
}

/// Every view sway marks visible, floating ones first (they sit on top).
pub fn visible_windows() -> Vec<super::Window> {
    let Some(tree) = request(GET_TREE, "").ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    collect(&tree, false, &mut windows);
    super::topmost_first(windows)
}

fn collect(node: &Value, in_floating: bool, out: &mut Vec<super::Candidate>) {
    // Views (actual windows) carry a pid; containers only hold children.
    if node.get("pid").is_some_and(|p| p.is_number()) && node["visible"] == Value::Bool(true) {
        let r = &node["rect"];
        let num = |k: &str| r[k].as_f64().unwrap_or(0.0);
        let rect = Rect::new(num("x"), num("y"), num("width"), num("height"));
        // Sway reports no focus history; tree order stands in for it.
        let id = node["foreign_toplevel_identifier"].as_str().map(String::from);
        let focused = node["focused"] == Value::Bool(true);
        out.push(super::Candidate { floating: in_floating, recency: 0.0, window: super::Window { rect, id, focused } });
    }
    for (key, floats) in [("floating_nodes", true), ("nodes", in_floating)] {
        for child in node[key].as_array().into_iter().flatten() {
            collect(child, floats, out);
        }
    }
}

/// Sway tiles new windows; once ours is mapped, float it on `monitor`,
/// sized and centred. Sway adopts the size a floating client commits, which
/// can undo a resize sent too early, so later steps re-apply until it holds.
/// (A runtime `for_window` rule would avoid this but pile up one per run.)
pub fn place_editor(monitor: &str, width: u32, height: u32) -> super::Placement {
    let pid = std::process::id();
    let fit = format!("resize set width {width} px height {height} px, move position center");
    let mut first = Some(format!("[pid={pid}] floating enable, move container to output \"{}\", {fit}", monitor.replace('"', "")));
    Box::new(move || {
        if let Some(cmd) = first.take() {
            return request(RUN_COMMAND, &cmd).is_err();
        }
        // `resize set` sizes the frame (borders included) and may clamp the
        // height to the screen, so the width says whether it took.
        match frame_width(pid) {
            Some(w) if w == width => true,
            Some(_) => request(RUN_COMMAND, &format!("[pid={pid}] {fit}")).is_err(),
            None => true,
        }
    })
}

/// The width of our window's frame as sway has it.
fn frame_width(pid: u32) -> Option<u32> {
    let tree: Value = serde_json::from_str(&request(GET_TREE, "").ok()?).ok()?;
    Some(find_pid(&tree, pid)?["rect"]["width"].as_u64()? as u32)
}

fn find_pid(node: &Value, pid: u32) -> Option<&Value> {
    if node["pid"].as_u64() == Some(pid as u64) {
        return Some(node);
    }
    ["nodes", "floating_nodes"].iter().flat_map(|k| node[*k].as_array().into_iter().flatten()).find_map(|c| find_pid(c, pid))
}
