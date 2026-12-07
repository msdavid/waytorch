//! Freeze every monitor (no grim, no portal). Two backends, same result:
//! `ext-image-copy-capture` (the standard one: Hyprland, recent wlroots,
//! niri, COSMIC) and the older `wlr-screencopy` (wlroots, Hyprland, niri).
//! The `capture.protocol` setting, or `WAYTORCH_CAPTURE=wlr|ext` above it,
//! forces one, for troubleshooting.

use anyhow::{Context, Result, bail};

use crate::config::Protocol;
use smithay_client_toolkit::{
    delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shm::{Shm, ShmHandler, raw::RawPool},
};
use tiny_skia::{IntSize, Pixmap};
use wayland_client::{
    Connection, Proxy, QueueHandle, WEnum,
    globals::registry_queue_init,
    protocol::{
        wl_output::{self, Transform},
        wl_shm,
    },
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1, ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

use crate::geom::{Rect, Shot};
use crate::wl::{Ignore, readable_format, to_rgba};

/// Capture every monitor, cursor excluded.
/// How long to wait for the compositor to deliver every monitor's picture.
const CAPTURE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Connect and learn the monitors (names, positions), without capturing.
fn connect() -> Result<(wayland_client::globals::GlobalList, wayland_client::EventQueue<State>, State)> {
    let conn = Connection::connect_to_env().context("cannot reach the Wayland compositor (is Hyprland running?)")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let mut state =
        State { registry: RegistryState::new(&globals), outputs: OutputState::new(&globals, &qh), shm: Shm::bind(&globals, &qh)?, frames: Vec::new(), toplevels: Vec::new() };
    // Two round trips: one for wl_output, one for the xdg-output details.
    queue.roundtrip(&mut state)?;
    queue.roundtrip(&mut state)?;
    Ok((globals, queue, state))
}

/// Monitor names, in the compositor's order. Works while monitors sleep.
pub fn monitor_names() -> Result<Vec<String>> {
    Ok(monitors()?.into_iter().map(|m| m.name).collect())
}

/// A monitor as the compositor describes it, without capturing it.
pub struct Monitor {
    pub name: String,
    pub rect: Rect,
    pub scale: f64,
}

pub fn monitors() -> Result<Vec<Monitor>> {
    let (_, _, state) = connect()?;
    Ok(state
        .outputs
        .outputs()
        .filter_map(|o| {
            let info = state.outputs.info(&o)?;
            let (x, y) = info.logical_position.unwrap_or((0, 0));
            let (w, h) = info.logical_size.unwrap_or(info.modes.iter().find(|m| m.current).map_or((0, 0), |m| m.dimensions));
            Some(Monitor { name: info.name?, rect: Rect::new(x as f64, y as f64, w as f64, h as f64), scale: info.scale_factor as f64 })
        })
        .collect())
}

pub fn capture_all(protocol: Protocol) -> Result<Vec<Shot>> {
    let (globals, mut queue, mut state) = connect()?;
    let qh = queue.handle();
    let backend = Backend::bind(&globals, &qh, protocol)?;

    let outputs: Vec<wl_output::WlOutput> = state.outputs.outputs().collect();
    if outputs.is_empty() {
        bail!("no monitors found");
    }
    for (i, output) in outputs.iter().enumerate() {
        state.frames.push(Frame::default());
        backend.capture(output, &qh, i);
    }
    wait_for_frames(&mut queue, &mut state)?;

    // Gather what each monitor needs, then convert them in parallel: format
    // conversion and rotation touch every pixel of every monitor.
    let mut jobs = Vec::new();
    for (output, frame) in outputs.iter().zip(&mut state.frames) {
        let info = state.outputs.info(output).context("monitor vanished during capture")?;
        let name = info.name.clone().unwrap_or_default();
        if let Some(Err(e)) = &frame.result {
            bail!("capturing {name} failed: {e}");
        }
        let chosen = frame.chosen.context("no buffer")?;
        let (buffer, pool) = frame.buffer.take().context("no buffer")?;
        buffer.destroy();
        // ext tells us the buffer's transform; wlr buffers follow the output's.
        let transform = frame.transform.unwrap_or(info.transform);
        let (x, y) = info.logical_position.unwrap_or((0, 0));
        let logical = info.logical_size.map(|(w, h)| Rect::new(x as f64, y as f64, w as f64, h as f64));
        jobs.push((name, chosen, pool, transform, frame.y_invert, logical, (x, y)));
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = jobs
            .into_iter()
            .map(|(name, (fmt, w, h, stride), mut pool, transform, y_invert, logical, (x, y))| {
                scope.spawn(move || -> Result<Shot> {
                    let bytes = &pool.mmap()[..(stride * h) as usize];
                    let rgba = to_rgba(fmt, bytes, w, h, stride).context("unreadable pixel format")?;
                    let image = upright(rgba, w, h, transform, y_invert).context("bad capture size")?;
                    let rect = logical.unwrap_or(Rect::new(x as f64, y as f64, image.width() as f64, image.height() as f64));
                    Ok(Shot { name, rect, image })
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().map_err(|_| anyhow::anyhow!("capture worker panicked"))?).collect()
    })
}

/// Capture one window by its ext-foreign-toplevel identifier: its own
/// pixels, so whatever overlaps it is left out. `Ok(None)` when the
/// compositor cannot capture windows or no longer lists this one; the
/// caller then cuts the window from a screen capture instead.
pub fn capture_window(id: &str) -> Result<Option<Pixmap>> {
    let (globals, mut queue, mut state) = connect()?;
    let qh = queue.handle();
    let list: Result<ExtForeignToplevelListV1, _> = globals.bind(&qh, 1..=1, ToplevelListData);
    let sources: Result<ExtForeignToplevelImageCaptureSourceManagerV1, _> = globals.bind(&qh, 1..=1, Ignore);
    let manager: Result<ExtImageCopyCaptureManagerV1, _> = globals.bind(&qh, 1..=1, Ignore);
    let (Ok(list), Ok(sources), Ok(manager)) = (list, sources, manager) else { return Ok(None) };
    // The list sends every window with its identifier right away.
    queue.roundtrip(&mut state)?;
    list.stop();
    let Some(handle) = state.toplevels.iter().find(|(_, ident)| ident == id).map(|(h, _)| h.clone()) else {
        return Ok(None);
    };
    let source = sources.create_source(&handle, &qh, Ignore);
    state.frames.push(Frame::default());
    manager.create_session(&source.clone(), Options::empty(), &qh, SessionData { i: 0, source });
    wait_for_frames(&mut queue, &mut state)?;
    let frame = &mut state.frames[0];
    if let Some(Err(e)) = &frame.result {
        bail!("capturing the window failed: {e}");
    }
    let (fmt, w, h, stride) = frame.chosen.context("no buffer")?;
    let (buffer, mut pool) = frame.buffer.take().context("no buffer")?;
    buffer.destroy();
    let rgba = to_rgba(fmt, &pool.mmap()[..(stride * h) as usize], w, h, stride).context("unreadable pixel format")?;
    Ok(Some(upright(rgba, w, h, frame.transform.unwrap_or(Transform::Normal), false).context("bad capture size")?))
}

/// The window list; each window it announces becomes a [`ToplevelData`].
struct ToplevelListData;

impl Dispatch2<ExtForeignToplevelListV1, State> for ToplevelListData {
    fn event(&self, _: &mut State, _: &ExtForeignToplevelListV1, _: ext_foreign_toplevel_list_v1::Event, _: &Connection, _: &QueueHandle<State>) {}

    fn event_created_child(opcode: u16, qh: &QueueHandle<State>) -> std::sync::Arc<dyn wayland_client::backend::ObjectData> {
        assert_eq!(opcode, ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE, "the list creates only toplevels");
        qh.make_data::<ExtForeignToplevelHandleV1, _>(ToplevelData)
    }
}

/// One listed window: only its identifier matters here.
struct ToplevelData;

impl Dispatch2<ExtForeignToplevelHandleV1, State> for ToplevelData {
    fn event(&self, state: &mut State, handle: &ExtForeignToplevelHandleV1, event: ext_foreign_toplevel_handle_v1::Event, _: &Connection, _: &QueueHandle<State>) {
        if let ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } = event {
            state.toplevels.push((handle.clone(), identifier));
        }
    }
}

/// Run the event loop until every frame slot has a result.
fn wait_for_frames(queue: &mut wayland_client::EventQueue<State>, state: &mut State) -> Result<()> {
    // A frame only completes when the compositor next renders, which never
    // happens while the monitors are asleep (DPMS off): give up instead.
    let deadline = std::time::Instant::now() + CAPTURE_TIMEOUT;
    while state.frames.iter().any(|f| f.result.is_none()) {
        queue.dispatch_pending(state)?;
        if state.frames.iter().all(|f| f.result.is_some()) {
            break;
        }
        queue.flush()?;
        let Some(guard) = queue.prepare_read() else { continue };
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            bail!("the compositor sent no picture within {}s (are the monitors asleep?)", CAPTURE_TIMEOUT.as_secs());
        }
        let fd = guard.connection_fd();
        let mut fds = [rustix::event::PollFd::new(&fd, rustix::event::PollFlags::IN)];
        let timeout = rustix::event::Timespec::try_from(left).ok();
        if rustix::event::poll(&mut fds, timeout.as_ref())? > 0 {
            guard.read()?;
        }
    }
    Ok(())
}

/// Rotate/flip a raw screencopy buffer into the orientation the user sees.
fn upright(rgba: Vec<u8>, w: u32, h: u32, transform: Transform, y_invert: bool) -> Option<Pixmap> {
    if transform == Transform::Normal && !y_invert {
        return Pixmap::from_vec(rgba, IntSize::from_wh(w, h)?);
    }
    let t = transform as u32;
    let (sin, cos) = [(0, 1), (1, 0), (0, -1), (-1, 0)][(t & 3) as usize];
    let flip = t & 4 != 0;
    let (ow, oh) = if t & 1 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    // Work in doubled coordinates around the centre so everything stays integer.
    for by in 0..h {
        for bx in 0..w {
            let cx = 2 * bx as i64 + 1 - w as i64;
            let mut cy = 2 * by as i64 + 1 - h as i64;
            if y_invert {
                cy = -cy;
            }
            let mut x = cos * cx - sin * cy;
            let y = sin * cx + cos * cy;
            if flip {
                x = -x;
            }
            let ox = ((x + ow as i64 - 1) / 2) as u32;
            let oy = ((y + oh as i64 - 1) / 2) as u32;
            let s = ((by * w + bx) * 4) as usize;
            let d = ((oy * ow + ox) * 4) as usize;
            out[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
        }
    }
    Pixmap::from_vec(out, IntSize::from_wh(ow, oh)?)
}

struct State {
    registry: RegistryState,
    outputs: OutputState,
    shm: Shm,
    frames: Vec<Frame>,
    /// Windows the compositor listed, with their identifiers.
    toplevels: Vec<(ExtForeignToplevelHandleV1, String)>,
}

#[derive(Default)]
struct Frame {
    offered: Vec<(wl_shm::Format, u32, u32, u32)>,
    chosen: Option<(wl_shm::Format, u32, u32, u32)>,
    /// Each frame gets its own exactly-sized pool, as grim does: niri rejects
    /// buffers from a pool that was grown with `wl_shm_pool.resize`.
    buffer: Option<(wayland_client::protocol::wl_buffer::WlBuffer, RawPool)>,
    y_invert: bool,
    transform: Option<Transform>,
    /// ext only: the session's buffer size and formats, before `done`.
    size: Option<(u32, u32)>,
    formats: Vec<wl_shm::Format>,
    result: Option<Result<(), String>>,
}

/// The capture protocol in use; ext is preferred when the compositor has it.
enum Backend {
    Ext { sources: ExtOutputImageCaptureSourceManagerV1, manager: ExtImageCopyCaptureManagerV1 },
    Wlr(ZwlrScreencopyManagerV1),
}

impl Backend {
    fn bind(globals: &wayland_client::globals::GlobalList, qh: &QueueHandle<State>, protocol: Protocol) -> Result<Self> {
        let force = match std::env::var("WAYTORCH_CAPTURE").as_deref() {
            Ok("ext") => Protocol::Ext,
            Ok("wlr") => Protocol::Wlr,
            _ => protocol,
        };
        if force != Protocol::Wlr {
            let sources = globals.bind(qh, 1..=1, Ignore);
            let manager = globals.bind(qh, 1..=1, Ignore);
            if let (Ok(sources), Ok(manager)) = (sources, manager) {
                return Ok(Backend::Ext { sources, manager });
            }
        }
        if force != Protocol::Ext
            && let Ok(m) = globals.bind(qh, 1..=3, Ignore)
        {
            return Ok(Backend::Wlr(m));
        }
        bail!(
            "this compositor offers no screen capture protocol waytorch can use \
             (ext-image-copy-capture or wlr-screencopy); GNOME and KDE are not supported"
        )
    }

    /// Start capturing `output` into frame slot `i`, cursor excluded.
    fn capture(&self, output: &wl_output::WlOutput, qh: &QueueHandle<State>, i: usize) {
        match self {
            Backend::Ext { sources, manager } => {
                let source = sources.create_source(output, qh, Ignore);
                manager.create_session(&source.clone(), Options::empty(), qh, SessionData { i, source });
            }
            Backend::Wlr(m) => {
                m.capture_output(0, output, qh, FrameData(i));
            }
        }
    }
}

struct FrameData(usize);

impl State {
    /// Pick a readable offered format and allocate its buffer for slot `i`.
    /// Returns the wl_buffer to copy into, or None (already chosen, or failed).
    fn alloc(&mut self, i: usize, qh: &QueueHandle<State>) -> Option<wayland_client::protocol::wl_buffer::WlBuffer> {
        let f = &mut self.frames[i];
        if f.chosen.is_some() {
            return None;
        }
        let Some(&(fmt, w, h, stride)) = f.offered.iter().find(|o| readable_format(o.0)) else {
            f.result = Some(Err("no readable pixel format offered".into()));
            return None;
        };
        match RawPool::new((stride * h) as usize, &self.shm) {
            Ok(mut pool) => {
                let wl = pool.create_buffer(0, w as i32, h as i32, stride as i32, fmt, Ignore, qh);
                f.buffer = Some((wl.clone(), pool));
                f.chosen = Some((fmt, w, h, stride));
                Some(wl)
            }
            Err(e) => {
                f.result = Some(Err(e.to_string()));
                None
            }
        }
    }
}

impl FrameData {
    fn start_copy(&self, state: &mut State, frame: &ZwlrScreencopyFrameV1, qh: &QueueHandle<State>) {
        if let Some(buffer) = state.alloc(self.0, qh) {
            frame.copy(&buffer);
        }
    }
}

/// An ext capture session for frame slot `i`. It keeps its source alive and
/// learns the buffer size and formats before the single frame is taken.
struct SessionData {
    i: usize,
    source: ExtImageCaptureSourceV1,
}

impl Dispatch2<ExtImageCopyCaptureSessionV1, State> for SessionData {
    fn event(&self, state: &mut State, session: &ExtImageCopyCaptureSessionV1, event: ext_image_copy_capture_session_v1::Event, _: &Connection, qh: &QueueHandle<State>) {
        use ext_image_copy_capture_session_v1::Event as E;
        let i = self.i;
        match event {
            E::BufferSize { width, height } => state.frames[i].size = Some((width, height)),
            E::ShmFormat { format: WEnum::Value(format) } => state.frames[i].formats.push(format),
            E::Done => {
                if state.frames[i].chosen.is_some() {
                    return; // constraints changed mid-capture; the frame will report it
                }
                let Some((w, h)) = state.frames[i].size else {
                    state.frames[i].result = Some(Err("the compositor sent no buffer size".into()));
                    return;
                };
                let formats = std::mem::take(&mut state.frames[i].formats);
                // ext leaves the stride to us: tightly packed rows.
                state.frames[i].offered = formats.into_iter().filter_map(|f| Some((f, w, h, w * crate::wl::bytes_per_pixel(f)?))).collect();
                if let Some(buffer) = state.alloc(i, qh) {
                    let frame = session.create_frame(qh, ExtFrameData(i));
                    frame.attach_buffer(&buffer);
                    frame.damage_buffer(0, 0, w as i32, h as i32);
                    frame.capture();
                }
            }
            E::Stopped => {
                if state.frames[i].result.is_none() {
                    state.frames[i].result = Some(Err("the compositor stopped the capture".into()));
                }
                session.destroy();
                self.source.destroy();
            }
            _ => {}
        }
    }
}

struct ExtFrameData(usize);

impl Dispatch2<ExtImageCopyCaptureFrameV1, State> for ExtFrameData {
    fn event(&self, state: &mut State, frame: &ExtImageCopyCaptureFrameV1, event: ext_image_copy_capture_frame_v1::Event, _: &Connection, _: &QueueHandle<State>) {
        use ext_image_copy_capture_frame_v1::Event as E;
        let f = &mut state.frames[self.0];
        match event {
            E::Transform { transform: WEnum::Value(t) } => f.transform = Some(t),
            E::Ready => {
                f.result = Some(Ok(()));
                frame.destroy();
            }
            E::Failed { reason } => {
                f.result = Some(Err(format!("the compositor refused the copy ({reason:?})")));
                frame.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch2<ZwlrScreencopyFrameV1, State> for FrameData {
    fn event(&self, state: &mut State, frame: &ZwlrScreencopyFrameV1, event: zwlr_screencopy_frame_v1::Event, _: &Connection, qh: &QueueHandle<State>) {
        use zwlr_screencopy_frame_v1::Event as E;
        match event {
            E::Buffer { format: WEnum::Value(format), width, height, stride } => {
                state.frames[self.0].offered.push((format, width, height, stride));
                // Version 1-2 never sends buffer_done: copy straight away.
                if frame.version() < 3 {
                    self.start_copy(state, frame, qh);
                }
            }
            E::BufferDone => self.start_copy(state, frame, qh),
            E::Flags { flags: WEnum::Value(flags) } => {
                state.frames[self.0].y_invert = flags.contains(zwlr_screencopy_frame_v1::Flags::YInvert);
            }
            E::Ready { .. } => {
                state.frames[self.0].result = Some(Ok(()));
                frame.destroy();
            }
            E::Failed => {
                state.frames[self.0].result = Some(Err("the compositor refused the copy".into()));
                frame.destroy();
            }
            _ => {}
        }
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_registry!(State);
smithay_client_toolkit::delegate_dispatch2!(State);

#[cfg(test)]
mod tests {
    use super::*;

    // 2x1 buffer: red, green.
    fn src() -> Vec<u8> {
        vec![255, 0, 0, 255, 0, 255, 0, 255]
    }

    fn first(p: &Pixmap) -> (u32, u32, u8) {
        (p.width(), p.height(), p.pixel(0, 0).unwrap().red())
    }

    #[test]
    fn transforms_put_pixels_where_the_user_sees_them() {
        assert_eq!(first(&upright(src(), 2, 1, Transform::Normal, false).unwrap()), (2, 1, 255));
        assert_eq!(first(&upright(src(), 2, 1, Transform::_180, false).unwrap()), (2, 1, 0));
        assert_eq!(first(&upright(src(), 2, 1, Transform::Flipped, false).unwrap()), (2, 1, 0));
        let r90 = upright(src(), 2, 1, Transform::_90, false).unwrap();
        assert_eq!((r90.width(), r90.height()), (1, 2));
        // y-invert on a single row changes nothing.
        assert_eq!(first(&upright(src(), 2, 1, Transform::Normal, true).unwrap()), (2, 1, 255));
    }
}
