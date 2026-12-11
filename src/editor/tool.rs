//! What each tool is and does: name, key, default size, and the object it
//! starts. Everything per-tool lives here, in exhaustive matches, so a new
//! tool cannot be half-wired.

use super::doc::{Pt, Shape};
use crate::geom::Rect;
use crate::ui::Keysym;
use crate::ui::paint::Icon;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Select,
    Pencil,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Marker,
    Text,
    Counter,
    Bubble,
    Pixelate,
    Clone,
    Emoji,
    Crop,
}

impl Tool {
    /// Toolbar order; also the declaration order, so `self as usize` indexes it.
    pub const ALL: [Tool; 14] = [
        Tool::Select,
        Tool::Pencil,
        Tool::Line,
        Tool::Arrow,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Marker,
        Tool::Text,
        Tool::Counter,
        Tool::Bubble,
        Tool::Pixelate,
        Tool::Clone,
        Tool::Emoji,
        Tool::Crop,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// (icon, name, key)
    pub fn info(self) -> (Icon, &'static str, char) {
        match self {
            Tool::Select => (Icon::Select, "Select & move", 'V'),
            Tool::Pencil => (Icon::Pencil, "Pencil", 'P'),
            Tool::Line => (Icon::Line, "Line", 'L'),
            Tool::Arrow => (Icon::Arrow, "Arrow", 'A'),
            Tool::Rect => (Icon::Rect, "Rectangle", 'R'),
            Tool::Ellipse => (Icon::Ellipse, "Ellipse", 'E'),
            Tool::Marker => (Icon::Marker, "Highlighter", 'M'),
            Tool::Text => (Icon::Text, "Text", 'T'),
            Tool::Counter => (Icon::Counter, "Numbered step", 'N'),
            Tool::Bubble => (Icon::Bubble, "Speech bubble", 'S'),
            Tool::Pixelate => (Icon::Pixelate, "Pixelate", 'B'),
            Tool::Clone => (Icon::Clone, "Clone region", 'K'),
            Tool::Emoji => (Icon::Emoji, "Emoji", 'J'),
            Tool::Crop => (Icon::Crop, "Crop", 'C'),
        }
    }

    pub fn from_key(sym: Keysym) -> Option<Tool> {
        let c = sym.key_char()?.to_ascii_uppercase();
        Tool::ALL.into_iter().find(|t| t.info().2 == c)
    }

    /// Default size in logical pixels: stroke width, font size, or radius.
    pub fn default_size(self) -> f64 {
        match self {
            Tool::Marker => 18.0,
            Tool::Text => 24.0,
            Tool::Bubble => 20.0,
            Tool::Counter => 14.0,
            Tool::Pixelate => 12.0,
            // A clone's border: none until the user asks for one.
            Tool::Clone => 0.0,
            // The edge of an emoji placed with a click.
            Tool::Emoji => 48.0,
            Tool::Select | Tool::Pencil | Tool::Line | Tool::Arrow | Tool::Rect | Tool::Ellipse | Tool::Crop => 4.0,
        }
    }

    /// The smallest size: a border can go away, a stroke cannot.
    pub fn min_size(self) -> f64 {
        if self == Tool::Clone { 0.0 } else { 1.0 }
    }

    pub fn has_size(self) -> bool {
        match self {
            // An emoji is sized by its handles; for a clone or picture the size is its border.
            Tool::Select | Tool::Emoji | Tool::Crop => false,
            Tool::Pencil | Tool::Line | Tool::Arrow | Tool::Rect | Tool::Ellipse | Tool::Marker | Tool::Text | Tool::Bubble | Tool::Counter | Tool::Pixelate | Tool::Clone => true,
        }
    }

    /// What else the tool does, for the hint above the toolbar.
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => "Click a mark to pick it  ·  Ctrl+click: the mark below  ·  Ctrl+scroll: zoom  ·  Alt+drag: pan  ·  1–8: colour",
            Tool::Pencil => "Drag to draw  ·  Shift: a straight stroke  ·  Scroll: width",
            Tool::Line => "Drag to draw  ·  Shift: 45° steps  ·  Scroll: width",
            Tool::Arrow => "Drag to draw  ·  Shift: 45° steps  ·  Scroll: width  ·  Bar at right: the kind of arrow",
            Tool::Rect => "Drag to draw  ·  Shift: a square  ·  F: filled  ·  Scroll: line width",
            Tool::Ellipse => "Drag to draw  ·  Shift: a circle  ·  F: filled  ·  Scroll: line width",
            Tool::Marker => "Drag to highlight  ·  Shift: a straight stroke  ·  Scroll: width",
            Tool::Text => "Click to type  ·  Click a text to edit it  ·  Scroll: size  ·  Bar at right: font and blending in",
            Tool::Counter => "Click to place a step  ·  Drag to aim its tail  ·  Drag a tail's dot to turn it  ·  Scroll: size",
            Tool::Bubble => "Click to type in a bubble  ·  Drag a tail's dot to point it  ·  Scroll: size",
            Tool::Pixelate => "Drag over what to hide  ·  Shift: a square  ·  Scroll: block size",
            Tool::Clone => "Drag an area to copy it  ·  Shift: a square  ·  Then drag the copy into place  ·  Scroll: border",
            Tool::Emoji => "Click to place  ·  Drag to size  ·  J: choose another",
            Tool::Crop => "Drag to crop  ·  Drag past the edge to grow the canvas  ·  Enter or another tool: apply  ·  Esc: clear the crop",
        }
    }

    /// Whether this tool types text.
    pub fn is_text(self) -> bool {
        matches!(self, Tool::Text | Tool::Bubble)
    }

    /// Whether every object this tool makes shows its handles (its tail)
    /// while the tool is in hand, not just the selected one.
    pub fn shows_all_handles(self) -> bool {
        matches!(self, Tool::Counter | Tool::Bubble)
    }

    /// Whether the fill toggle applies to what this tool draws.
    pub fn has_fill(self) -> bool {
        matches!(self, Tool::Rect | Tool::Ellipse)
    }

    /// The tool that draws this kind of object (for its size setting).
    pub fn for_shape(s: &Shape) -> Tool {
        match s {
            Shape::Pencil(_) => Tool::Pencil,
            Shape::Marker(_) => Tool::Marker,
            Shape::Line(..) => Tool::Line,
            Shape::Arrow { .. } => Tool::Arrow,
            Shape::Rect { .. } => Tool::Rect,
            Shape::Ellipse { .. } => Tool::Ellipse,
            Shape::Text { bubble: None, .. } => Tool::Text,
            Shape::Text { bubble: Some(_), .. } => Tool::Bubble,
            Shape::Counter { .. } => Tool::Counter,
            Shape::Pixelate(_) => Tool::Pixelate,
            Shape::Image { .. } => Tool::Clone,
            Shape::Emoji { .. } => Tool::Emoji,
        }
    }

    /// What a press at `p` starts: a shape that dragging then shapes. None
    /// for tools that do not draw by dragging (select, text, crop, clone).
    pub fn start_shape(self, p: Pt, filled: bool, next_counter: u32, emoji: usize, arrow: crate::config::ArrowKind) -> Option<Shape> {
        let empty = Rect::new(p.0, p.1, 0.0, 0.0);
        Some(match self {
            Tool::Pencil => Shape::Pencil(vec![p]),
            Tool::Marker => Shape::Marker(vec![p]),
            Tool::Line => Shape::Line(p, p),
            Tool::Arrow => Shape::Arrow { a: p, b: p, kind: arrow, bend: 0.2 },
            Tool::Rect => Shape::Rect { r: empty, filled },
            Tool::Ellipse => Shape::Ellipse { r: empty, filled },
            Tool::Counter => Shape::Counter { c: p, n: next_counter, tail: None },
            Tool::Pixelate => Shape::Pixelate(empty),
            Tool::Emoji => Shape::Emoji { r: empty, index: emoji },
            Tool::Select | Tool::Text | Tool::Bubble | Tool::Crop | Tool::Clone => return None,
        })
    }

    /// What a click (press without dragging) does with this tool.
    pub fn on_click(self) -> Click {
        match self {
            // A numbered step goes exactly where you click, even on a mark.
            Tool::Counter | Tool::Emoji => Click::Place,
            // Pencil and highlighter leave a dot.
            Tool::Pencil | Tool::Marker => Click::PlaceUnlessOnObject,
            Tool::Select | Tool::Line | Tool::Arrow | Tool::Rect | Tool::Ellipse | Tool::Text | Tool::Bubble | Tool::Pixelate | Tool::Clone | Tool::Crop => Click::Nothing,
        }
    }
}

/// See [`Tool::on_click`]. Whenever a click does not place, clicking an
/// object selects it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    Place,
    PlaceUnlessOnObject,
    Nothing,
}
