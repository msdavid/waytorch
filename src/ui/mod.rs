//! The interactive half: one Wayland front-end ([`app`]) that drives either
//! the region overlay or the editor window through the [`Scene`] trait.

pub mod app;
mod keyboard;
pub mod paint;
pub mod text;

pub use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape as Cursor;
pub use xkeysym::Keysym;

use tiny_skia::PixmapMut;

use crate::geom::Rect;

#[derive(Clone, Copy, Default, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Input in scene coordinates (logical pixels).
#[derive(Clone, Debug)]
pub enum Input {
    Move {
        x: f64,
        y: f64,
    },
    Press {
        x: f64,
        y: f64,
        button: Button,
    },
    Release {
        x: f64,
        y: f64,
        button: Button,
    },
    /// Positive `steps` scroll down / towards the user.
    Scroll {
        x: f64,
        y: f64,
        steps: f64,
    },
    Leave,
    Key {
        sym: Keysym,
        text: Option<String>,
    },
    /// Files dropped onto a surface (paths from a `text/uri-list` drag).
    Files(Vec<std::path::PathBuf>),
}

/// What a scene wants after handling input or a tick.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flow {
    Idle,
    /// Repaint the surfaces that overlap this scene rectangle.
    Damage(Rect),
    RedrawAll,
    Quit,
}

#[derive(Default)]
/// One surface's slice of the scene.
pub struct View {
    pub index: usize,
    /// Top-left of the surface in scene coordinates.
    pub origin: (f64, f64),
    /// Logical size of the surface.
    pub size: (f64, f64),
    /// Buffer pixels per logical pixel.
    pub scale: f64,
}

pub trait Scene {
    /// Paint the whole surface. `px` is `view.size * view.scale` pixels.
    fn draw(&mut self, px: &mut PixmapMut, view: &View);
    fn input(&mut self, ev: Input, mods: Mods) -> Flow;
    /// The pointer shape for where the mouse is, given the held modifiers.
    fn cursor(&self, mods: Mods) -> Cursor;
    /// The window was resized (editor only).
    fn resized(&mut self, _w: f64, _h: f64) {}
    /// Called about every 50 ms, for animations and timeouts.
    fn tick(&mut self) -> Flow {
        Flow::Idle
    }
}
