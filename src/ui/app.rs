//! The Wayland side of the UI: surfaces, buffers, scaling, pointer and
//! keyboard. It knows nothing about screenshots; it feeds a [`Scene`].
//!
//! Optional protocols degrade gracefully: without fractional-scale and
//! viewporter the integer output scale is used, and without cursor-shape the
//! compositor's default cursor stays.

use std::io::Read;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    data_device_manager::{
        DataDeviceManagerState,
        data_device::{DataDevice, DataDeviceData, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
    },
    delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{calloop::EventLoop, calloop_wayland_source::WaylandSource},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{PointerEvent, PointerEventKind, PointerHandler, cursor_shape::CursorShapeManager},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        xdg::{
            XdgShell,
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
        },
    },
    shm::{
        Shm, ShmHandler,
        slot::{Buffer, SlotPool},
    },
};
use tiny_skia::PixmapMut;
use wayland_client::{
    Connection, Proxy, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_data_device, wl_data_device_manager::DndAction, wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

use super::{Button, Cursor, Flow, Input, Mods, Scene, View};
use crate::geom::Rect;
use crate::wl::Ignore;

/// What to put on screen.
pub enum Surfaces {
    /// One full-screen overlay per monitor: (output name, logical rect, scale).
    Overlay(Vec<(String, Rect, f64)>),
    /// A normal window, placed by `place` (see [`crate::wm::place_editor`]).
    /// `size` is the logical size to open at unless the compositor decides.
    Window { title: String, size: (u32, u32), scale: f64, place: crate::wm::Placement },
}

enum Kind {
    Layer(LayerSurface),
    Window(Window),
}

struct Surf {
    kind: Kind,
    origin: (f64, f64),
    size: (u32, u32),
    scale: f64,
    viewport: Option<WpViewport>,
    _fractional: Option<WpFractionalScaleV1>,
    configured: bool,
    /// What to repaint, in scene coordinates; None = nothing.
    damage: Option<Rect>,
    frame_pending: bool,
    buffers: Vec<Buffer>,
}

impl Surf {
    /// Mark the whole surface for repainting.
    fn invalidate(&mut self) {
        self.damage = Some(self.scene_rect());
    }

    /// Mark the part of the surface that `r` (scene coordinates) covers.
    fn add_damage(&mut self, r: Rect) {
        if let Some(r) = r.intersect(&self.scene_rect()) {
            self.damage = Some(self.damage.map_or(r, |d| d.union(&r)));
        }
    }

    fn wl(&self) -> &wl_surface::WlSurface {
        match &self.kind {
            Kind::Layer(l) => l.wl_surface(),
            Kind::Window(w) => w.wl_surface(),
        }
    }

    fn scene_rect(&self) -> Rect {
        Rect::new(self.origin.0, self.origin.1, self.size.0 as f64, self.size.1 as f64)
    }
}

pub struct App<S> {
    scene: S,
    registry: RegistryState,
    seat: SeatState,
    outputs: OutputState,
    compositor: CompositorState,
    shm: Shm,
    pool: SlotPool,
    /// RGBA in memory, so tiny-skia can paint straight into the buffer.
    rgba: bool,
    cursor_shapes: Option<CursorShapeManager>,
    cursor_device: Option<WpCursorShapeDeviceV1>,
    cursor: Option<Cursor>,
    pointer: Option<wl_pointer::WlPointer>,
    pointer_serial: u32,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pub(super) kbd: super::keyboard::Keyboard,
    pub(super) mods: Mods,
    surfaces: Vec<Surf>,
    /// Placement still in progress, and when it started (None until mapped).
    place: Option<(crate::wm::Placement, Option<Instant>)>,
    place_next: Instant,
    quit: bool,
    /// Drag-and-drop of files; None when the compositor has no data device
    /// manager (everything else still works).
    dnd: Option<DataDeviceManagerState>,
    data_device: Option<DataDevice>,
    /// Dropped paths, parsed on a reader thread and drained by the main loop.
    dropped_tx: mpsc::Sender<Vec<std::path::PathBuf>>,
    dropped_rx: mpsc::Receiver<Vec<std::path::PathBuf>>,
}

/// The mime type a file manager offers for dragged files.
const URI_LIST: &str = "text/uri-list";

/// Show `surfaces` and run `scene` until it returns [`Flow::Quit`] or the
/// window is closed.
pub fn run<S: Scene + 'static>(scene: S, surfaces: Surfaces) -> Result<S> {
    let conn = Connection::connect_to_env().context("cannot reach the Wayland compositor")?;
    let (globals, mut queue) = registry_queue_init::<App<S>>(&conn)?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("no wl_compositor")?;
    let shm = Shm::bind(&globals, &qh).context("no wl_shm")?;
    let fractional: Option<WpFractionalScaleManagerV1> = globals.bind(&qh, 1..=1, Ignore).ok();
    let viewporter: Option<WpViewporter> = globals.bind(&qh, 1..=1, Ignore).ok();
    let (dropped_tx, dropped_rx) = mpsc::channel();
    let mut app = App {
        scene,
        registry: RegistryState::new(&globals),
        seat: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        pool: SlotPool::new(1 << 20, &shm)?,
        rgba: false,
        shm,
        cursor_shapes: CursorShapeManager::bind(&globals, &qh).ok(),
        cursor_device: None,
        cursor: None,
        pointer: None,
        pointer_serial: 0,
        keyboard: None,
        kbd: Default::default(),
        mods: Mods::default(),
        surfaces: Vec::new(),
        place: None,
        place_next: Instant::now(),
        quit: false,
        dnd: DataDeviceManagerState::bind(&globals, &qh).ok(),
        data_device: None,
        dropped_tx,
        dropped_rx,
    };
    // Learn outputs, seats and shm formats before making surfaces.
    queue.roundtrip(&mut app)?;
    queue.roundtrip(&mut app)?;
    app.rgba = app.shm.formats().contains(&wl_shm::Format::Abgr8888);

    let make_scale_objs = |surface: &wl_surface::WlSurface, index: usize| {
        let viewport = viewporter.as_ref().map(|v| v.get_viewport(surface, &qh, Ignore));
        let frac = match (&viewport, &fractional) {
            (Some(_), Some(f)) => Some(f.get_fractional_scale(surface, &qh, FractionalScale(index))),
            _ => None,
        };
        (viewport, frac)
    };

    match surfaces {
        Surfaces::Overlay(monitors) => {
            let layer_shell = LayerShell::bind(&globals, &qh).context("the compositor has no layer-shell")?;
            for (name, rect, scale) in monitors {
                let output = app.outputs.outputs().find(|o| app.outputs.info(o).and_then(|i| i.name).as_deref() == Some(name.as_str()));
                let surface = app.compositor.create_surface(&qh);
                let index = app.surfaces.len();
                let (viewport, frac) = make_scale_objs(&surface, index);
                let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("waytorch"), output.as_ref());
                layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
                layer.set_exclusive_zone(-1);
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                layer.commit();
                app.surfaces.push(Surf {
                    kind: Kind::Layer(layer),
                    origin: (rect.x, rect.y),
                    size: (rect.w as u32, rect.h as u32),
                    scale: if viewport.is_some() { scale } else { scale.ceil() },
                    viewport,
                    _fractional: frac,
                    configured: false,
                    damage: None, // set by the first configure
                    frame_pending: false,
                    buffers: Vec::new(),
                });
            }
        }
        Surfaces::Window { title, size, scale, place } => {
            let xdg = XdgShell::bind(&globals, &qh).context("the compositor has no xdg-shell")?;
            let surface = app.compositor.create_surface(&qh);
            let (viewport, frac) = make_scale_objs(&surface, 0);
            let window = xdg.create_window(surface, WindowDecorations::RequestServer, &qh);
            window.set_title(title);
            window.set_app_id(crate::wm::APP_ID);
            window.set_min_size(Some((560, 360)));
            window.commit();
            app.place = Some((place, None));
            app.surfaces.push(Surf {
                kind: Kind::Window(window),
                origin: (0.0, 0.0),
                size,
                scale: if viewport.is_some() { scale } else { scale.ceil() },
                viewport,
                _fractional: frac,
                configured: false,
                damage: None, // set by the first configure
                frame_pending: false,
                buffers: Vec::new(),
            });
        }
    }

    let mut event_loop: EventLoop<App<S>> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), queue).insert(event_loop.handle()).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut last_tick = Instant::now();
    while !app.quit {
        let wait = app.kbd.next_repeat_in().map_or(Duration::from_millis(50), |d| d.min(Duration::from_millis(50)));
        event_loop.dispatch(wait, &mut app)?;
        if app.place.as_ref().is_some_and(|(_, s)| s.is_some()) && Instant::now() >= app.place_next {
            app.step_placement();
        }
        for input in app.kbd.due_repeats() {
            app.feed(input);
        }
        if last_tick.elapsed() >= Duration::from_millis(50) {
            last_tick = Instant::now();
            let flow = app.scene.tick();
            app.apply(flow);
        }
        while let Ok(paths) = app.dropped_rx.try_recv() {
            if !paths.is_empty() {
                app.feed(Input::Files(paths));
            }
        }
        app.redraw(&qh);
        conn.flush()?;
    }
    // Make the overlay vanish before anything slow happens next.
    for s in app.surfaces.drain(..) {
        drop(s);
    }
    conn.flush()?;
    Ok(app.scene)
}

impl<S: Scene + 'static> App<S> {
    fn apply(&mut self, flow: Flow) {
        match flow {
            Flow::Idle => {}
            Flow::Quit => self.quit = true,
            Flow::RedrawAll => self.surfaces.iter_mut().for_each(Surf::invalidate),
            Flow::Damage(r) => {
                for s in &mut self.surfaces {
                    s.add_damage(r);
                }
            }
        }
        self.update_cursor();
    }

    pub(super) fn update_cursor(&mut self) {
        let want = self.scene.cursor(self.mods);
        if self.cursor != Some(want)
            && let Some(d) = &self.cursor_device
        {
            d.set_shape(self.pointer_serial, want);
            self.cursor = Some(want);
        }
    }

    fn redraw(&mut self, qh: &QueueHandle<Self>) {
        for i in 0..self.surfaces.len() {
            let s = &self.surfaces[i];
            if !s.configured || s.damage.is_none() || s.frame_pending {
                continue;
            }
            if let Err(e) = self.draw_surface(i, qh) {
                eprintln!("waytorch: draw failed: {e:#}");
                self.quit = true;
            }
        }
    }

    fn draw_surface(&mut self, i: usize, qh: &QueueHandle<Self>) -> Result<()> {
        let s = &mut self.surfaces[i];
        let pw = ((s.size.0 as f64 * s.scale).round() as u32).max(1);
        let ph = ((s.size.1 as f64 * s.scale).round() as u32).max(1);
        let stride = pw as i32 * 4;
        let format = if self.rgba { wl_shm::Format::Abgr8888 } else { wl_shm::Format::Argb8888 };
        // Reuse a buffer the compositor has released, else make one.
        s.buffers.retain(|b| b.height() == ph as i32 && b.stride() == stride);
        let idx = match s.buffers.iter().position(|b| self.pool.canvas(b).is_some()) {
            Some(idx) => idx,
            None => {
                let (b, _) = self.pool.create_buffer(pw as i32, ph as i32, stride, format)?;
                s.buffers.push(b);
                s.buffers.len() - 1
            }
        };
        let canvas = self.pool.canvas(&s.buffers[idx]).context("buffer busy")?;
        let view = View { index: i, origin: s.origin, size: (s.size.0 as f64, s.size.1 as f64), scale: s.scale };
        {
            let mut px = PixmapMut::from_bytes(canvas, pw, ph).context("bad buffer size")?;
            self.scene.draw(&mut px, &view);
        }
        if !self.rgba {
            for p in canvas.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
        }
        let surface = s.wl().clone();
        match &s.viewport {
            Some(v) => v.set_destination(s.size.0 as i32, s.size.1 as i32),
            None => surface.set_buffer_scale(s.scale as i32),
        }
        // The whole buffer is repainted (buffers alternate, so partial
        // painting would need copying), but the compositor only has to
        // recomposite what changed.
        let d = s.damage.take().unwrap_or(s.scene_rect());
        let (x0, y0) = (((d.x - s.origin.0) * s.scale).floor().max(0.0), ((d.y - s.origin.1) * s.scale).floor().max(0.0));
        let (x1, y1) = (((d.right() - s.origin.0) * s.scale).ceil().min(pw as f64), ((d.bottom() - s.origin.1) * s.scale).ceil().min(ph as f64));
        surface.damage_buffer(x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32);
        surface.frame(qh, smithay_client_toolkit::compositor::FrameCallbackData(surface.clone()));
        s.buffers[idx].attach_to(&surface)?;
        surface.commit();
        s.frame_pending = true;
        Ok(())
    }

    fn index_of(&self, surface: &wl_surface::WlSurface) -> Option<usize> {
        self.surfaces.iter().position(|s| s.wl() == surface)
    }

    /// Run one placement step; stop once it reports done or after a second.
    fn step_placement(&mut self) {
        let Some((place, Some(started))) = &mut self.place else { return };
        if place() || started.elapsed() > Duration::from_secs(1) {
            self.place = None;
        }
        self.place_next = Instant::now() + Duration::from_millis(100);
    }

    pub(super) fn feed(&mut self, ev: Input) {
        let flow = self.scene.input(ev, self.mods);
        self.apply(flow);
    }
}

/// Per-surface user data for fractional-scale events.
struct FractionalScale(usize);

impl<S: Scene + 'static> Dispatch2<WpFractionalScaleV1, App<S>> for FractionalScale {
    fn event(&self, app: &mut App<S>, _: &WpFractionalScaleV1, ev: wp_fractional_scale_v1::Event, _: &Connection, _: &QueueHandle<App<S>>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = ev
            && let Some(s) = app.surfaces.get_mut(self.0)
        {
            let scale = scale as f64 / 120.0;
            if (s.scale - scale).abs() > f64::EPSILON {
                s.scale = scale;
                s.invalidate();
            }
        }
    }
}

impl<S: Scene + 'static> CompositorHandler for App<S> {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        // Only used when there is no viewporter (integer scaling).
        if let Some(i) = self.index_of(surface) {
            let s = &mut self.surfaces[i];
            if s.viewport.is_none() && s.scale != factor as f64 {
                s.scale = factor as f64;
                s.invalidate();
            }
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, _: u32) {
        if let Some(i) = self.index_of(surface) {
            self.surfaces[i].frame_pending = false;
            // The first frame callback means the window is mapped and known
            // to the compositor: start placing it.
            if let Some((_, started @ None)) = &mut self.place {
                *started = Some(Instant::now());
                self.step_placement();
            }
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl<S: Scene + 'static> LayerShellHandler for App<S> {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.quit = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, cfg: LayerSurfaceConfigure, _: u32) {
        if let Some(i) = self.index_of(layer.wl_surface()) {
            let s = &mut self.surfaces[i];
            if cfg.new_size.0 > 0 && cfg.new_size.1 > 0 {
                s.size = cfg.new_size;
            }
            s.configured = true;
            s.invalidate();
        }
    }
}

impl<S: Scene + 'static> WindowHandler for App<S> {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.quit = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, window: &Window, cfg: WindowConfigure, _: u32) {
        let Some(i) = self.index_of(window.wl_surface()) else { return };
        let s = &mut self.surfaces[i];
        if let (Some(w), Some(h)) = cfg.new_size {
            s.size = (w.get(), h.get());
        }
        s.configured = true;
        s.invalidate();
        let (w, h) = (s.size.0 as f64, s.size.1 as f64);
        self.scene.resized(w, h);
    }
}

impl<S: Scene + 'static> SeatHandler for App<S> {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if self.data_device.is_none()
            && let Some(m) = &self.dnd
        {
            self.data_device = Some(m.get_data_device(qh, &seat));
        }
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = Some(seat.get_keyboard(qh, super::keyboard::KeyboardData));
        }
        if cap == Capability::Pointer
            && self.pointer.is_none()
            && let Ok(p) = self.seat.get_pointer(qh, &seat)
        {
            self.cursor_device = self.cursor_shapes.as_ref().map(|m| m.get_shape_device(&p, qh));
            self.pointer = Some(p);
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard
            && let Some(k) = self.keyboard.take()
        {
            k.release();
        }
        if cap == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
            self.cursor_device = None;
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl<S: Scene + 'static> PointerHandler for App<S> {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            let Some(i) = self.index_of(&e.surface) else { continue };
            let (ox, oy) = self.surfaces[i].origin;
            let (x, y) = (ox + e.position.0, oy + e.position.1);
            let button = |b: u32| match b {
                0x111 => Button::Right,
                0x112 => Button::Middle,
                _ => Button::Left,
            };
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.pointer_serial = serial;
                    self.cursor = None;
                    self.feed(Input::Move { x, y });
                }
                PointerEventKind::Leave { .. } => self.feed(Input::Leave),
                PointerEventKind::Motion { .. } => self.feed(Input::Move { x, y }),
                PointerEventKind::Press { button: b, .. } => self.feed(Input::Press { x, y, button: button(b) }),
                PointerEventKind::Release { button: b, .. } => self.feed(Input::Release { x, y, button: button(b) }),
                PointerEventKind::Axis { vertical, .. } => {
                    let steps = if vertical.value120 != 0 {
                        vertical.value120 as f64 / 120.0
                    } else if vertical.discrete != 0 {
                        vertical.discrete as f64
                    } else {
                        vertical.absolute / 12.0
                    };
                    if steps != 0.0 {
                        self.feed(Input::Scroll { x, y, steps });
                    }
                }
            }
        }
    }
}

impl<S: Scene + 'static> OutputHandler for App<S> {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl<S: Scene + 'static> ShmHandler for App<S> {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl<S: Scene + 'static> ProvidesRegistryState for App<S> {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

/// Take a drag only if it carries a file list; otherwise show "no drop here".
fn negotiate(offer: &DragOffer) {
    let wanted = offer.with_mime_types(|m| m.iter().any(|t| t == URI_LIST));
    offer.accept_mime_type(offer.serial, wanted.then(|| URI_LIST.to_string()));
    let actions = if wanted { DndAction::Copy } else { DndAction::empty() };
    offer.set_actions(actions, actions);
}

impl<S: Scene + 'static> DataDeviceHandler for App<S> {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, dev: &wl_data_device::WlDataDevice, _: f64, _: f64, _: &wl_surface::WlSurface) {
        if let Some(offer) = dev.data::<DataDeviceData>().and_then(DataDeviceData::drag_offer) {
            negotiate(&offer);
        }
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, dev: &wl_data_device::WlDataDevice, _: f64, _: f64) {
        if let Some(offer) = dev.data::<DataDeviceData>().and_then(DataDeviceData::drag_offer) {
            negotiate(&offer);
        }
    }
    /// Clipboard is handled elsewhere (wl-clipboard-rs).
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_data_device::WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, dev: &wl_data_device::WlDataDevice) {
        let Some(offer) = dev.data::<DataDeviceData>().and_then(DataDeviceData::drag_offer) else { return };
        let wanted = offer.with_mime_types(|m| m.iter().any(|t| t == URI_LIST));
        // `finish` is a protocol error on v3 offers whose action was not chosen.
        let settled = offer.inner().version() < 3 || !offer.selected_action.is_empty();
        if !wanted || !settled {
            offer.destroy();
            return;
        }
        if let Ok(mut pipe) = offer.receive(URI_LIST.to_string()) {
            // The source writes only after the request is flushed (the main
            // loop does that), so read off-thread rather than block here.
            let tx = self.dropped_tx.clone();
            std::thread::spawn(move || {
                let mut text = String::new();
                // A file list is tiny; the cap guards against a hostile source.
                if pipe.by_ref().take(1 << 20).read_to_string(&mut text).is_ok() {
                    let _ = tx.send(crate::import::uri_paths(&text));
                }
            });
        }
        offer.finish();
        offer.destroy();
    }
}

impl<S: Scene + 'static> DataOfferHandler for App<S> {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}

delegate_registry!(@<S: Scene + 'static> App<S>);
smithay_client_toolkit::delegate_dispatch2!(@<S: Scene + 'static> App<S>);
