//! Document preview (007 research.md §20): the `hdpreview`
//! protocol, the PDF surface, the TIFF render helper, text, and the
//! availability rules that decide which of them a document gets.
//!
//! This file holds what the session keeps of an open preview ([`Preview`]
//! and [`PreviewContent`], 007 data-model.md "Preview"), and the traits the
//! preview commands reach the web view through ([`PreviewSurface`],
//! [`SurfaceFactory`]), so the session's tests run with a recorder where the
//! app has a child web view.

pub mod availability;
pub mod helper;
pub mod helper_handle;
pub mod helper_protocol;
pub mod protocol_handler;
#[cfg(target_os = "linux")]
pub mod sandbox_probe;
pub mod surface;
pub mod text;
pub mod tiff;
pub mod tripwire;

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub use helper_handle::{HelperError, HelperHandle, HelperLimits, HelperShared};
use surface::Rect;

/// A TIFF page's size in points (1/72 in), at the page's own DPI (200 when
/// it has none).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PageSize {
    pub width: f64,
    pub height: f64,
}

/// The PDF surface's place in the window: as the frontend sends it, in the
/// page's CSS pixels from the window's content area, and once
/// [`SurfaceBounds::in_window`] has scaled it, in the window's logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl SurfaceBounds {
    /// Finite, not negative, and at least 1 px each way.
    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.width, self.height].iter().all(|v| v.is_finite())
            && self.x >= 0.0
            && self.y >= 0.0
            && self.width >= 1.0
            && self.height >= 1.0
    }

    /// These bounds, sent in the page's CSS pixels, in the window's logical
    /// pixels, where the surface is placed. One CSS pixel is
    /// `device_pixel_ratio / scale_factor` logical pixels: 1, except under a
    /// page zoom, which GNOME's Large Text and Windows' Text size both are
    /// (#381). `None` unless that ratio is finite and positive and both
    /// rectangles are valid.
    pub fn in_window(self, device_pixel_ratio: f64, scale_factor: f64) -> Option<Self> {
        let zoom = device_pixel_ratio / scale_factor;
        if !(zoom.is_finite() && zoom > 0.0) || !self.is_valid() {
            return None;
        }
        let placed = Self {
            x: self.x * zoom,
            y: self.y * zoom,
            width: self.width * zoom,
            height: self.height * zoom,
        };
        placed.is_valid().then_some(placed)
    }
}

impl From<SurfaceBounds> for Rect {
    fn from(b: SurfaceBounds) -> Self {
        Rect { x: b.x, y: b.y, width: b.width, height: b.height }
    }
}

/// Why Rust closed the PDF surface (`preview:pdf-ended`, 007 contracts/tauri-commands.md
/// "Shapes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PdfEndReason {
    /// macOS: a copy was written and deleted; PDF preview is off on this
    /// computer until HoploDex is updated (007 FR-003a).
    CopyCaught,
    /// The web view has no PDF viewer: it turned the PDF into a download.
    NoViewer,
    /// The surface couldn't be set up safely, or PDF.js's hook didn't run.
    Failed,
}

/// What `open_preview` answers (007 contracts/tauri-commands.md "Shapes").
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum PreviewInfo {
    /// The surface shows it; wait for `preview:pdf-ready`.
    Pdf {
        preview_id: u64,
        document_id: i64,
    },
    Tiff {
        preview_id: u64,
        document_id: i64,
        pages: Vec<PageSize>,
    },
    Text {
        preview_id: u64,
        document_id: i64,
        text: String,
    },
}

/// The PDF surface, a child web view of the main window, as the preview
/// commands use it (007 research.md §20). The app's implementation wraps the
/// `tauri::Webview`; session tests use a recorder. `close` is also what its
/// `Drop` does.
pub trait PreviewSurface: Send + Sync {
    /// Shows another document.
    fn navigate(&self, url: &str);
    /// Moves and sizes the surface and shows or hides it.
    fn set_bounds(&self, rect: Rect, visible: bool);
    /// Gives it the keyboard focus.
    fn focus(&self);
    fn close(&self);
}

/// What a new surface is built on.
#[derive(Debug, Clone)]
pub struct SurfaceSpec {
    /// The first document's URL, the only one it may show.
    pub url: String,
    /// The fresh 128-bit secret written into the frame script
    /// (`GET /hooked/<secret>`, 007 research.md §8).
    pub secret: String,
    /// Where it is, until the frontend says otherwise.
    pub bounds: SurfaceBounds,
}

/// Builds surfaces: the app's builds the child web view, the tests' record.
pub trait SurfaceFactory: Send + Sync {
    fn build(&self, spec: SurfaceSpec) -> Result<Arc<dyn PreviewSurface>, String>;
}

/// The one open preview of an open database. Gone with it at lock, close,
/// switch, sleep, shutdown or quit (007 research.md §20).
pub struct Preview {
    /// Counts up through the session, so a request for a replaced preview is
    /// told so.
    pub id: u64,
    pub document_id: i64,
    pub content: PreviewContent,
}

/// A preview whose helper is still loading the document, kept apart from
/// [`Preview`] so that `close_preview` and the next `open_preview` can end it
/// while the load runs without the session's lock (007 research.md §11, §20).
pub struct PreviewLoading {
    pub id: u64,
    /// Never reused, so a load that outlives its database can't install
    /// itself into the next one (whose ids start again).
    pub ticket: u64,
    pub document_id: i64,
    /// Set once the helper has started.
    pub helper: Option<Arc<HelperShared>>,
}

pub enum PreviewContent {
    Pdf {
        /// The URL's one-time path segment.
        token: [u8; 16],
        bytes: Zeroizing<Vec<u8>>,
        /// Shared with the viewer's next PDF; closed when the last holder
        /// goes.
        surface: Arc<dyn PreviewSurface>,
        /// The surface's secret (`SurfaceSpec::secret`), which the next PDF
        /// shown on the same surface inherits with it.
        secret: String,
        /// The surface has been given the document.
        served: bool,
        /// Linux: PDF.js's `webviewerloaded` hook reported (007 research.md §8).
        hooked: bool,
        /// Linux: how long the hook has from the document first being
        /// served; the protocol handler starts the timer then (007 research.md §8).
        hook_timeout: Duration,
    },
    Tiff {
        /// The helper process, killed and waited for when this is dropped. It
        /// keeps the document's bytes for a restart.
        helper: HelperHandle,
        pages: Vec<PageSize>,
    },
    /// Nothing is kept: the decoded text was returned by `open_preview`.
    Text,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SENT: SurfaceBounds = SurfaceBounds { x: 20.0, y: 40.0, width: 600.0, height: 400.0 };

    #[test]
    fn bounds_are_scaled_by_the_page_zoom_alone() {
        let at = |dpr, scale| SENT.in_window(dpr, scale).map(|b| (b.x, b.y, b.width, b.height));
        // No zoom, at any display scale: CSS px are logical px.
        assert_eq!(at(1.0, 1.0), Some((20.0, 40.0, 600.0, 400.0)));
        assert_eq!(at(1.25, 1.25), Some((20.0, 40.0, 600.0, 400.0)));
        assert_eq!(at(2.0, 2.0), Some((20.0, 40.0, 600.0, 400.0)));
        // GNOME's text scaling 1.5 or Windows' Text size 150%.
        assert_eq!(at(1.5, 1.0), Some((30.0, 60.0, 900.0, 600.0)));
        // Text size 150% on a 125% display.
        assert_eq!(at(1.875, 1.25), Some((30.0, 60.0, 900.0, 600.0)));
        // A text scaling under 1.
        assert_eq!(at(0.5, 1.0), Some((10.0, 20.0, 300.0, 200.0)));
    }

    #[test]
    fn a_ratio_that_is_not_a_positive_number_is_refused() {
        for (dpr, scale) in [
            (0.0, 1.0),
            (-1.5, 1.0),
            (1.0, 0.0),
            (1.0, -1.0),
            (f64::NAN, 1.0),
            (f64::INFINITY, 1.0),
            (1.0, f64::NAN),
        ] {
            assert_eq!(SENT.in_window(dpr, scale), None, "{dpr} / {scale}");
        }
    }

    #[test]
    fn bounds_must_be_valid_both_as_sent_and_once_scaled() {
        let invalid = SurfaceBounds { x: -1.0, ..SENT };
        assert_eq!(invalid.in_window(1.0, 1.0), None);
        // A pixel and a half wide, zoomed out to under one.
        let narrow = SurfaceBounds { width: 1.5, ..SENT };
        assert_eq!(narrow.in_window(0.5, 1.0), None);
        // So large that the zoom overflows.
        let huge = SurfaceBounds { width: f64::MAX, ..SENT };
        assert_eq!(huge.in_window(2.0, 1.0), None);
    }
}
