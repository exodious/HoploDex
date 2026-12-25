//! `commands::databases`'s Tauri commands. The logic is
//! `hoplodex_core::commands::databases`, re-exported here.

use crate::app_dirs;
use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::models::database::DocumentOpeningChanged;
use crate::models::database::{
    BackupLocationChoice, BackupSettingsSaved, ChooserState, CloseOutcome, CloseReason,
    CollectionSettings, DatabaseStatus, Draft, ExistingBackupsChoice, IdlePauseReason,
    LockSettingsInput, NoteKind, PassphraseSaved, PendingAction, PendingResolved, PhotoDetails,
    PhotoSettingsInput, PhotoSize, RecentDatabase, RecentRemoved, ReviewSettingsInput,
};
use crate::models::document_opening::DocumentOpening;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::consent::Consent;
use crate::services::machine_settings::MachineSettings;
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::services::sandbox::Reach;
use crate::session::grants::PickKind;
use crate::session::scoped::Target;
use crate::session::{Session, SessionId};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::ipc::Request;
use tauri::{AppHandle, Manager, State};

pub use hoplodex_core::commands::databases::*;

#[tauri::command]
pub async fn get_chooser_state(
    app: AppHandle,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
    reach: State<'_, Arc<Reach>>,
) -> Result<ChooserState, CommandError> {
    // `document_dir` honors `user-dirs.dirs`, so a sandboxed run suggests a
    // sandboxed folder (003 research.md §19).
    Ok(ops::chooser_state(
        &session,
        &machine,
        app_dirs::document_dir(&app).ok(),
        app_dirs::home_dir(&app).ok(),
        &reach,
    ))
}

/// Asks for the passphrase in the native dialog, which blocks until it is
/// answered, so not on an async thread (amended 2026-11-04).
/// The folder is the one `choose_database_folder` held under `folder_token`,
/// or, without one, the suggested folder.
#[tauri::command]
pub async fn create_database(
    folder_token: Option<String>,
    name: String,
    app: AppHandle,
) -> Result<DatabaseStatus, CommandError> {
    let suggested =
        ops::suggested_folder(app_dirs::document_dir(&app).ok(), app_dirs::home_dir(&app).ok());
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let reach = app.state::<Arc<Reach>>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::create_database_chosen(
            &session,
            &machine,
            &**dialog,
            folder_token.as_deref(),
            &suggested,
            &name,
            &reach,
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not create it: {e}")))?
}

/// With `use_saved_passphrase`, and not `take_over`, opens with the passphrase
/// saved on this computer; otherwise asks for it in the native dialog (amended
/// 2026-11-04), which blocks, so not on an async thread.
#[tauri::command]
pub async fn open_database(
    path: String,
    use_saved_passphrase: Option<bool>,
    remember_passphrase: Option<bool>,
    take_over: Option<bool>,
    app: AppHandle,
) -> Result<DatabaseStatus, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::open_database_requested(
            &session,
            &machine,
            &**dialog,
            &path,
            use_saved_passphrase.unwrap_or(false),
            remember_passphrase.unwrap_or(false),
            take_over.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not open it: {e}")))?
}

/// Upgrades the database `open_database` left waiting (`UPGRADE_NEEDED`):
/// no session exists yet, so none is named (009 contracts/tauri-commands.md).
#[tauri::command]
pub async fn upgrade_database(
    awaiting_id: u64,
    backup_folder_token: Option<String>,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
) -> Result<DatabaseStatus, CommandError> {
    ops::upgrade_database_chosen(&session, &machine, awaiting_id, backup_folder_token.as_deref())
}

/// Asks the user, in the OS's chooser Rust opens, for the folder a new
/// database goes in, and holds it for `create_database` while nothing is open.
/// `None` when the user cancels.
#[tauri::command]
pub async fn choose_database_folder(
    session: State<'_, Session>,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let nothing_open = || session.current_id() == SessionId::NONE;
    let chosen = choose(
        &session,
        SessionId::NONE,
        nothing_open,
        chooser.inner().clone(),
        Pick::DatabaseFolder,
        PickKind::DatabaseFolder,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Asks the user, in the OS's chooser Rust opens, for a database file, and
/// holds it while nothing is open: `open_database` takes no path off the
/// recent list, and `locate_database` no new path, without it. `None` when the
/// user cancels.
#[tauri::command]
pub async fn choose_database_file(
    session: State<'_, Session>,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let nothing_open = || session.current_id() == SessionId::NONE;
    let chosen = choose(
        &session,
        SessionId::NONE,
        nothing_open,
        chooser.inner().clone(),
        Pick::DatabaseFile,
        PickKind::DatabaseFile,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Asks the user, in the OS's chooser Rust opens, for the folder of the one
/// backup made before upgrading the database waiting under `awaiting_id`, and
/// holds it for `upgrade_database`. `None` when the user cancels.
#[tauri::command]
pub async fn choose_upgrade_backup_folder(
    awaiting_id: u64,
    session: State<'_, Session>,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let id = SessionId::from_request(awaiting_id).ok_or_else(CommandError::database_closed)?;
    let chosen = choose(
        &session,
        id,
        || session.is_awaiting(id),
        chooser.inner().clone(),
        Pick::UpgradeBackupFolder,
        PickKind::UpgradeBackupFolder,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Asks the user, in the OS's chooser Rust opens, for the open database's new
/// backup location, and holds it for `update_backup_settings`. `None` when
/// the user cancels.
#[tauri::command]
pub async fn choose_backup_folder(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::BackupFolder,
        PickKind::BackupFolder,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

#[tauri::command]
pub async fn cancel_upgrade(
    awaiting_id: u64,
    session: State<'_, Session>,
) -> Result<(), CommandError> {
    ops::cancel_upgrade(&session, awaiting_id)
}

#[tauri::command]
pub async fn close_database(
    reason: CloseReason,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<CloseOutcome, CommandError> {
    ops::close_database(&session.session, session.id, &machine, reason)
}

/// Closes the open database, if any, as a quit, then exits (003 research.md
/// §17). The frontend has already dealt with unsaved changes.
#[tauri::command]
pub async fn quit_application(
    app: AppHandle,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
) -> Result<(), CommandError> {
    crate::session::lifecycle::quit(&session, &machine);
    // An exit with a code is ours, and `main` lets it through.
    app.exit(0);
    Ok(())
}

/// Whether the page has started listening for `app:quit-requested`. Until it
/// has, `main`'s request to quit would reach nobody (003 research.md §17).
pub static PAGE_LISTENS: AtomicBool = AtomicBool::new(false);

/// The page listens for `app:quit-requested` from now on.
#[tauri::command]
pub async fn quit_listener_ready() {
    PAGE_LISTENS.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn remove_recent_database(
    path: String,
    machine: State<'_, MachineSettings>,
) -> Result<RecentRemoved, CommandError> {
    Ok(ops::remove_recent_database(&machine, &path))
}

#[tauri::command]
pub async fn locate_database(
    path: String,
    new_path: String,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
    reach: State<'_, Arc<Reach>>,
) -> Result<RecentDatabase, CommandError> {
    ops::locate_database(&session, &machine, &path, &new_path, &reach)
}

/// Where the page-1 probe of a passphrase check goes (003 research.md §1a).
pub(crate) const PROBE_DIR: &str = "passphrase-probes";

/// The dialog blocks until answered, so not on an async thread.
#[tauri::command]
pub async fn save_passphrase(
    app: AppHandle,
    session: ScopedSession,
) -> Result<PassphraseSaved, CommandError> {
    let scratch = app_dirs::cache_dir(&app).map_err(|err| {
        log::error!("no cache directory for the passphrase check: {err}");
        CommandError::new("INTERNAL_ERROR", "The passphrase couldn't be checked.")
    })?;
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::save_passphrase_typed(&session, id, &machine, &scratch.join(PROBE_DIR), &**dialog)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not save it: {e}")))?
}

/// With a `path`, the passphrase saved for that database, which needs no
/// session; without one, the open database's, which needs the request's
/// (`UNSCOPED_COMMANDS`, 008 contracts/tauri-commands.md).
#[tauri::command]
pub async fn forget_saved_passphrase(
    path: Option<String>,
    request: Request<'_>,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
) -> Result<PassphraseSaved, CommandError> {
    let target = Target::from_request(path.as_deref(), request.headers())?;
    ops::forget_saved_passphrase(&session, &machine, target)
}

#[tauri::command]
pub async fn get_database_status(
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
) -> Result<DatabaseStatus, CommandError> {
    ops::database_status(&session, &machine)
}

#[tauri::command]
pub async fn dismiss_note(note: NoteKind, session: ScopedSession) -> Result<(), CommandError> {
    ops::dismiss_note(&session.session, session.id, note)
}

#[tauri::command]
pub async fn update_backup_settings(
    enabled: bool,
    keep_count: i64,
    location: BackupLocationChoice,
    existing_backups: Option<ExistingBackupsChoice>,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
    reach: State<'_, Arc<Reach>>,
) -> Result<BackupSettingsSaved, CommandError> {
    ops::update_backup_settings_chosen(
        &session.session,
        session.id,
        &machine,
        ops::BackupSettingsChoice { enabled, keep_count, location, existing_backups },
        &reach,
    )
}

#[tauri::command]
pub async fn skip_backup(session: State<'_, Session>) -> Result<(), CommandError> {
    ops::skip_backup(session.operations());
    Ok(())
}

#[tauri::command]
pub async fn update_lock_settings(
    idle_minutes: i64,
    on_screen_lock: bool,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<CollectionSettings, CommandError> {
    ops::update_lock_settings(
        &session.session,
        session.id,
        &machine,
        &LockSettingsInput { idle_minutes, on_screen_lock },
    )
}

/// 044 FR-002 (044 contracts/tauri-commands.md): `days` is `null` for Never.
#[tauri::command]
pub async fn update_passphrase_period(
    days: Option<u32>,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<DatabaseStatus, CommandError> {
    ops::update_passphrase_period(&session.session, session.id, &machine, days)
}

/// 023 FR-013 (023 contracts/tauri-commands.md).
#[tauri::command]
pub async fn update_review_settings(
    value_months: u32,
    verification_months: u32,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<CollectionSettings, CommandError> {
    ops::update_review_settings(
        &session.session,
        session.id,
        &machine,
        &ReviewSettingsInput { value_months, verification_months },
    )
}

/// 040 FR-008 (040 contracts/tauri-commands.md).
#[tauri::command]
pub async fn update_photo_settings(
    size: Option<PhotoSize>,
    details: Option<PhotoDetails>,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<CollectionSettings, CommandError> {
    ops::update_photo_settings(
        &session.session,
        session.id,
        &machine,
        &PhotoSettingsInput { size, details },
    )
}

#[tauri::command]
pub async fn lock_database(
    draft: Option<Draft>,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<CloseOutcome, CommandError> {
    ops::lock_database(&session.session, session.id, &machine, draft)
}

#[tauri::command]
pub async fn get_document_opening(
    machine: State<'_, MachineSettings>,
) -> Result<DocumentOpening, CommandError> {
    Ok(ops::get_document_opening(&machine))
}

/// The confirmation blocks until it is answered, so not on an async thread.
#[tauri::command]
pub async fn set_document_opening(
    value: DocumentOpening,
    app: AppHandle,
) -> Result<DocumentOpeningChanged, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let consent = app.state::<Arc<dyn Consent>>();
        ops::set_document_opening(&session, &machine, &**consent, value)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not change the setting: {e}")))
}

#[tauri::command]
pub async fn stage_pending_changes(
    draft: Option<Draft>,
    session: ScopedSession,
) -> Result<(), CommandError> {
    ops::stage_pending_changes(&session.session, session.id, draft)
}

#[tauri::command]
pub async fn resolve_pending_changes(
    action: PendingAction,
    session: ScopedSession,
) -> Result<PendingResolved, CommandError> {
    ops::resolve_pending_changes(&session.session, session.id, action)
}

#[tauri::command]
pub async fn note_activity(session: State<'_, Session>) -> Result<(), CommandError> {
    ops::note_activity(&session);
    Ok(())
}

#[tauri::command]
pub async fn set_idle_paused(
    reason: IdlePauseReason,
    paused: bool,
    session: State<'_, Session>,
) -> Result<(), CommandError> {
    ops::set_idle_paused(&session, reason, paused);
    Ok(())
}
