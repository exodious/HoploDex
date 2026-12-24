// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_menu;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hoplodex_lib::commands::appearance::{set_main_zoom, step_zoom};
use hoplodex_lib::commands::databases::PAGE_LISTENS;
#[cfg(not(app_opener))]
use hoplodex_lib::commands::documents::E2eOpener;
#[cfg(app_opener)]
use hoplodex_lib::commands::documents::{AppOpener, opener_route};
use hoplodex_lib::commands::documents::{
    OPENED_DOCUMENTS_DIR, Opener, clear_opened_documents_cache,
};
use hoplodex_lib::commands::preview::{AppSurfaces, PreviewEnv};
use hoplodex_lib::db;
use hoplodex_lib::drops;
use hoplodex_lib::hand_off::HandOff;
use hoplodex_lib::ipc::AppEvents;
use hoplodex_lib::models::appearance::Zoom;
#[cfg(unix)]
use hoplodex_lib::platform::core_dumps;
use hoplodex_lib::platform::{self, SystemEvent};
use hoplodex_lib::services::backups;
use hoplodex_lib::services::chooser::Chooser;
#[cfg(feature = "e2e")]
use hoplodex_lib::services::chooser::E2eChooser;
#[cfg(not(feature = "e2e"))]
use hoplodex_lib::services::chooser::NativeChooser;
use hoplodex_lib::services::consent::Consent;
#[cfg(not(feature = "e2e"))]
use hoplodex_lib::services::consent::DialogConsent;
#[cfg(feature = "e2e")]
use hoplodex_lib::services::consent::E2eConsent;
#[cfg(windows)]
use hoplodex_lib::services::crash_reports;
use hoplodex_lib::services::import_reader::reader as import_helper;
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::main_navigation;
#[cfg(feature = "e2e")]
use hoplodex_lib::services::passphrase_dialog;
use hoplodex_lib::services::passphrase_dialog::{NativeDialog, PassphraseDialog};
use hoplodex_lib::services::preview::availability::{PdfAvailabilityState, decide_at_startup};
#[cfg(target_os = "linux")]
use hoplodex_lib::services::preview::sandbox_probe;
use hoplodex_lib::services::preview::{helper as render_helper, protocol_handler, surface};
#[cfg(target_os = "linux")]
use hoplodex_lib::services::sandbox::FLATPAK_INFO;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::secure_delete::secure_delete_dir;
use hoplodex_lib::session::{Session, lifecycle};
use hoplodex_lib::window_controls;
use hoplodex_lib::{allocator, app_dirs};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Every process this executable runs (the app and both helpers) zeroes each
/// block it frees and, on Windows, never reaches Windows Error Reporting
/// through a failed allocation (`allocator.rs`).
#[global_allocator]
static ALLOCATOR: allocator::Wiping<std::alloc::System> = allocator::Wiping(std::alloc::System);

/// What the frontend is sent when the user closes the window or quits: it
/// asks about unsaved changes, then calls `quit_application` (003 research.md
/// §17).
const QUIT_REQUESTED: &str = "app:quit-requested";

/// The label of the main window, the only web view the frontend's events go to
/// (the PDF preview's child web view has no listener and gets none; 010 T072).
const MAIN_WINDOW: &str = "main";

/// The OS is shutting down or ending the application, so its exit request
/// is let through rather than asked about (003 research.md §17).
static OS_ENDING: AtomicBool = AtomicBool::new(false);

/// Asks the frontend to quit: the unsaved-changes question first, then
/// `quit_application` (003 research.md §17). Before the page listens nothing
/// would answer, and the app would never exit, so with nothing open, and so
/// nothing unsaved, it exits at once.
fn request_quit(app: &AppHandle) {
    if !PAGE_LISTENS.load(Ordering::SeqCst)
        && !app.try_state::<Session>().is_some_and(|session| session.is_open())
    {
        app.exit(0);
        return;
    }
    if let Err(err) = app.emit_to(MAIN_WINDOW, QUIT_REQUESTED, ()) {
        log::warn!("could not emit {QUIT_REQUESTED}: {err}");
    }
}

/// The OS ends the application (003 FR-039): the open database closes at once,
/// keeping unsaved input as pending changes before the key is cleared and
/// decrypted document copies are deleted, with no backup. Safe to run twice
/// at once (the second waits for the first's close).
fn close_for_the_os(app: &AppHandle) {
    OS_ENDING.store(true, Ordering::SeqCst);
    // The session's close ends the preview first (the PDF surface is closed
    // and the helper killed), then the copies the PDF viewer left on macOS
    // are swept (007 FR-003a, research.md §7).
    lifecycle::will_shut_down(&app.state::<Session>(), &app.state::<MachineSettings>());
    app.state::<MachineSettings>().sweep_hold_leftovers();
}

/// [`close_for_the_os`], then the app exits.
fn end_for_the_os(app: &AppHandle) {
    close_for_the_os(app);
    app.exit(0);
}

/// A session shutdown (SIGTERM, SIGHUP) or Ctrl+C asks the app to exit. Left
/// alone the process would just die, skipping the exit handler below, so route
/// them through the OS-ending path: pending changes are kept, and decrypted
/// document copies must not outlive the session (001 FR-035; 003 FR-039).
#[cfg(unix)]
fn exit_on_termination_signals(app: tauri::AppHandle) {
    use tokio::signal::unix::{SignalKind, signal};

    tauri::async_runtime::spawn(async move {
        let (Ok(mut terminate), Ok(mut hangup), Ok(mut interrupt)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
            signal(SignalKind::interrupt()),
        ) else {
            return;
        };
        tokio::select! {
            _ = terminate.recv() => {}
            _ = hangup.recv() => {}
            _ = interrupt.recv() => {}
        }
        // The close waits on other threads, so it runs off the runtime, on a
        // thread of its own.
        let spawned =
            thread::Builder::new().name("termination".into()).spawn(move || end_for_the_os(&app));
        if let Err(err) = spawned {
            log::error!("could not close for the termination signal: {err}");
        }
    });
}

/// Ends each web view's web process with SIGKILL as the app exits, before the
/// app itself does (#166). Left alone, a web process notices the app is gone
/// and runs its exit handlers, and on WebKitGTK before 2.54.1 (WebKit bug
/// 305909) one of its threads then writes into the EGL display Mesa's exit
/// handler has freed: it corrupts its heap and aborts, or crashes. Runs on
/// the main thread, so `with_webview` runs at once, while the web views are
/// still there.
#[cfg(target_os = "linux")]
fn end_web_processes(app: &AppHandle) {
    use webkit2gtk::WebViewExt;

    for (label, webview) in app.webviews() {
        if let Err(err) = webview.with_webview(|platform| platform.inner().terminate_web_process())
        {
            log::warn!("could not end the web process of web view {label}: {err}");
        }
    }
}

/// Brings the main window to the front when HoploDex is started again
/// (#231), restoring it if it was minimized. A second instance's arguments
/// are ignored.
///
/// `get_window`, since `get_webview_window` finds nothing while the PDF
/// preview's child web view is in the window.
fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    for result in [window.unminimize(), window.show(), window.set_focus()] {
        if let Err(err) = result {
            log::warn!("could not bring the window to the front: {err}");
        }
    }
}

/// Hands the OS's notices to the session (003 research.md §14).
fn handle_system_events(app: AppHandle, events: mpsc::Receiver<SystemEvent>) {
    let spawned = thread::Builder::new().name("system-events".into()).spawn(move || {
        for event in events {
            let session = app.state::<Session>();
            let machine = app.state::<MachineSettings>();
            match event {
                // The OS waits for `ack` to be dropped, once the lock is done.
                SystemEvent::WillSleep { ack } => {
                    lifecycle::will_sleep(&session, &machine);
                    drop(ack);
                }
                SystemEvent::Woke => lifecycle::finish_on_wake(&session, &machine),
                // Its lock makes a backup, which can take a while. Closing a
                // laptop's lid locks the screen and then sleeps it, and that
                // sleep must reach the close under way to finish it at once
                // (003 research.md §14), so the lock runs on its own thread.
                SystemEvent::ScreenLocked => {
                    let app = app.clone();
                    let spawned =
                        thread::Builder::new().name("screen-lock".into()).spawn(move || {
                            let session = app.state::<Session>();
                            lifecycle::screen_locked(&session, &app.state::<MachineSettings>());
                        });
                    if let Err(err) = spawned {
                        log::error!("could not lock for the screen lock: {err}");
                    }
                }
                SystemEvent::ScreenUnlocked => {}
                SystemEvent::WillShutDown { ack } => {
                    end_for_the_os(&app);
                    drop(ack);
                }
            }
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start handling system events: {err}");
    }
}

/// The idle lock's 1 s tick (003 research.md §15).
fn tick_idle_clock(app: AppHandle) {
    let spawned = thread::Builder::new().name("idle-clock".into()).spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            lifecycle::idle_tick(&app.state::<Session>(), &app.state::<MachineSettings>());
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the idle clock: {err}");
    }
}

/// The linked copies' 1 s tick: the quiet stretch after a save and the
/// exchange folder's listing (042 FR-004). Apart from the idle clock,
/// since a cycle reads and writes files.
fn tick_exchange_clock(app: AppHandle) {
    let spawned = thread::Builder::new().name("exchange-clock".into()).spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            lifecycle::exchange_tick(&app.state::<Session>(), &app.state::<MachineSettings>());
        }
    });
    if let Err(err) = spawned {
        log::error!("could not start the exchange clock: {err}");
    }
}

/// What this run may reach on the filesystem (011 research.md §5): inside a
/// Flatpak, the grants `/.flatpak-info` lists; everywhere else, and on macOS
/// and Windows always, everything.
#[cfg(target_os = "linux")]
fn read_reach(app: &AppHandle) -> Reach {
    use hoplodex_lib::services::sandbox::{PortalHostPaths, UserDirs};
    use std::path::{Path, PathBuf};

    let info = Path::new(FLATPAK_INFO);
    // Outside a Flatpak nothing below is read, so a run in a sandbox of the
    // E2E harness never looks at the developer's own folders.
    if !info.exists() {
        return Reach::Unconfined;
    }
    let host_paths = Arc::new(PortalHostPaths::new());
    let Some(home) =
        app_dirs::home_dir(app).ok().or_else(|| std::env::var_os("HOME").map(PathBuf::from))
    else {
        log::error!("the home folder is unknown, so nothing is within reach");
        return Reach::flatpak(Vec::new(), Vec::new(), host_paths);
    };
    // `user-dirs.dirs` is in the config home (`XDG_CONFIG_HOME`; Flatpak points
    // it at the app's own folder and binds the host's file into it).
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let user_dirs = UserDirs::read(&config_home, &home);
    Reach::detect(info, &home, &user_dirs, host_paths)
}

#[cfg(not(target_os = "linux"))]
fn read_reach(_app: &AppHandle) -> Reach {
    Reach::Unconfined
}

#[cfg(all(target_os = "linux", not(feature = "e2e")))]
fn native_chooser(app: &AppHandle, reach: &Reach) -> Arc<dyn Chooser> {
    use hoplodex_lib::services::chooser::SandboxChooser;
    match reach.sandbox_folders() {
        Some(folders) => Arc::new(SandboxChooser::new(app.clone(), folders)),
        None => Arc::new(NativeChooser::new(app.clone())),
    }
}

#[cfg(all(not(target_os = "linux"), not(feature = "e2e")))]
fn native_chooser(app: &AppHandle, _reach: &Reach) -> Arc<dyn Chooser> {
    Arc::new(NativeChooser::new(app.clone()))
}

/// Tauri panics with a failed `setup`'s error, and a release build's panic gives
/// only its location (013 FR-027), so the reason is logged first.
fn saying_why_it_failed(
    setup: impl FnOnce(&mut tauri::App) -> Result<(), Box<dyn std::error::Error>> + Send + 'static,
) -> impl FnOnce(&mut tauri::App) -> Result<(), Box<dyn std::error::Error>> + Send + 'static {
    move |app| setup(app).inspect_err(|err| hoplodex_lib::logging::startup_failed(err))
}

fn main() {
    // A crash ends the process without a core, before anything else, so the
    // helpers and the sandbox probe below are covered too (#166).
    #[cfg(target_os = "linux")]
    core_dumps::exit_on_fatal_signals();
    // The render helper, the import helper and the sandbox probe are this executable started
    // again (007 research.md §9, §11; 008 research.md §8): before any Tauri, keyring, session
    // or logging setup, so they have none of them, and they never return here.
    // A release build's panic says where, not what, since its message can quote a value
    // (013 FR-027). First, so the hooks below call this one rather than Rust's default.
    if !cfg!(debug_assertions) {
        hoplodex_lib::logging::panic_location_only();
    }
    // No Windows Error Reporting box, heap or snapshot, and a panic ends the
    // process at once rather than in abort's fail-fast, which Windows Error
    // Reporting would report to Microsoft (#166). First, so the helpers below
    // start with it too, and replace the panic hook with a silent one.
    #[cfg(windows)]
    {
        crash_reports::quiet_error_reporting();
        crash_reports::end_process_on_panic(true);
    }
    let args: Vec<String> =
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    #[cfg(target_os = "linux")]
    if args.first().map(String::as_str) == Some(sandbox_probe::ARGUMENT) {
        sandbox_probe::run_child_probe();
    }
    if args.first().map(String::as_str) == Some(render_helper::ARGUMENT) {
        render_helper::run(&args);
    }
    if args.first().map(String::as_str) == Some(import_helper::ARGUMENT) {
        import_helper::run(&args);
    }
    // The tests run the helpers above from a `test-kdf` build, but the app
    // itself must not start in one: a database it made would have the tests'
    // KDF (db/cipher.rs). db/cipher.rs and lib.rs already keep the feature out
    // of release, E2E and shipped builds; this covers `cargo run` and `tauri dev`.
    // `upgrade-test-steps` (which `test-kdf` turns on) compiles in forced
    // upgrade failures and test-only steps (009 research.md §14).
    if hoplodex_core::TEST_KDF_FEATURE || hoplodex_core::UPGRADE_TEST_STEPS_FEATURE {
        eprintln!(
            "HoploDex can't start in a build with the test-kdf feature or the upgrade-test-steps feature, which are for the tests only."
        );
        std::process::exit(1);
    }
    // The log goes to standard error from here on, and to its file once
    // `setup` can name the folder (the helpers above have neither: 013 FR-031).
    hoplodex_lib::logging::init();
    // Before this process starts any other.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    core_dumps::turn_off_core_dumps();
    // WebKit's sandbox, on only where a probe shows it works, and decided
    // here because the variable that turns it on must be set before the
    // first web context exists (007 research.md §9).
    #[cfg(target_os = "linux")]
    let webkit_sandbox = sandbox_probe::decide_and_apply();
    let builder = tauri::Builder::default();
    // One running instance (#231): a second start exits in this plugin's
    // setup, which runs before the app's `setup` below wipes the web views'
    // data folders, and brings the running window to the front instead. Only
    // in a shipped build: E2E workers, `tauri dev` and human testing each run
    // in a sandbox of their own, beside each other or the user's own HoploDex.
    // Not on macOS, which reuses the running app when it is opened again
    // (`RunEvent::Reopen` below). Only a release build has it, so
    // `scripts/single-instance-check.py` tests it there: CI runs it on the
    // Linux, Windows and Flatpak builds (#274).
    //
    // A second start can hand off while the first is still starting: it is
    // held until `setup` has the window ready (#410).
    let builder = builder.manage(HandOff::default());
    #[cfg(not(any(feature = "e2e", debug_assertions, target_os = "macos")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        if app.state::<HandOff>().arrived() {
            show_main_window(app);
        }
    }));
    // Inside the Flatpak, the web process the portal starts doesn't inherit
    // the app's core limit; each page load of either web view lowers it
    // (#166).
    #[cfg(target_os = "linux")]
    let builder = {
        let in_flatpak = std::path::Path::new(FLATPAK_INFO).exists();
        builder.on_page_load(move |_, _| core_dumps::turn_off_web_process_core_dumps(in_flatpak))
    };
    // The E2E suite's WebDriver server, on 127.0.0.1 at
    // `TAURI_WEBDRIVER_PORT` (#29). It has no authentication and runs any
    // script in the page, so it must never reach a shipped build.
    #[cfg(feature = "e2e")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    // The files the user drops onto the main window are the only ones
    // `add_photo_from_path` and `add_document_from_path` read (`drops`).
    let builder = drops::register(builder);
    let app = builder
        // The PDF surface's documents, from memory (007 research.md §4).
        .register_asynchronous_uri_scheme_protocol(
            protocol_handler::SCHEME,
            |context, request, responder| {
                let session = context.app_handle().state::<Session>().inner().clone();
                // Only the PDF surface's web view may ask (007 contracts/
                // tauri-commands.md "The `hdpreview` protocol").
                let webview_label = context.webview_label().to_owned();
                #[cfg(target_os = "macos")]
                let app = context.app_handle().clone();
                // The handler takes the session's lock, so not on the thread
                // the web view asks from.
                tauri::async_runtime::spawn_blocking(move || {
                    let response = protocol_handler::handle(&session, &webview_label, &request);
                    // macOS: answered on the main thread, where WebKit stops a
                    // request. From another thread a stop can land between
                    // wry's check that the request is live and its answer, and
                    // WebKit's exception then ("This task has already been
                    // stopped") aborts the app: wry's catch can't work with
                    // `panic = "abort"`. wry answers on the main thread itself
                    // on Linux and Windows.
                    #[cfg(target_os = "macos")]
                    let _ = app.run_on_main_thread(move || responder.respond(response));
                    #[cfg(not(target_os = "macos"))]
                    responder.respond(response);
                });
            },
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(saying_why_it_failed(move |app| {
            // A run the variable decides starts its file before anything here
            // can fail; any other waits for the saved choice below (013 US4-1).
            let log_folder = app_dirs::cache_dir(app.handle())
                .ok()
                .map(|cache| cache.join(hoplodex_lib::logging::file::FOLDER));
            let log_by_variable = hoplodex_lib::logging::start_for_variable(log_folder.clone());
            #[cfg(target_os = "linux")]
            {
                log::info!("{}", webkit_sandbox.describe());
                app.manage(webkit_sandbox);
            }
            // Backstop for a crash or forced kill: decrypted document copies
            // a previous session couldn't clean up on exit (001 FR-035).
            clear_opened_documents_cache(app.handle());
            #[cfg(unix)]
            exit_on_termination_signals(app.handle().clone());
            db::cipher::silence_cipher_log();
            // No database is open at startup: the user chooses one and gives
            // its passphrase (specs/003-database-protection-management).
            let opened_documents = app_dirs::cache_dir(app.handle())?.join(OPENED_DOCUMENTS_DIR);
            // What this run may reach: read once, and the one value the
            // commands and the session both ask (011 research.md §5).
            let reach = Arc::new(read_reach(app.handle()));
            log::info!("{}", reach.describe());
            app.manage(reach.clone());
            app.manage(
                Session::new(
                    Arc::new(AppEvents(app.handle().clone())),
                    Some(opened_documents),
                    reach.clone(),
                )
                .with_web_view_folders(app_dirs::web_view_dirs(
                    &app_dirs::cache_dir(app.handle())?,
                )),
            );
            // Saved passphrases (003 FR-017); the keyring itself is first asked
            // about when the chooser needs to know whether it is there.
            let machine = MachineSettings::load(&app_dirs::config_dir(app.handle())?)?
                .with_keyring(Keyring::for_reach(&reach));
            // The troubleshooting log's file, now that the saved choice is
            // known; earlier lines were held for it. A user of a build where it
            // is on by default is told, once (013 FR-020).
            let log_decided = log_by_variable.unwrap_or_else(|| {
                hoplodex_lib::logging::start(log_folder, machine.troubleshooting_log())
            });
            if log_decided.notice {
                machine.queue_troubleshooting_log_notice();
            }
            // Locking is now this computer's setting, once (043 FR-013).
            machine.queue_lock_moved_notice();
            // A backup a crash or forced quit cut short (003 research.md §7).
            backups::sweep_unfinished(&machine);
            // Copies of older backups a killed run left, read for a restore
            // (031 research.md §2).
            if let Ok(cache) = app_dirs::cache_dir(app.handle()) {
                hoplodex_lib::services::restore::source::sweep(
                    &cache.join(hoplodex_lib::services::restore::source::SCRATCH_DIR),
                );
            }
            // Copies the macOS PDF viewer left behind in a run that couldn't
            // delete them (007 FR-003a, research.md §17). A hold for another
            // version is cleared in `decide_at_startup` below.
            machine.sweep_hold_leftovers();
            // Helper profiles a crash or forced quit left, off this thread since
            // what's in them is a hostile helper's to choose (007 research.md §11).
            #[cfg(windows)]
            let _ = std::thread::Builder::new()
                .name("helper-profile-sweep".into())
                .spawn(hoplodex_lib::services::helper::job::sweep_profiles);
            // Whether PDFs are previewed on this computer in this run: this
            // version's hold, then the web view's check, before anything is
            // shown (007 research.md §7). The surface's browser data folder from
            // a previous run goes too (007 research.md §6).
            surface::clear_data_directory(&app_dirs::preview_webview_data_dir(app.handle())?);
            let availability = PdfAvailabilityState::new(decide_at_startup(&machine));
            app.manage(machine);
            app.manage(availability.clone());
            // The preview commands: the helper is this executable.
            app.manage(PreviewEnv::new(
                std::env::current_exe()?,
                Arc::new(AppSurfaces::new(app.handle().clone())),
                Arc::new(availability),
            ));
            // The native confirmation before a document goes to another app,
            // and the launcher that hands it on. An E2E build answers from
            // its environment and logs the hand-over instead (007 research.md
            // §16).
            //
            // The Flatpak check variant (`flatpak-check`) answers the dialog
            // the same way but keeps the real launcher, which inside a Flatpak
            // is the OpenURI portal (011 research.md §6, 011 T102).
            #[cfg(not(feature = "e2e"))]
            app.manage::<Arc<dyn Consent>>(Arc::new(DialogConsent::new(app.handle().clone())));
            #[cfg(feature = "e2e")]
            app.manage::<Arc<dyn Consent>>(Arc::new(E2eConsent));
            // The choosers for the import's files, the export's folder and the
            // databases' and backups' folders, whose answers only Rust sees
            // (code scanning alerts `paths/cwe-73` on `import_collection` and
            // `export_collection`). An E2E build answers from the spec's queue.
            // Inside a Flatpak, only where the Documents portal's grant is of use
            // (code scanning alert `flatpak/cwe-272` on `Reach::check_portal`).
            #[cfg(not(feature = "e2e"))]
            app.manage::<Arc<dyn Chooser>>(native_chooser(app.handle(), &reach));
            #[cfg(feature = "e2e")]
            app.manage::<Arc<dyn Chooser>>(Arc::new(E2eChooser));
            // WebDriver can't drop a file from the desktop, so the specs send
            // the page Tauri's drop event themselves; an E2E build hands the
            // paths they send to the recorder a real drop goes through
            // (`drops::record`). Only the event's source differs.
            #[cfg(feature = "e2e")]
            {
                use tauri::Listener;
                // The specs send those events (and the quit request) from the
                // page, which a shipped build's capability doesn't allow.
                app.add_capability(
                    tauri::ipc::CapabilityBuilder::new("e2e-emit")
                        .webview("main")
                        .permission("core:event:allow-emit"),
                )?;
                // No trackpad or touchscreen in the E2E runs: the specs ask
                // for a pinch, which the web view takes as a real one's
                // (033 FR-011).
                {
                    let handle = app.handle().clone();
                    app.listen_any("e2e-pinch", move |event| {
                        let Ok(scale) = serde_json::from_str::<f64>(event.payload()) else {
                            return;
                        };
                        if let Some(main) = handle.get_webview("main") {
                            hoplodex_lib::pinch::pinch(&main, scale);
                        }
                    });
                }
                let session = app.state::<Session>().inner().clone();
                app.listen_any("tauri://drag-drop", move |event| {
                    #[derive(serde::Deserialize)]
                    struct Dropped {
                        paths: Vec<std::path::PathBuf>,
                    }
                    if let Ok(dropped) = serde_json::from_str::<Dropped>(event.payload()) {
                        let drop = tauri::DragDropEvent::Drop {
                            paths: dropped.paths,
                            position: tauri::PhysicalPosition::new(0.0, 0.0),
                        };
                        drops::record(&session, drops::MAIN_WINDOW, &drop);
                    }
                });
            }
            // Passphrases are typed only in the OS's own dialog, never in the
            // page (amended 2026-11-04 to 003 FR-007). An E2E build answers from
            // the spec's queue, or shows the real dialog for the specs that type
            // into it with real input.
            #[cfg(not(feature = "e2e"))]
            app.manage::<Arc<dyn PassphraseDialog>>(Arc::new(NativeDialog::new(
                app.handle().clone(),
            )));
            #[cfg(feature = "e2e")]
            if passphrase_dialog::e2e::native_requested() {
                app.manage::<Arc<dyn PassphraseDialog>>(Arc::new(passphrase_dialog::e2e::Logged(
                    NativeDialog::new(app.handle().clone()),
                )));
            } else {
                app.manage::<Arc<dyn PassphraseDialog>>(Arc::new(
                    passphrase_dialog::e2e::E2eDialog,
                ));
            }
            #[cfg(app_opener)]
            app.manage::<Arc<dyn Opener>>(Arc::new(AppOpener::new(
                app.handle().clone(),
                opener_route(&reach),
            )));
            #[cfg(not(app_opener))]
            app.manage::<Arc<dyn Opener>>(Arc::new(E2eOpener));
            // Sleep, wake, screen lock and shutdown (003 FR-037, FR-038), and
            // the idle lock (003 FR-034).
            let (sender, events) = mpsc::channel();
            platform::spawn_listener(sender);
            // The session's end closes the database from the hidden window,
            // which needs the event loop to last until then (#349).
            #[cfg(windows)]
            platform::keep_session_end_from_loop();
            handle_system_events(app.handle().clone(), events);
            tick_idle_clock(app.handle().clone());
            tick_exchange_clock(app.handle().clone());
            // The main window is built here rather than from tauri.conf.json
            // so its web view gets a data folder of its own, apart from the
            // preview surface's (007 research.md §6). Same title and sizes as the
            // config gave it.
            //
            // It may navigate only to the app's own page, and never opens
            // another window (#73, 007 research.md §6): the CSP governs what the
            // page fetches, not where the window goes. The dev server's
            // origin counts only in a development run. On Windows a request
            // filter backs the navigation handler, which WebView2 may answer
            // only after the request has gone out (main_navigation).
            let dev_url = if tauri::is_dev() { app.config().build.dev_url.clone() } else { None };
            let origins = main_navigation::app_origins(cfg!(windows), dev_url.as_ref());
            #[cfg(windows)]
            let filter_origins = origins.clone();
            //
            // On Windows its WebView2 environment is HoploDex's own, which sends
            // no crash report to Microsoft (#166).
            let main_data_dir = app_dirs::main_webview_data_dir(app.handle())?;
            // Incognito, it keeps no web storage, cookies or cache on disk,
            // where a compromised page could leave record text outside the
            // encrypted database (code scanning alert
            // `plaintext-lifetime/cwe-922`). Its folder only keys its web
            // context on Linux and holds the browser process's own files on
            // Windows; what earlier versions kept there (web storage, and
            // WebView2's autofill, code scanning alert
            // `plaintext-lifetime/cwe-312`) is securely deleted at every start.
            if !secure_delete_dir(&main_data_dir).is_empty() {
                log::warn!("some of the main web view's earlier files couldn't be deleted");
            }
            // On macOS an earlier version's window used WebKit's persistent
            // default store and its caches, outside that folder (PR #230's
            // follow-up).
            #[cfg(target_os = "macos")]
            if let Ok(home) = app_dirs::home_dir(app.handle()) {
                let cache = app_dirs::cache_dir(app.handle())?;
                let identifier = &app.config().identifier;
                for folder in app_dirs::earlier_webkit_folders(&home, &cache, identifier) {
                    if !secure_delete_dir(&folder).is_empty() {
                        log::warn!("some of the earlier WebKit store's files couldn't be deleted");
                    }
                }
            }
            // The page's color mode and layout, from `machine.json`, before its
            // first script runs, so a chosen theme never flashes the other one.
            let appearance = serde_json::to_string(&app.state::<MachineSettings>().appearance())?;
            let main = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
                .incognito(true)
                .initialization_script(format!("window.__HOPLODEX_APPEARANCE__ = {appearance};"))
                .on_navigation(move |url| main_navigation::navigation_allowed(&origins, url))
                .on_new_window(|_, _| NewWindowResponse::Deny)
                // Never a download: the page shows blob URLs and never saves
                // one, and a download skips the navigation handler and consent
                // (code scanning alert `webview-config/cwe-1188`).
                .on_download(|_, _| false)
                // WebView2 saves what is typed into a form's fields, record
                // values included, unencrypted in the profile's `Web Data`
                // (code scanning alert `plaintext-lifetime/cwe-312`). The other
                // OSes' web views have no such store and ignore this.
                .general_autofill_enabled(false)
                .title("HoploDex")
                .inner_size(1200.0, 800.0)
                .min_inner_size(800.0, 600.0)
                // Windows: hidden until start-up is done (#410). Minimizing
                // the window while WebView2 is being created in it fails that
                // creation, and with it the start.
                .visible(!cfg!(windows));
            // No WebRTC (001 FR-021): on Linux WebKitGTK has it off already. Link
            // preconnect is off below on Linux, in the configuration on macOS.
            #[cfg(target_os = "macos")]
            let main = main.with_webview_configuration(main_navigation::web_view_configuration()?);
            #[cfg(windows)]
            let main = main.with_environment(crash_reports::web_view_environment(
                &main_data_dir,
                &crash_reports::main_browser_args(&crash_reports::main_proxy(), dev_url.as_ref()),
            )?);
            let _main = main.data_directory(main_data_dir).build()?;
            // The zoom this computer remembers, before the page's first paint
            // (033 FR-006, research.md §7).
            let zoom = app.state::<MachineSettings>().zoom();
            if zoom != Zoom::default() {
                set_main_zoom(app.handle(), zoom);
            }
            // No link preconnect (001 FR-021). On macOS it is off in the
            // configuration above; a WebKitGTK without the switch only warns.
            #[cfg(target_os = "linux")]
            if let Err(err) = _main.with_webview(|platform| {
                if let Err(why) = main_navigation::link_preconnect_off(&platform.inner()) {
                    log::warn!("link preconnect could not be turned off in the main window: {why}");
                }
            }) {
                log::warn!("link preconnect could not be turned off in the main window: {err}");
            }
            // A pinch is kept only where the zoom's reset can undo it (033 FR-011).
            if let Some(main) = app.get_webview("main") {
                hoplodex_lib::pinch::install(&main);
            }
            #[cfg(windows)]
            main_navigation::refuse_foreign_documents(&_main, filter_origins)?;
            // A drag that starts in the app is not a drop of the user's files
            // (`drops`). Without the refusal no drop is recorded, so the page
            // can't plant one; files are then attached with the button.
            if let Err(err) = drops::refuse_app_drags(&_main) {
                log::error!("drags from the app can't be refused, so no drop is recorded: {err}");
            }
            // The native half of the browser controls (008 FR-010 to FR-012,
            // 008 research.md §13): in release and E2E builds only, and a
            // failure leaves the web view's own menu rather than keeping
            // the app from starting.
            if let Err(err) = window_controls::apply(&_main, false) {
                log::error!("the native browser controls could not be installed: {err}");
            }
            // The macOS application menu, with its About item opening
            // HoploDex's own About screen (010 research.md §11). Linux and
            // Windows set no menu. A failure leaves Tauri's default menu.
            #[cfg(target_os = "macos")]
            match app_menu::build(app.handle()) {
                Ok(menu) => {
                    if let Err(err) = app.set_menu(menu) {
                        log::error!("the application menu could not be set: {err}");
                    }
                }
                Err(err) => log::error!("the application menu could not be built: {err}"),
            }
            #[cfg(windows)]
            _main.show()?;
            if app.state::<HandOff>().ready() {
                show_main_window(app.handle());
            }
            if cfg!(windows)
                && let Some(main) = app.get_webview("main")
                && let Err(err) = main.set_focus()
            {
                log::warn!("could not give the main web view the keyboard focus: {err}");
            }
            Ok(())
        }))
        .on_menu_event(|app, event| {
            // About and the zoom items are the app's own; the predefined items
            // act by themselves (010 contracts/tauri-commands.md, 033
            // contracts/tauri-commands.md).
            let id = event.id().as_ref();
            if let Some(step) = app_menu::zoom_step(id) {
                step_zoom(app, &app.state::<MachineSettings>(), step);
            } else if let Some(name) = app_menu::requested_event(id)
                && let Err(err) = app.emit_to(MAIN_WINDOW, name, ())
            {
                log::warn!("could not emit {name}: {err}");
            }
        })
        .on_window_event(|window, event| {
            // Closing the window is a request: unsaved changes are asked
            // about first, and the database is closed normally.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                request_quit(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            hoplodex_lib::commands::databases::get_chooser_state,
            hoplodex_lib::commands::databases::create_database,
            hoplodex_lib::commands::databases::open_database,
            hoplodex_lib::commands::databases::upgrade_database,
            hoplodex_lib::commands::databases::cancel_upgrade,
            hoplodex_lib::commands::databases::close_database,
            hoplodex_lib::commands::databases::quit_application,
            hoplodex_lib::commands::databases::quit_listener_ready,
            hoplodex_lib::commands::databases::remove_recent_database,
            hoplodex_lib::commands::databases::locate_database,
            hoplodex_lib::commands::databases::get_database_status,
            hoplodex_lib::commands::databases::dismiss_note,
            hoplodex_lib::commands::databases::update_backup_settings,
            hoplodex_lib::commands::databases::skip_backup,
            hoplodex_lib::commands::databases::update_lock_settings,
            hoplodex_lib::commands::databases::update_passphrase_period,
            hoplodex_lib::commands::databases::update_review_settings,
            hoplodex_lib::commands::databases::update_photo_settings,
            hoplodex_lib::commands::databases::lock_database,
            hoplodex_lib::commands::databases::get_document_opening,
            hoplodex_lib::commands::databases::set_document_opening,
            hoplodex_lib::commands::troubleshooting_log::get_troubleshooting_log,
            hoplodex_lib::commands::troubleshooting_log::set_troubleshooting_log,
            hoplodex_lib::commands::troubleshooting_log::show_troubleshooting_log,
            hoplodex_lib::commands::project_pages::open_project_page,
            hoplodex_lib::commands::appearance::set_appearance,
            hoplodex_lib::commands::appearance::zoom,
            hoplodex_lib::commands::databases::stage_pending_changes,
            hoplodex_lib::commands::databases::resolve_pending_changes,
            hoplodex_lib::commands::databases::note_activity,
            hoplodex_lib::commands::databases::set_idle_paused,
            hoplodex_lib::commands::databases::save_passphrase,
            hoplodex_lib::commands::databases::forget_saved_passphrase,
            hoplodex_lib::commands::backups::list_backups,
            hoplodex_lib::commands::backups::restore_backup,
            hoplodex_lib::commands::backups::check_backup,
            hoplodex_lib::commands::backups::drop_backup_check,
            hoplodex_lib::commands::restore::choose_restore_backup_file,
            hoplodex_lib::commands::restore::open_restore_source,
            hoplodex_lib::commands::restore::close_restore_sources,
            hoplodex_lib::commands::restore::list_restore_deleted,
            hoplodex_lib::commands::restore::compare_restore,
            hoplodex_lib::commands::restore::get_restore_thumbnail,
            hoplodex_lib::commands::restore::apply_restore,
            hoplodex_lib::commands::import_database::choose_import_database_file,
            hoplodex_lib::commands::import_database::open_import_source,
            hoplodex_lib::commands::import_database::list_import_records,
            hoplodex_lib::commands::import_database::check_import,
            hoplodex_lib::commands::import_database::apply_import,
            hoplodex_lib::commands::export_database::choose_export_database_folder,
            hoplodex_lib::commands::export_database::export_to_new_database,
            hoplodex_lib::commands::linked_copies::get_link_state,
            hoplodex_lib::commands::linked_copies::choose_exchange_folder,
            hoplodex_lib::commands::linked_copies::choose_link_destination_folder,
            hoplodex_lib::commands::linked_copies::choose_other_copy_file,
            hoplodex_lib::commands::linked_copies::set_exchange_folder,
            hoplodex_lib::commands::linked_copies::make_linked_copy,
            hoplodex_lib::commands::linked_copies::exchange_now,
            hoplodex_lib::commands::linked_copies::list_conflicts,
            hoplodex_lib::commands::linked_copies::settle_conflicts,
            hoplodex_lib::commands::linked_copies::answer_link_notice,
            hoplodex_lib::commands::linked_copies::remove_linked_copy,
            hoplodex_lib::commands::linked_copies::give_up_file,
            hoplodex_lib::commands::linked_copies::unlink_collection,
            hoplodex_lib::commands::linked_copies::take_changes_summary,
            hoplodex_lib::commands::linked_copies::dismiss_changes_summary,
            hoplodex_lib::commands::linked_copies::set_record_form_open,
            hoplodex_lib::commands::linked_copies::move_linked_copy_here,
            hoplodex_lib::commands::linked_copies::compare_other_copy,
            hoplodex_lib::commands::linked_copies::apply_other_copy,
            hoplodex_lib::commands::linked_copies::discard_other_copy,
            hoplodex_lib::commands::backups::delete_all_backups,
            hoplodex_lib::commands::backups::change_passphrase,
            hoplodex_lib::commands::firearms::create_firearm,
            hoplodex_lib::commands::firearms::update_firearm,
            hoplodex_lib::commands::firearms::dispose_firearm,
            hoplodex_lib::commands::firearms::reverse_disposition,
            hoplodex_lib::commands::firearms::delete_firearm,
            hoplodex_lib::commands::firearms::get_firearm,
            hoplodex_lib::commands::firearms::list_firearms,
            hoplodex_lib::commands::review::confirm_value,
            hoplodex_lib::commands::review::mark_verified,
            hoplodex_lib::commands::review::restore_verified,
            hoplodex_lib::commands::review::restore_value_date,
            hoplodex_lib::commands::storage_locations::list_storage_locations,
            hoplodex_lib::commands::storage_locations::create_storage_location,
            hoplodex_lib::commands::storage_locations::update_storage_location,
            hoplodex_lib::commands::storage_locations::get_storage_location_deletion_impact,
            hoplodex_lib::commands::storage_locations::delete_storage_location,
            hoplodex_lib::commands::storage_locations::move_to_storage_location,
            hoplodex_lib::commands::storage_locations::restore_storage_locations,
            hoplodex_lib::commands::bulk_edit::preview_bulk_edit,
            hoplodex_lib::commands::bulk_edit::apply_bulk_edit,
            hoplodex_lib::commands::bulk_edit::restore_bulk_edit,
            hoplodex_lib::commands::accessories::create_accessory,
            hoplodex_lib::commands::accessories::update_accessory,
            hoplodex_lib::commands::accessories::get_accessory,
            hoplodex_lib::commands::accessories::list_accessories,
            hoplodex_lib::commands::accessories::dispose_accessory,
            hoplodex_lib::commands::accessories::reverse_accessory_disposition,
            hoplodex_lib::commands::accessories::delete_accessory,
            hoplodex_lib::commands::mounts::mount_record,
            hoplodex_lib::commands::mounts::list_mount_candidates,
            hoplodex_lib::commands::entries::list_accessory_kinds,
            hoplodex_lib::commands::entries::suggest_entries,
            hoplodex_lib::commands::entries::settle_entry,
            hoplodex_lib::commands::entries::list_action_types,
            hoplodex_lib::commands::entries::list_firearm_types,
            hoplodex_lib::commands::entries::list_registration_classes,
            hoplodex_lib::commands::insurance::list_insurance_policies,
            hoplodex_lib::commands::insurance::create_insurance_policy,
            hoplodex_lib::commands::insurance::update_insurance_policy,
            hoplodex_lib::commands::insurance::get_policy_deletion_impact,
            hoplodex_lib::commands::insurance::delete_insurance_policy,
            hoplodex_lib::commands::insurance::assign_firearm_coverage,
            hoplodex_lib::commands::insurance::assign_accessory_coverage,
            hoplodex_lib::commands::insurance::get_value_summary,
            hoplodex_lib::commands::photos::list_photos,
            hoplodex_lib::commands::photos::list_photo_refs,
            hoplodex_lib::commands::photos::add_photo,
            hoplodex_lib::commands::photos::add_photo_from_path,
            hoplodex_lib::commands::photos::get_photo_thumbnail,
            hoplodex_lib::commands::photos::get_photo_original,
            hoplodex_lib::commands::photos::set_thumbnail_photo,
            hoplodex_lib::commands::photos::delete_photo,
            hoplodex_lib::commands::documents::list_document_types,
            hoplodex_lib::commands::documents::list_documents,
            hoplodex_lib::commands::documents::add_document,
            hoplodex_lib::commands::documents::add_document_from_path,
            hoplodex_lib::commands::documents::open_document,
            hoplodex_lib::commands::documents::delete_document,
            hoplodex_lib::commands::preview::open_preview,
            hoplodex_lib::commands::preview::close_preview,
            hoplodex_lib::commands::preview::set_preview_bounds,
            hoplodex_lib::commands::preview::focus_preview,
            hoplodex_lib::commands::preview::render_preview_page,
            hoplodex_lib::commands::import_export::choose_import_files,
            hoplodex_lib::commands::import_export::choose_export_folder,
            hoplodex_lib::commands::databases::choose_database_folder,
            hoplodex_lib::commands::databases::choose_database_file,
            hoplodex_lib::commands::databases::choose_upgrade_backup_folder,
            hoplodex_lib::commands::databases::choose_backup_folder,
            hoplodex_lib::commands::import_export::get_export_scope,
            hoplodex_lib::commands::import_export::export_collection,
            hoplodex_lib::commands::import_export::save_import_template,
            hoplodex_lib::commands::import_export::import_collection,
            hoplodex_lib::commands::import_export::cancel_import,
            hoplodex_lib::commands::import_export::resolve_import_conflicts,
        ])
        .build(tauri::generate_context!())
        .inspect_err(|err| hoplodex_lib::logging::startup_failed(err))
        .expect("error while building tauri application");
    // Every macOS `terminate:` (⌘Q, the application menu's and the Dock's
    // Quit, an Apple Event quit) is a request, like the window's close
    // button (003 research.md §17, #107). tao ends the app from
    // `applicationWillTerminate:` with no `RunEvent::ExitRequested`, so the
    // delegate is asked first. A quit the OS sends as a session ends (its
    // Apple Event names a log out, restart or shut down, or the power-off
    // notice came first) must not be canceled, or the log out is: it is
    // answered NSTerminateLater, closed off the main thread (003 FR-039), then
    // replied to. The app's own exit with a code (`quit_application`,
    // `end_for_the_os`) stops the loop and never calls `terminate:`.
    #[cfg(target_os = "macos")]
    {
        let handle = app.handle().clone();
        platform::ask_before_terminate(move |source| {
            if source == platform::QuitSource::User && !OS_ENDING.load(Ordering::SeqCst) {
                request_quit(&handle);
                return platform::Termination::Cancel;
            }
            // The close waits on other threads, some of which wait on this
            // one, so it can't run here; the reply is queued back to it.
            let app = handle.clone();
            let spawned = thread::Builder::new().name("os-terminate".into()).spawn(move || {
                close_for_the_os(&app);
                platform::reply_to_terminate(true);
            });
            match spawned {
                Ok(_) => platform::Termination::Later,
                Err(err) => {
                    log::error!("could not close for the OS ending the app: {err}");
                    platform::Termination::Now
                }
            }
        });
    }
    app.run(|app, event| match event {
        // An exit without a code is the user quitting (the application
        // menu, the last window): a request, like closing the window.
        // `quit_application` and the termination signals exit with one.
        // One the OS asks for as it shuts down is let through.
        RunEvent::ExitRequested { code: None, api, .. } if !OS_ENDING.load(Ordering::SeqCst) => {
            api.prevent_exit();
            request_quit(app);
        }
        RunEvent::Exit => {
            #[cfg(target_os = "linux")]
            end_web_processes(app);
            // Decrypted copies of opened documents live only as long as the
            // session (001 FR-035); the startup sweep covers abnormal exits.
            clear_opened_documents_cache(app);
            // Not there when the exit is a setup that failed.
            if let Some(machine) = app.try_state::<MachineSettings>() {
                machine.sweep_hold_leftovers();
            }
        }
        // Opening the running app again doesn't restore a minimized
        // window on its own (#231).
        #[cfg(all(target_os = "macos", not(any(feature = "e2e", debug_assertions))))]
        RunEvent::Reopen { .. } => show_main_window(app),
        _ => {}
    });
}
