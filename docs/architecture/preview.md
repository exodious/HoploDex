# Document preview

_Part of the [architecture docs](../architecture.md)._

`services/preview/` (feature 007) shows a document without writing it to disk.

`Preview` lives in `OpenDatabase`, so closing or locking the database closes the
preview.

The `hdpreview` protocol (`protocol_handler.rs`) serves one document's bytes by
token to the web views, which have no file access. `main.rs` answers each
request off the main thread, and on macOS hands the answer to the main thread,
where WebKit stops a request: from another thread a stop can land between wry's
check that the request is live and its answer, and the exception WebKit raises
then aborts a `panic = "abort"` build.

A PDF is shown by the OS web view's own viewer in a child web view over the page
area (`surface/`, one file per OS plus `frame_script.js`; no network, no IPC
reach, no toolbar actions).

`availability.rs` holds `PdfAvailability` and the hold (`pdfPreviewHold` in
`machine.json`: set on macOS when the watch catches a copy of a document, it
keeps PDF preview off until the app is updated).

A TIFF is decoded in a confined child, `hoplodex --render-helper` (`helper.rs`;
the confinement and framing are `services/helper/`'s), and text in `text.rs`.
The child answers a page with raw pixels: `helper_handle.rs` checks them against
the request and encodes the PNG, so what reaches the web view is the app's own.

On Linux `sandbox_probe.rs` runs the app once with `--webkit-sandbox-probe` and
turns WebKit's sandbox on only where it works; only a container skips it, and a
Flatpak runs it (WebKit sandboxes there through `flatpak-spawn --sandbox`),
where `sandbox_probe::name_default_application` gives the process a default
`GApplication` with the app id whenever WebKit's sandbox is on, because the
Flatpak portal refuses the a11y bus name WebKit otherwise picks (tao's
`enableGTKAppId` is not used: a second HoploDex would hand over to the first and
exit).

`commands/preview.rs` holds `open_preview`, `set_preview_bounds`,
`focus_preview`, `render_preview_page` and `close_preview`.
`PreviewSurface.tsx` sends `set_preview_bounds` its page area in CSS pixels
with the page's `devicePixelRatio`; the command reads the main window's
`scale_factor`, and `SurfaceBounds::in_window` scales the area by their ratio,
the page zoom (an OS text size: GNOME's Large Text, Windows' Text size, or
the in-app zoom), to the logical pixels the surface is placed in (#381).
In a window under 30em tall the viewer scrolls (033 FR-008), which can take
the page area past the window's edge: `PreviewSurface` sends only the part
inside the window, again on every scroll, and hides the surface once none of
it is. A pinch (033 FR-011) magnifies the page and moves the visual viewport
over it, so the area is taken in `visualViewport`'s place and size, sent again
on its `resize` and `scroll`; WebKit puts the magnification in
`devicePixelRatio`, while WebView2 keeps it in `visualViewport.scale`, which
the page multiplies in, so the backend scales by one ratio either way.

Read `specs/007-document-preview/research.md` before changing any of it.
