//! `commands::preview`'s Tauri commands. The logic is
//! `hoplodex_core::commands::preview`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::services::preview::{
    PreviewInfo, PreviewSurface, SurfaceBounds, SurfaceFactory, SurfaceSpec,
    surface::{AppSurface, Hooks},
    tripwire,
};
use crate::session::Session;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime, State};

pub use hoplodex_core::commands::preview::*;

/// Builds the PDF surface as a child web view of the main window, with the
/// app's hooks: what the surface sees reaches the session through `ops`.
pub struct AppSurfaces<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> AppSurfaces<R> {
    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }

    /// The hooks of one surface. Each runs its work on a thread of its own:
    /// they are called from the main thread, which must not wait on the
    /// session, since the thread that holds it may be waiting for the main
    /// thread to build or close a web view.
    fn hooks(&self) -> Arc<Hooks> {
        fn off_thread(name: &str, work: impl FnOnce() + Send + 'static) {
            if let Err(err) = std::thread::Builder::new().name(name.into()).spawn(work) {
                log::error!("could not start {name}: {err}");
            }
        }
        let shared = |app: &AppHandle<R>| app.state::<Session>().shared();
        let (a, b, c, d, e) = (
            self.app.clone(),
            self.app.clone(),
            self.app.clone(),
            self.app.clone(),
            self.app.clone(),
        );
        Hooks::new(
            Box::new(move || {
                let session = shared(&a);
                let app = a.clone();
                off_thread("preview-escape", move || {
                    give_focus_back(&app);
                    ops::surface_key(&session, "preview:escape");
                });
            }),
            Box::new(move || {
                let session = shared(&b);
                let app = b.clone();
                off_thread("preview-focus-chrome", move || {
                    give_focus_back(&app);
                    ops::surface_key(&session, "preview:focus-chrome");
                });
            }),
            // The idle clock takes no lock of the session's database.
            Box::new(move || crate::session::idle::note_activity(&c.state::<Session>())),
            Box::new(move |reason| {
                let session = shared(&d);
                off_thread("preview-ended", move || ops::surface_ended(&session, reason));
            }),
            Box::new(move |url| {
                let (app, url) = (e.clone(), url.to_string());
                off_thread("preview-download", move || {
                    let env = app.state::<PreviewEnv>().inner().clone();
                    let _ = ops::surface_download(&app.state::<Session>().shared(), &env, &url);
                });
            }),
        )
    }
}

/// Escape and F6 pressed in the surface leave the keyboard focus with it, as
/// a web view of its own (the page's own `focus()` can't move it): the main
/// web view takes it back, so the keys that follow reach the viewer (found by
/// `document-preview.e2e.ts`, where → after F6 went to the PDF).
fn give_focus_back<R: Runtime>(app: &AppHandle<R>) {
    if let Some(main) = app.get_webview("main")
        && let Err(err) = main.set_focus()
    {
        log::warn!("could not give the focus back to the main web view: {err}");
    }
}

impl<R: Runtime> SurfaceFactory for AppSurfaces<R> {
    fn build(&self, spec: SurfaceSpec) -> Result<Arc<dyn PreviewSurface>, String> {
        let window = self.app.get_window("main").ok_or("the main window is gone")?;
        let tripwire = tripwire::shared().ok_or("the tripwire isn't bound")?;
        let proxy_url =
            format!("http://{}", tripwire.addr()).parse().map_err(|e| format!("{e}"))?;
        let data_directory =
            crate::app_dirs::preview_webview_data_dir(&self.app).map_err(|e| e.to_string())?;
        AppSurface::build(&window, spec, proxy_url, data_directory, self.hooks())
    }
}

/// Opens a document's preview in the viewer (PDF: on the surface; TIFF: the
/// pages' sizes; text: the text), replacing any open one.
#[tauri::command]
pub async fn open_preview(
    document_id: i64,
    session: ScopedSession,
    env: State<'_, PreviewEnv>,
) -> Result<PreviewInfo, CommandError> {
    let (session, session_id) = (session.session.shared(), session.id);
    let env = env.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ops::open_preview(&session, session_id, &env, document_id)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", e.to_string()))?
}

/// Closes the preview `previewId`; a stale id is ignored.
#[tauri::command]
pub async fn close_preview(preview_id: u64, session: ScopedSession) -> Result<(), CommandError> {
    ops::close_preview(&session.session, session.id, preview_id)
}

/// Moves and sizes the PDF surface over the viewer's page area and shows or
/// hides it; it stays hidden until `preview:pdf-ready`. The page sends its
/// `devicePixelRatio` with the bounds, so that a page zoom is allowed for.
#[tauri::command]
pub async fn set_preview_bounds(
    preview_id: u64,
    bounds: SurfaceBounds,
    device_pixel_ratio: f64,
    visible: bool,
    window: tauri::Window,
    session: ScopedSession,
) -> Result<(), CommandError> {
    let scale_factor =
        window.scale_factor().map_err(|e| CommandError::new("INTERNAL_ERROR", e.to_string()))?;
    ops::set_preview_bounds(
        &session.session,
        session.id,
        preview_id,
        bounds,
        device_pixel_ratio,
        scale_factor,
        visible,
    )
}

/// Gives the PDF surface the keyboard focus.
#[tauri::command]
pub async fn focus_preview(preview_id: u64, session: ScopedSession) -> Result<(), CommandError> {
    ops::focus_preview(&session.session, session.id, preview_id)
}

/// One TIFF page as PNG bytes, received by the viewer as an `ArrayBuffer`.
#[tauri::command]
pub async fn render_preview_page(
    preview_id: u64,
    page: u32,
    width_px: u32,
    session: ScopedSession,
) -> Result<tauri::ipc::Response, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        ops::render_preview_page(&session.session, session.id, preview_id, page, width_px)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", e.to_string()))?
    .map(tauri::ipc::Response::new)
}
