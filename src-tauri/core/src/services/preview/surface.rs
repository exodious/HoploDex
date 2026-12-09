//! What the backend knows of the PDF surface, which the desktop app draws as
//! a child web view of the main window.

/// The surface's label (007 research.md §4). No capability names it (007 research.md §5).
pub const LABEL: &str = "preview";

/// The surface's place in the main window, in logical pixels from the
/// window's top-left corner of its content area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
