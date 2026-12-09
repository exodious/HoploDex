//! `commands::documents`'s Tauri commands. The logic is
//! `hoplodex_core::commands::documents`, re-exported here.

use crate::app_dirs;
use crate::commands::CommandError;
use crate::commands::firearms::DeleteResult;
use crate::ipc::ScopedSession;
use crate::models::document_attachment::DocumentSummary;
use crate::models::record::DocumentOwner;
use crate::services::consent::Consent;
use crate::services::document_types::DocumentType;
use crate::services::machine_settings::MachineSettings;
use crate::services::preview::availability::PdfAvailabilityState;
use crate::services::sandbox::Reach;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub use hoplodex_core::commands::documents::*;

/// Folder under the app cache directory that holds the temporary copies
/// `open_document` hands to the OS. Cleared on exit and again at startup
/// (001 FR-035) so decrypted copies never outlive the session that made them.
pub const OPENED_DOCUMENTS_DIR: &str = "opened-documents";

/// Clears [`OPENED_DOCUMENTS_DIR`] under the app cache directory, and the
/// crash reports WebView2 left in the web views' data folders (#166), logging
/// (never failing on) anything that couldn't be deleted — the next startup
/// sweep retries it.
pub fn clear_opened_documents_cache(app: &AppHandle) {
    let Ok(cache_dir) = app_dirs::cache_dir(app) else {
        return;
    };
    for path in
        crate::services::crash_reports::sweep_web_view_reports(&app_dirs::web_view_dirs(&cache_dir))
    {
        log::warn!("could not delete a web view crash report in {}", crate::logging::place(&path));
    }
    let opened = cache_dir.join(OPENED_DOCUMENTS_DIR);
    if !ops::clear_opened_documents(&opened).is_empty() {
        log::warn!(
            "could not delete all opened-document copies in {}",
            crate::logging::place(&opened)
        );
    }
}

/// Reopens a document from its record (001 FR-010) in the OS default app for
/// its file type, via a temporary copy under [`OPENED_DOCUMENTS_DIR`], after
/// the native confirmation. There is no flag the web view could set to
/// confirm: the answer is the user's, in a dialog Rust shows.
#[tauri::command]
pub async fn open_document(
    id: i64,
    app: AppHandle,
    session: ScopedSession,
) -> Result<OpenedDocument, CommandError> {
    let dir = app_dirs::cache_dir(&app)
        .map_err(|e| CommandError::new("INTERNAL_ERROR", e.to_string()))?
        .join(OPENED_DOCUMENTS_DIR);
    // The dialog blocks until it is answered, so not on an async thread.
    tauri::async_runtime::spawn_blocking(move || {
        let machine = app.state::<MachineSettings>();
        let consent = app.state::<Arc<dyn Consent>>();
        let opener = app.state::<Arc<dyn Opener>>();
        ops::open_document(&session.session, session.id, &machine, &**consent, &**opener, &dir, id)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not open the document: {e}")))?
}

/// How the app's [`Opener`] hands a copy on, chosen once at startup from
/// `Reach::is_flatpak()` (011 research.md §8).
#[cfg(app_opener)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenerRoute {
    /// The platform's own launcher: `xdg-open` on Linux, `open` on macOS, the
    /// shell on Windows.
    XdgOpen,
    /// Inside a Flatpak: the OpenURI portal, which says whether an application
    /// took the file. No answer within `timeout` counts as opened.
    #[cfg(target_os = "linux")]
    Portal { timeout: std::time::Duration },
}

/// How long the portal route waits for an answer before it counts the document
/// as opened (a chooser may be waiting on the user).
#[cfg(all(target_os = "linux", app_opener))]
const PORTAL_ANSWER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The route this run hands a document on by: inside a Flatpak the OpenURI
/// portal, which says whether an application took it, and anywhere else the
/// platform's own launcher (011 research.md §8, 011 FR-008).
#[cfg(app_opener)]
pub fn opener_route(reach: &Reach) -> OpenerRoute {
    #[cfg(target_os = "linux")]
    if reach.is_flatpak() {
        return OpenerRoute::Portal { timeout: PORTAL_ANSWER_TIMEOUT };
    }
    #[cfg(not(target_os = "linux"))]
    let _ = reach;
    OpenerRoute::XdgOpen
}

/// The app's [`Opener`]: the platform's own launcher, or inside a Flatpak the
/// OpenURI portal, detached either way, so what it starts is not tied to
/// HoploDex's lifetime.
#[cfg(app_opener)]
pub struct AppOpener<R: tauri::Runtime = tauri::Wry> {
    // Where the platform has no launcher of its own to run (Windows).
    #[cfg_attr(unix, allow(dead_code))]
    app: tauri::AppHandle<R>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    route: OpenerRoute,
    /// The session-bus connection of the portal route, made at the first open.
    #[cfg(target_os = "linux")]
    portal_connection: std::sync::Mutex<Option<zbus::Connection>>,
}

#[cfg(app_opener)]
impl<R: tauri::Runtime> AppOpener<R> {
    pub fn new(app: tauri::AppHandle<R>, route: OpenerRoute) -> Self {
        Self {
            app,
            route,
            #[cfg(target_os = "linux")]
            portal_connection: std::sync::Mutex::new(None),
        }
    }

    /// The portal route: `None` when there is no session bus, which is the
    /// same answer as no portal on it.
    #[cfg(target_os = "linux")]
    fn portal(&self) -> Option<zbus::Connection> {
        let mut slot = self.portal_connection.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = zbus::block_on(zbus::Connection::session())
                .map_err(|err| log::warn!("no session bus for the OpenURI portal: {err}"))
                .ok();
        }
        slot.clone()
    }
}

/// The OpenURI portal's route (011 research.md §8; 011 data-model.md "The
/// portal opener"): `OpenFile` with a read-only descriptor for `copy` and
/// `writable: false`, then the request's `Response`, which is what says whether
/// an application took it. Blocks until the answer, `timeout` or the error, as
/// [`Opener::open`] does.
///
/// | answer | result |
/// |---|---|
/// | `Response` 0, or 1 (the user closed the portal's chooser) | `Ok(())` |
/// | `Response` 2 | `Err(NoApp)` |
/// | none within `timeout` (the chooser may be waiting on the user) | `Ok(())` |
/// | no portal on the bus, or the call refused | `Err(NoApp)` |
///
/// The portal may send `Response` before the call returns, so the request
/// object's path is known beforehand (from `handle_token`) and the signal is
/// subscribed to first.
#[cfg(target_os = "linux")]
pub fn portal_open(
    connection: &zbus::Connection,
    copy: &Path,
    timeout: std::time::Duration,
) -> Result<(), OpenFailure> {
    use std::collections::HashMap;
    use std::sync::mpsc;

    use zbus::blocking::{Connection as Blocking, MessageIterator, Proxy};
    use zbus::message::Type;
    use zbus::zvariant::{OwnedFd, OwnedValue, Value};
    use zbus::{MatchRule, Message};

    let file = std::fs::File::open(copy).map_err(|e| OpenFailure::Other(format!("{e}")))?;
    // The error's name only: the portal's message can name the file, which is
    // named after the document (logging.rs).
    let no_app = |what: &str, err: &zbus::Error| {
        log::warn!("the OpenURI portal: {what}: {}", crate::logging::portal_error(err));
        OpenFailure::NoApp
    };
    let bus = Blocking::from(connection.clone());
    let Some(name) = connection.unique_name() else {
        log::warn!("the OpenURI portal: no unique name: the connection has none");
        return Err(OpenFailure::NoApp);
    };
    let token = format!("hoplodex_{}", crate::db::random_hex(8).unwrap_or_default());
    let handle = format!(
        "/org/freedesktop/portal/desktop/request/{}/{token}",
        name.as_str().trim_start_matches(':').replace('.', "_")
    );

    // 1. Subscribe, so an answer sent before the call returns is not missed.
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .and_then(|rule| rule.member("Response"))
        .and_then(|rule| rule.path(handle.as_str()))
        .map(|rule| rule.build())
        .map_err(|err| no_app("the match rule", &err))?;
    let answers = MessageIterator::for_match_rule(rule, &bus, None)
        .map_err(|err| no_app("subscribing", &err))?;
    let (answered, answer) = mpsc::channel::<u32>();
    std::thread::spawn(move || {
        // Ends with the first answer, or when the connection does. The route
        // may have returned long before: the portal's chooser can wait on the
        // user, and the answer is then no one's to read.
        for message in answers.flatten() {
            let message: Message = message;
            if let Ok((code, _results)) =
                message.body().deserialize::<(u32, HashMap<String, OwnedValue>)>()
            {
                let _ = answered.send(code);
                return;
            }
        }
    });

    // 2. The call.
    let portal = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
    )
    .map_err(|err| no_app("no proxy", &err))?;
    let options: HashMap<&str, Value<'_>> = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("writable", Value::from(false)),
    ]);
    let fd = OwnedFd::from(std::os::fd::OwnedFd::from(file));
    portal.call_method("OpenFile", &("", fd, options)).map_err(|err| no_app("OpenFile", &err))?;

    // 3. The answer.
    let answered = answer.recv_timeout(timeout);
    log::debug!("portal: OpenFile answered {:?}", answered.as_ref().ok());
    match answered {
        Ok(2) => Err(OpenFailure::NoApp),
        Ok(_) | Err(_) => Ok(()),
    }
}

/// The OpenURI portal's `OpenURI` for a web address (#256): the portal hands
/// it to the host's default browser. A refusal is reported by the error's name.
#[cfg(target_os = "linux")]
pub fn portal_open_uri(connection: &zbus::Connection, url: &str) -> Result<(), OpenFailure> {
    use std::collections::HashMap;

    use zbus::blocking::{Connection as Blocking, Proxy};
    use zbus::zvariant::Value;

    let bus = Blocking::from(connection.clone());
    let portal = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
    )
    .map_err(|err| {
        log::debug!("portal: no OpenURI portal: {}", crate::logging::portal_error(&err));
        OpenFailure::NoApp
    })?;
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    portal.call_method("OpenURI", &("", url, options)).map_err(|err| {
        log::debug!("portal: OpenURI refused: {}", crate::logging::portal_error(&err));
        OpenFailure::NoApp
    })?;
    log::debug!("portal: OpenURI accepted");
    Ok(())
}

/// The OpenURI portal's `OpenDirectory` with a read-only descriptor for `file`,
/// which shows the folder it is in (013 research.md §10): the opener plugin's
/// own route for this can't reach the portal from inside a Flatpak. A refusal
/// is reported by the error's name only, since its message can name the file.
#[cfg(target_os = "linux")]
pub fn portal_open_directory(
    connection: &zbus::Connection,
    file: &Path,
) -> Result<(), OpenFailure> {
    use std::collections::HashMap;

    use zbus::blocking::{Connection as Blocking, Proxy};
    use zbus::zvariant::{OwnedFd, Value};

    log::debug!("portal: OpenDirectory");
    let opened =
        crate::services::scratch::open_no_follow(std::fs::OpenOptions::new().read(true), file)
            .map_err(|e| OpenFailure::Other(format!("{e}")))?;
    let bus = Blocking::from(connection.clone());
    let portal = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
    )
    .map_err(|err| {
        log::debug!("portal: no OpenURI portal: {}", crate::logging::portal_error(&err));
        OpenFailure::NoApp
    })?;
    let fd = OwnedFd::from(std::os::fd::OwnedFd::from(opened));
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    portal.call_method("OpenDirectory", &("", fd, options)).map_err(|err| {
        log::debug!("portal: OpenDirectory refused: {}", crate::logging::portal_error(&err));
        OpenFailure::NoApp
    })?;
    log::debug!("portal: OpenDirectory accepted");
    Ok(())
}

#[cfg(all(target_os = "linux", app_opener))]
impl<R: tauri::Runtime> AppOpener<R> {
    fn open_through_the_portal(
        &self,
        path: &Path,
        timeout: std::time::Duration,
    ) -> Result<(), OpenFailure> {
        match self.portal() {
            Some(connection) => portal_open(&connection, path, timeout),
            None => Err(OpenFailure::NoApp),
        }
    }
}

/// `xdg-open` (Linux) and `open` (macOS) say whether the OS knows a program
/// for the file by their exit status, within moments of being started; a
/// program that holds the launcher for longer is running, which is a yes.
/// The launcher gets its own process group, so nothing HoploDex does or
/// suffers reaches it, and a thread reaps it.
#[cfg(all(unix, app_opener))]
impl<R: tauri::Runtime> Opener for AppOpener<R> {
    /// The file manager, or the folder through the launcher where none answers
    /// (013 research.md §10); inside a Flatpak, the portal.
    fn reveal(&self, path: &Path) -> Result<(), OpenFailure> {
        #[cfg(target_os = "linux")]
        if let OpenerRoute::Portal { .. } = self.route {
            let Some(connection) = self.portal() else { return Err(OpenFailure::NoApp) };
            return portal_open_directory(&connection, path);
        }
        if tauri_plugin_opener::reveal_item_in_dir(path).is_ok() {
            return Ok(());
        }
        self.open(path.parent().unwrap_or(path))
    }

    /// Inside a Flatpak the portal's `OpenURI`; elsewhere the launcher, which
    /// takes an address as it takes a file.
    fn open_url(&self, url: &str) -> Result<(), OpenFailure> {
        #[cfg(target_os = "linux")]
        if let OpenerRoute::Portal { .. } = self.route {
            let Some(connection) = self.portal() else { return Err(OpenFailure::NoApp) };
            return portal_open_uri(&connection, url);
        }
        self.open(Path::new(url))
    }

    fn open(&self, path: &Path) -> Result<(), OpenFailure> {
        #[cfg(target_os = "linux")]
        if let OpenerRoute::Portal { timeout } = self.route {
            return self.open_through_the_portal(path, timeout);
        }
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        use std::sync::mpsc;
        use std::time::Duration;

        #[cfg(target_os = "macos")]
        const LAUNCHER: &str = "open";
        #[cfg(not(target_os = "macos"))]
        const LAUNCHER: &str = "xdg-open";
        /// `xdg-open`: 3 "a required tool could not be found", 4 "the action
        /// failed", which is what it says when nothing is set for the type.
        #[cfg(not(target_os = "macos"))]
        fn no_app(code: i32) -> bool {
            matches!(code, 3 | 4)
        }
        /// `open` exits non-zero when no application can open the file.
        #[cfg(target_os = "macos")]
        fn no_app(_code: i32) -> bool {
            true
        }

        let mut child = Command::new(LAUNCHER)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| OpenFailure::Other(format!("{LAUNCHER}: {e}")))?;
        let (finished, status) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = finished.send(child.wait());
        });
        match status.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(status)) if status.success() => Ok(()),
            Ok(Ok(status)) => match status.code() {
                Some(code) if no_app(code) => Err(OpenFailure::NoApp),
                _ => Err(OpenFailure::Other(format!("{LAUNCHER} failed ({status})"))),
            },
            Ok(Err(e)) => Err(OpenFailure::Other(format!("{LAUNCHER}: {e}"))),
            // Still running: the program it started is the user's now.
            Err(_) => Ok(()),
        }
    }
}

/// Whether Windows has a program registered to `open` files with this
/// extension (no dot), by `AssocQueryStringW` with `ASSOCF_INIT_IGNOREUNKNOWN`:
/// `HRESULT_FROM_WIN32(ERROR_NO_ASSOCIATION)` (0x80070483) means none. Any
/// other failure is not taken as "no app", so `ShellExecuteExW` decides.
#[cfg(windows)]
pub fn windows_has_app(extension: &str) -> bool {
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_COMMAND, AssocQueryStringW,
    };

    /// `HRESULT_FROM_WIN32(ERROR_NO_ASSOCIATION)`.
    const NO_ASSOCIATION: i32 = 0x8007_0483_u32 as i32;

    let key: Vec<u16> = format!(".{extension}").encode_utf16().chain(Some(0)).collect();
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let mut size: u32 = 0;
    // SAFETY: both strings are NUL-terminated and outlive the call; no output
    // buffer is passed, so `size` only receives the length needed.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_COMMAND,
            key.as_ptr(),
            verb.as_ptr(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    result != NO_ASSOCIATION
}

/// Windows: `ShellExecuteExW` through `tauri-plugin-opener`. `has_app` is
/// asked first (007 T091 rework, 2026-10-07): for a type with no program (`.docx`
/// without Office), `ShellExecuteExW` succeeds and shows "How do you want to
/// open this file?", with or without `SEE_MASK_FLAG_NO_UI`, so it can't say so
/// itself. Its error for a type with no program, `SE_ERR_NOASSOC` (31) or
/// `ERROR_NO_ASSOCIATION` (1155), is still mapped, as a fallback.
#[cfg(all(windows, app_opener))]
impl<R: tauri::Runtime> Opener for AppOpener<R> {
    fn has_app(&self, extension: &str) -> bool {
        windows_has_app(extension)
    }

    fn reveal(&self, path: &Path) -> Result<(), OpenFailure> {
        tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| OpenFailure::Other(e.to_string()))
    }

    fn open_url(&self, url: &str) -> Result<(), OpenFailure> {
        use tauri_plugin_opener::OpenerExt;

        self.app.opener().open_url(url, None::<&str>).map_err(|e| OpenFailure::Other(e.to_string()))
    }

    fn open(&self, path: &Path) -> Result<(), OpenFailure> {
        use tauri_plugin_opener::OpenerExt;

        self.app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| match &e {
            tauri_plugin_opener::Error::Io(io) if matches!(io.raw_os_error(), Some(31 | 1155)) => {
                OpenFailure::NoApp
            }
            _ => OpenFailure::Other(e.to_string()),
        })
    }
}

#[tauri::command]
pub async fn list_documents(
    owner: DocumentOwner,
    session: ScopedSession,
    pdf: State<'_, PdfAvailabilityState>,
) -> Result<Vec<DocumentSummary>, CommandError> {
    let pdf = pdf.get();
    session.read(|conn| {
        Ok(ops::list_documents(conn, owner)?
            .into_iter()
            .map(|document| DocumentSummary::new(document, &pdf))
            .collect())
    })
}

/// The document types, for the picker and the drop router.
#[tauri::command]
pub async fn list_document_types() -> Result<&'static [DocumentType], CommandError> {
    Ok(ops::list_document_types())
}

#[tauri::command]
pub async fn add_document(
    owner: DocumentOwner,
    file_bytes: Vec<u8>,
    original_filename: String,
    session: ScopedSession,
    pdf: State<'_, PdfAvailabilityState>,
) -> Result<DocumentSummary, CommandError> {
    let pdf = pdf.get();
    session.write(|conn| {
        ops::add_document(conn, owner, &file_bytes, &original_filename)
            .map(|document| DocumentSummary::new(document, &pdf))
    })
}

/// Attaches a document dropped onto the window, by the path the drop
/// delivered; only a file the user dropped (`ops::add_dropped_document`).
#[tauri::command]
pub async fn add_document_from_path(
    owner: DocumentOwner,
    path: String,
    session: ScopedSession,
    pdf: State<'_, PdfAvailabilityState>,
    reach: State<'_, Arc<Reach>>,
) -> Result<DocumentSummary, CommandError> {
    let pdf = pdf.get();
    ops::add_dropped_document(&session.session, session.id, owner, Path::new(&path), &reach)
        .map(|document| DocumentSummary::new(document, &pdf))
}

#[tauri::command]
pub async fn delete_document(
    id: i64,
    confirmed: bool,
    session: ScopedSession,
) -> Result<DeleteResult, CommandError> {
    // The preview of the document goes first: its bytes, helper and surface
    // must not outlive the document (007 contracts/tauri-commands.md
    // `delete_document`). Nothing is closed for a refused deletion.
    if confirmed {
        crate::commands::preview::ops::close_preview_of(&session.session, session.id, id)?;
    }
    session.write(|conn| ops::delete_document(conn, id, confirmed))
}

#[cfg(all(test, app_opener))]
mod tests {
    use std::path::Path;

    use super::*;

    // 011 FR-008, 011 US1-7: the route is chosen once from the reach.
    #[test]
    fn a_flatpak_hands_a_document_to_the_portal_and_an_unconfined_run_to_the_launcher() {
        use crate::services::sandbox::UserDirs;

        let home = Path::new("/home/someone");
        let flatpak =
            Reach::from_flatpak_info("[Context]\nfilesystems=home;\n", home, &UserDirs::default());
        assert!(flatpak.is_flatpak());
        assert_eq!(opener_route(&Reach::Unconfined), OpenerRoute::XdgOpen);
        #[cfg(target_os = "linux")]
        assert_eq!(
            opener_route(&flatpak),
            OpenerRoute::Portal { timeout: std::time::Duration::from_secs(5) }
        );
        // Only Linux has a Flatpak, and nowhere else is there a portal route.
        #[cfg(not(target_os = "linux"))]
        assert_eq!(opener_route(&flatpak), OpenerRoute::XdgOpen);
    }
}
