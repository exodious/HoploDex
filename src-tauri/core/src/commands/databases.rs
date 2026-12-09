//! Choosing, creating and opening databases, and the open database's own
//! status (003 contracts/tauri-commands.md). The commands are thin, and none
//! takes a passphrase: each one that needs it asks in the native dialog
//! (`services::passphrase_dialog`), whose answer is dropped, and wiped, when
//! the command returns (amended 2026-11-04 to 003 FR-007). The logic is in [`ops`],
//! which takes its paths and `machine.json` from the caller so the tests use
//! throwaway ones.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::ipc::Request;
use tauri::{AppHandle, Manager, State};

use crate::app_dirs;
use crate::commands::CommandError;
use crate::models::database::DocumentOpeningChanged;
use crate::models::database::{
    BackupLocationChoice, BackupSettingsSaved, ChooserState, CloseOutcome, CloseReason,
    CollectionSettings, DatabaseStatus, Draft, ExistingBackupsChoice, IdlePauseReason,
    LockSettingsInput, NoteKind, PassphraseSaved, PendingAction, PendingResolved, RecentDatabase,
    RecentRemoved, ReviewSettingsInput,
};
use crate::models::document_opening::DocumentOpening;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::consent::Consent;
use crate::services::machine_settings::MachineSettings;
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::services::sandbox::Reach;
use crate::session::grants::PickKind;
use crate::session::scoped::{ScopedSession, Target};
use crate::session::{Session, SessionId};

pub mod ops {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use crate::commands::CommandError;
    use crate::commands::backups::ops::delete_backups_in;
    use crate::commands::documents::ops::IdlePause;
    use crate::db;
    use crate::models::database::DocumentOpeningChanged;
    use crate::models::database::{
        BackupLocation, BackupLocationChoice, BackupLocationInput, BackupLocationKind,
        BackupSettings, BackupSettingsInput, BackupSettingsSaved, BackupSummary, ChooserState,
        CloseOutcome, CloseReason, CollectionSettings, DatabaseNotes, DatabaseStatus, Draft,
        ExistingBackupsChoice, ExistingBackupsOutcome, IdlePauseReason, LeftBehind, LockSettings,
        LockSettingsInput, NoteKind, OperationKind, PassphraseSaved, PendingAction,
        PendingResolved, RecentDatabase, RecentRemoved, ReviewSettingsInput, SuggestedLocation,
        UnavailableReason, validate_backup_settings_input, validate_create_database_input,
        validate_create_location, validate_lock_settings_input, validate_review_settings_input,
    };
    use crate::models::document_opening::DocumentOpening;
    use crate::services::backups::{self, LocationProblem, MoveJob};
    use crate::services::consent::display_name;
    use crate::services::consent::{Consent, ConsentAnswer, ConsentRequest};
    use crate::services::disk_space;
    use crate::services::machine_settings::{self, MachineSettings, RecentEntry};
    use crate::services::passphrase::{Passphrase, new_passphrase_problem};
    use crate::services::passphrase_dialog::{
        self, Asked, Field, PassphraseDialog, Request, Retry, Shape, Step,
    };
    use crate::services::review_dates::ReviewPeriods;
    use crate::services::sandbox::{Need, Reach};
    use crate::session::grants::{PickKind, is_server_or_device, not_a_local_path, not_picked};
    use crate::session::operations::Operations;
    use crate::session::scoped::Target;
    use crate::session::{OpenDatabase, Session, SessionId};
    use crate::session::{lifecycle, pending};

    /// The name the create dialog suggests (003 research.md §19).
    pub const SUGGESTED_NAME: &str = "My collection";

    /// The folder the create dialog suggests: `HoploDex` in the documents
    /// folder, or in `~/Documents` when the OS names none. Never the app
    /// data directory, where the pre-feature database lives (003 research.md
    /// §19).
    pub fn suggested_folder(documents: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
        documents
            .or_else(|| home.map(|home| home.join("Documents")))
            .map(|documents| documents.join("HoploDex"))
            .unwrap_or_default()
    }

    /// A recent-list entry as the chooser shows it: unavailable when its
    /// file isn't at its path (003 FR-012), or, inside a Flatpak, when its
    /// folder is out of reach (011 FR-004: judged first and without touching
    /// the file, so the row says so instead of "not found"), and otherwise with
    /// its backups and whether it changed after this computer left it
    /// (003 FR-040). Only file names and times are read: nothing is decrypted.
    fn recent_database(entry: RecentEntry, reach: &Reach) -> RecentDatabase {
        let out_of_reach = reach.check(&entry.path, Need::DatabaseFolder).is_err();
        let available = !out_of_reach && entry.path.is_file();
        let backups = match (&entry.database_id, &entry.backup_folder) {
            (Some(id), Some(folder)) if available => backup_summary(&entry.path, folder, id),
            _ => None,
        };
        let changed_since_left_at = entry.left_modified_at.as_deref().and_then(|left| {
            let now = machine_settings::modified_at(&entry.path)?;
            (later(&now, left)?).then_some(now)
        });
        RecentDatabase {
            available,
            unavailable_reason: out_of_reach.then_some(UnavailableReason::OutOfReach),
            path: entry.path.to_string_lossy().into_owned(),
            name: entry.name,
            last_opened_at: entry.last_opened_at,
            passphrase_saved: entry.passphrase_saved,
            backups,
            changed_since_left_at,
        }
    }

    /// A missing folder means no backups only when it is the default one,
    /// which the first backup makes. A chosen folder that isn't there may be
    /// on a drive that isn't plugged in, so then nothing is said (003 FR-040).
    fn backup_summary(database: &Path, folder: &Path, database_id: &str) -> Option<BackupSummary> {
        if matches!(folder.try_exists(), Ok(false))
            && folder != backups::resolve_folder(database, "default")
        {
            return None;
        }
        match backups::list(folder, database_id) {
            Ok(found) => Some(BackupSummary {
                count: found.len(),
                latest_made_at: found.first().map(|backup| backup.made_at.clone()),
                oldest_made_at: found.last().map(|backup| backup.made_at.clone()),
            }),
            Err(err) => {
                log::warn!(
                    "could not list the backups in {}: {err}",
                    crate::logging::place(folder)
                );
                None
            }
        }
    }

    /// Whether the time `a` is after `b`; `None` when either doesn't parse.
    fn later(a: &str, b: &str) -> Option<bool> {
        let parse = |text: &str| text.parse::<jiff::Timestamp>().ok();
        Some(parse(a)? > parse(b)?)
    }

    /// The chooser's state (003 FR-012, FR-020, FR-021). The selected row is the
    /// database just closed or locked (003 FR-033), or else the most recent.
    /// Whether passphrases can be saved here is probed the first time it is
    /// asked (003 FR-019); whether the screen lock is reported, when the
    /// system-events listener started (003 FR-038).
    pub fn chooser_state(
        session: &Session,
        machine: &MachineSettings,
        documents: Option<PathBuf>,
        home: Option<PathBuf>,
        reach: &Reach,
    ) -> ChooserState {
        let recent: Vec<RecentDatabase> =
            machine.recent().into_iter().map(|entry| recent_database(entry, reach)).collect();
        let last_closed = session.last_closed().map(|path| path.to_string_lossy().into_owned());
        let selected_path = last_closed
            .filter(|closed| recent.iter().any(|entry| &entry.path == closed))
            .or_else(|| recent.first().map(|entry| entry.path.clone()));
        ChooserState {
            selected_path,
            recent,
            keyring_available: machine.keyring().is_available(),
            screen_lock_supported: crate::platform::screen_lock_supported(),
            flatpak: reach.is_flatpak(),
            suggested: SuggestedLocation {
                folder: suggested_folder(documents, home).to_string_lossy().into_owned(),
                name: SUGGESTED_NAME.to_owned(),
            },
            notices: machine.take_notices(),
        }
    }

    /// Creates `<folder>/<name>.hoplodex` with `passphrase` and opens it
    /// (003 FR-003, FR-004, FR-009). A missing folder is made first. Inside a
    /// Flatpak a folder out of reach is refused first, on the folder field,
    /// with nothing made (011 FR-004, 011 US1-8).
    pub fn create_database(
        session: &Session,
        machine: &MachineSettings,
        folder: &str,
        name: &str,
        passphrase: &Passphrase,
        acknowledged_unrecoverable: bool,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        let path =
            validate_create_database_input(folder, name, passphrase, acknowledged_unrecoverable)?;
        let path = reachable_new_database(&path, reach)?;
        create_at(session, machine, &path, passphrase)
    }

    /// Refuses a new database's folder out of reach, on the folder field
    /// (011 FR-004), and gives the path to create it at.
    pub(crate) fn reachable_new_database(
        path: &Path,
        reach: &Reach,
    ) -> Result<PathBuf, CommandError> {
        reach.check(path, Need::DatabaseFolder).map_err(|refusal| {
            let message = refusal.message.clone();
            refusal.on_field("folder", message)
        })
    }

    /// Makes the new database's folder when it is missing, then creates the
    /// database at `path` and opens it.
    fn create_at(
        session: &Session,
        machine: &MachineSettings,
        path: &Path,
        passphrase: &Passphrase,
    ) -> Result<DatabaseStatus, CommandError> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|err| folder_error(folder, &err))?;
        }
        lifecycle::create(session, machine, path, passphrase)?;
        database_status(session, machine)
    }

    /// The field error for a folder the new database can't be put in.
    pub(crate) fn folder_error(folder: &Path, err: &io::Error) -> CommandError {
        log::warn!("could not use {} for a new database: {err}", crate::logging::place(folder));
        if disk_space::is_disk_full(err) {
            return CommandError::disk_full(Some(folder));
        }
        let message = if err.kind() == io::ErrorKind::PermissionDenied {
            "HoploDex can't write to this folder."
        } else {
            "HoploDex couldn't create this folder."
        };
        CommandError::validation(
            "Check the new database's details.",
            [("folder".to_owned(), message.to_owned())].into(),
        )
    }

    /// What opens a database.
    pub enum Unlock<'a> {
        /// A passphrase the user typed. `remember` saves it in this
        /// computer's keyring once it has opened the database; the native
        /// dialog it was typed in said so (003 FR-017).
        Typed { passphrase: &'a Passphrase, remember: bool },
        /// The passphrase saved in this computer's keyring (003 FR-017).
        Saved,
    }

    impl<'a> Unlock<'a> {
        /// A typed passphrase, not to be remembered.
        pub fn typed(passphrase: &'a Passphrase) -> Self {
            Self::Typed { passphrase, remember: false }
        }
    }

    /// Opens the database at `path` (003 FR-005, FR-006), closing any other open
    /// database first as a switch. A refused open changes neither the file
    /// nor the session. `take_over` opens a database marked open on another
    /// computer (003 FR-032), confirmed by typing the passphrase in the
    /// take-over dialog (`open_database_typed`). A
    /// database that is damaged, or that the passphrase didn't open (the two
    /// can't be told apart at page 1), says whether it has backups to
    /// restore from (003 FR-028, US3-6).
    ///
    /// The saved passphrase is found through the recent entry's cached
    /// database id, since the file can't be read without it. When it no
    /// longer opens the database the refusal says so (003 US5-5), and the next
    /// typed passphrase that does replaces it (003 FR-018). An entry re-located
    /// (`locate_database`) has none until the database opens at its new path,
    /// since nothing says the file there is the one it was saved for (code
    /// scanning alert key-passphrase/cwe-639/src-tauri/src/commands/databases.rs#ops.open_database).
    ///
    /// Inside a Flatpak the database's folder must be within reach first
    /// (011 FR-004): a Documents-portal path whose host path is, opens from
    /// the host path, which the recent list then names. A refused open touches
    /// nothing.
    pub fn open_database(
        session: &Session,
        machine: &MachineSettings,
        path: &str,
        unlock: Unlock<'_>,
        take_over: bool,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        let checked = reach.check(Path::new(path), Need::DatabaseFolder)?;
        let path = checked.as_path();
        let loaded;
        let (passphrase, saved) = match unlock {
            Unlock::Typed { passphrase, .. } => (passphrase, false),
            Unlock::Saved => {
                loaded = machine
                    .recent_entry(path)
                    .filter(|entry| !entry.located)
                    .and_then(|entry| entry.database_id)
                    .and_then(|id| machine.keyring().load(&id));
                match &loaded {
                    Some(passphrase) => (passphrase, true),
                    None => return Err(CommandError::passphrase_incorrect(Some(true), None)),
                }
            }
        };
        // Whether the open saves or refreshes the passphrase in the keyring
        // once it succeeds (003 FR-017, FR-018): asked to remember, or the
        // recent entry, as it stood before the open, says this computer saved
        // it. The entry's flag counts only for the database it was saved for,
        // so an entry the page re-located onto another file doesn't save
        // that one's passphrase behind a dialog that never said so.
        let (remember, saved_for) = match unlock {
            Unlock::Typed { remember, .. } => (
                remember,
                machine
                    .recent_entry(path)
                    .filter(|entry| entry.passphrase_saved)
                    .and_then(|entry| entry.database_id),
            ),
            Unlock::Saved => (false, None),
        };
        let save = |opened: &str| {
            if let Unlock::Typed { passphrase, .. } = unlock
                && (remember || saved_for.as_deref() == Some(opened))
            {
                save_for(machine, path, opened, passphrase);
            }
        };
        match lifecycle::open_then(session, machine, path, passphrase, take_over, save) {
            Ok(()) => database_status(session, machine),
            Err(err) if err.code == "UPGRADE_NEEDED" => {
                // Saving waits for the upgrade to succeed, so the passphrase
                // stays with the database that waits, and nowhere else.
                if let Unlock::Typed { passphrase, .. } = unlock
                    && (remember || saved_for.is_some())
                    && let Some(id) = err.awaiting_id()
                {
                    let only_for = if remember { None } else { saved_for.as_deref() };
                    session.keep_passphrase_for_upgrade(id, passphrase.clone(), only_for);
                }
                Err(err)
            }
            Err(err) if err.code == "DATABASE_DAMAGED" => {
                Err(CommandError::database_damaged(has_backups(machine, path)))
            }
            Err(err) if err.code == "PASSPHRASE_INCORRECT" => {
                Err(CommandError::passphrase_incorrect(
                    saved.then_some(true),
                    has_backups(machine, path).then_some(true),
                ))
            }
            Err(err) if err.code == "DATABASE_NEWER_VERSION" => {
                // The backup folder this computer cached for it, for the
                // message that points at a backup made before the upgrade
                // (009 FR-018).
                let folder = machine.recent_entry(path).and_then(|entry| entry.backup_folder);
                Err(CommandError::database_newer_version(folder.as_deref()))
            }
            Err(err) if err.code == "DATABASE_OPEN_ELSEWHERE" => {
                if let Some(name) = err.details_str("machineName") {
                    session.note_open_elsewhere(path, &name);
                }
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    /// The open database's id, as the session has it: what a passphrase is
    /// saved under, never an id a recent entry the page can move carries.
    fn open_database_id(session: &Session) -> Option<String> {
        session.inspect(session.current_id(), |open| Ok(open.database_id.clone())).ok()
    }

    /// The quoted name a dialog calls the database at `path` by.
    pub(crate) fn quoted_name(path: &Path) -> String {
        format!("\u{201C}{}\u{201D}", display_name(&crate::session::database_name(path)))
    }

    /// Opens the database at `path` with a passphrase typed in the native
    /// dialog (amended 2026-11-04 to 003 FR-005, FR-007 and 003
    /// contracts/ui-databases.md §1). The dialog stays up, busy, while each passphrase
    /// is tried, and asks again under the field when it doesn't open the
    /// database; any other outcome closes it. Cancel after a wrong
    /// passphrase returns that refusal, so the chooser can offer a restore
    /// (003 US3-6); Cancel before any try is `PASSPHRASE_CANCELED`.
    /// `take_over` asks for it as the take-over's confirmation (003 FR-032),
    /// naming the computer the last open found it open on. `remember` says in
    /// the dialog what saving it gives away (003 FR-017), so the page can't
    /// have it saved unnoticed (amended 2026-11-04 to 003 contracts/ui-databases.md §8).
    pub fn open_database_typed(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        path: &str,
        remember: bool,
        take_over: bool,
    ) -> Result<DatabaseStatus, CommandError> {
        let quoted = quoted_name(Path::new(path));
        let (remembering, and_remember) = if remember {
            (
                format!("\n\nThe passphrase will be remembered on this computer. {REMEMBER_FACTS}"),
                " and remember",
            )
        } else {
            (String::new(), "")
        };
        let request = if take_over {
            let checked = session
                .reach()
                .check(Path::new(path), Need::DatabaseFolder)
                .unwrap_or_else(|_| PathBuf::from(path));
            let elsewhere = session
                .open_elsewhere(&checked)
                .map(|machine| display_name(&machine))
                .unwrap_or_else(|| "the other computer".to_owned());
            Request {
                shape: Shape::Enter,
                title: format!("Take over {quoted}?"),
                message: format!(
                    "Only do this if {elsewhere} no longer has {quoted} open, or if it crashed. \
                     If it still has it open, or its latest changes haven't synced here yet, \
                     those changes can be lost.\n\nEnter the passphrase for {quoted} again to \
                     take it over.{remembering}"
                ),
                primary: format!("Take over{and_remember}"),
                busy: "Opening\u{2026}".to_owned(),
            }
        } else {
            Request {
                shape: Shape::Enter,
                title: format!("Open {quoted}"),
                message: format!("Enter the passphrase for {quoted}.{remembering}"),
                primary: format!("Open{and_remember}"),
                busy: "Opening\u{2026}".to_owned(),
            }
        };
        let mut outcome = None;
        let mut refused = None;
        let asked = passphrase_dialog::ask(session, dialog, None, &request, |answer| {
            let unlock = Unlock::Typed { passphrase: &answer.passphrase, remember };
            match open_database(session, machine, path, unlock, take_over, session.reach()) {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => {
                    refused = Some(err);
                    Step::Retry(Retry {
                        field: Field::Passphrase,
                        message: format!(
                            "That passphrase didn't open {quoted}. Either it is wrong, or the \
                             file isn't a HoploDex database or is damaged."
                        ),
                    })
                }
                result => {
                    outcome = Some(result);
                    Step::Done
                }
            }
        });
        match (asked, outcome) {
            (Asked::Done, Some(result)) => result,
            _ => Err(refused.unwrap_or_else(CommandError::passphrase_canceled)),
        }
    }

    /// What the `open_database` command does with what the page sent. The saved
    /// passphrase opens without asking, except for a take-over, whose
    /// confirmation is typing it in the native dialog (003 FR-032): the page
    /// can't skip that by sending `use_saved` along with `take_over`. Nor for
    /// an entry re-located since it last opened: the native dialog asks once,
    /// and the open that follows lets the saved passphrase open it again.
    pub fn open_database_requested(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        path: &str,
        use_saved: bool,
        remember: bool,
        take_over: bool,
    ) -> Result<DatabaseStatus, CommandError> {
        let picked = picked_server_path(session, machine, path)?;
        let located = machine.recent_entry(Path::new(path)).is_some_and(|entry| entry.located);
        let result = if use_saved && !take_over && !located {
            open_database(session, machine, path, Unlock::Saved, false, session.reach())
        } else {
            open_database_typed(session, machine, dialog, path, remember, take_over)
        };
        if result.is_err()
            && let Some(token) = picked
        {
            session.put_back_pick(SessionId::NONE, PickKind::DatabaseFile, token, path.into());
        }
        result
    }

    /// Lets a database path the page names through unless it names a server
    /// or a device: such a path is taken only from the recent list, which Rust
    /// keeps, or as the user's own pick in `choose_database_file`, which this
    /// takes (and returns the token of, to put back if the open fails). The
    /// refusal comes before anything looks at the path.
    fn picked_server_path(
        session: &Session,
        machine: &MachineSettings,
        path: &str,
    ) -> Result<Option<String>, CommandError> {
        if known_location(machine, path).is_ok() {
            return Ok(None);
        }
        session
            .take_pick_at(SessionId::NONE, PickKind::DatabaseFile, Path::new(path))
            .map(Some)
            .map_err(|_| not_a_local_path())
    }

    /// Refuses a database path the page names that names a server or a
    /// device (`\\server\share`, `\\?\`, `\\.\`, `\??\`) unless it is on the
    /// recent list, which takes such a path only from the user's own pick.
    pub fn known_location(machine: &MachineSettings, path: &str) -> Result<(), CommandError> {
        let path = Path::new(path);
        if !is_server_or_device(path) || machine.recent_entry(path).is_some() {
            return Ok(());
        }
        Err(not_a_local_path())
    }

    /// [`create_database_typed`] in the folder the user picked in
    /// `choose_database_folder`, held under `folder_token` while nothing is
    /// open, or, without one, in `suggested`, the folder `chooser_state`
    /// suggests. A token that isn't a held answer is refused with a fixed
    /// `VALIDATION_ERROR` before anything is looked at. A create that fails
    /// puts the answer back, so the dialog can try again with it.
    #[allow(clippy::too_many_arguments)]
    pub fn create_database_chosen(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        folder_token: Option<&str>,
        suggested: &Path,
        name: &str,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        let Some(token) = folder_token else {
            let folder = suggested.to_string_lossy();
            return create_database_typed(session, machine, dialog, &folder, name, reach);
        };
        let folder = session.take_pick(SessionId::NONE, PickKind::DatabaseFolder, token)?;
        let result =
            create_database_typed(session, machine, dialog, &folder.to_string_lossy(), name, reach);
        if result.is_err() {
            session.put_back_pick(SessionId::NONE, PickKind::DatabaseFolder, token.into(), folder);
        }
        result
    }

    /// Creates `<folder>/<name>.hoplodex` with a passphrase chosen in the
    /// native dialog, and opens it (amended 2026-11-04 to 003 FR-003, FR-004
    /// and 003 contracts/ui-databases.md §2). The name and folder are checked first,
    /// so a refusal there costs no typing; the dialog then asks for the
    /// passphrase twice, checks it as it is typed, and takes the
    /// acknowledgment.
    pub fn create_database_typed(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        folder: &str,
        name: &str,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        let path = reachable_new_database(&validate_create_location(folder, name)?, reach)?;
        let request = Request {
            shape: Shape::Choose { current: false, acknowledgment: true },
            title: "Choose a passphrase".to_owned(),
            message: format!(
                "{} opens only with this passphrase. Choose one you will remember: nobody can \
                 reset it.",
                quoted_name(&path)
            ),
            primary: "Create database".to_owned(),
            busy: "Creating\u{2026}".to_owned(),
        };
        let mut outcome = None;
        let asked = passphrase_dialog::ask(session, dialog, None, &request, |answer| {
            if let Some(problem) = new_passphrase_problem(&answer.passphrase) {
                return Step::Retry(Retry {
                    field: Field::Passphrase,
                    message: problem.to_owned(),
                });
            }
            outcome = Some(create_at(session, machine, &path, &answer.passphrase));
            Step::Done
        });
        match (asked, outcome) {
            (Asked::Done, Some(result)) => result,
            _ => Err(CommandError::passphrase_canceled()),
        }
    }

    /// What saving the passphrase on this computer gives away (003 FR-017,
    /// US5-1), as the chooser's confirmation says it.
    pub const REMEMBER_FACTS: &str = "Anyone who can use this computer account, or its keyring \
         while it's unlocked, will be able to open the database without knowing the passphrase. \
         On a shared account this defeats the passphrase. Locking will no longer need the \
         passphrase on this computer, though it still clears the collection from memory, \
         deletes opened document copies, and releases the database for other computers.";

    /// Saves the open database's passphrase in this computer's keyring, typed
    /// in the native dialog, which says what that gives away (003 FR-017;
    /// amended 2026-11-04 to 003 contracts/ui-databases.md §7). The passphrase is
    /// checked while the dialog waits, and asked for again when it isn't this
    /// database's.
    pub fn save_passphrase_typed(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        scratch_dir: &Path,
        dialog: &dyn PassphraseDialog,
    ) -> Result<PassphraseSaved, CommandError> {
        if !machine.keyring().is_available() {
            return Err(CommandError::keyring_unavailable());
        }
        session.inspect(id, |_| Ok(()))?;
        let request = Request {
            shape: Shape::Enter,
            title: "Remember this database's passphrase?".to_owned(),
            message: format!("{REMEMBER_FACTS}\n\nEnter the passphrase to remember it."),
            primary: "Remember passphrase".to_owned(),
            busy: "Checking the passphrase\u{2026}".to_owned(),
        };
        let mut outcome = None;
        let asked = passphrase_dialog::ask(session, dialog, Some(id), &request, |answer| {
            match save_passphrase(session, id, machine, scratch_dir, &answer.passphrase) {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => Step::Retry(Retry {
                    field: Field::Passphrase,
                    message: "That isn't this database's passphrase.".to_owned(),
                }),
                result => {
                    outcome = Some(result);
                    Step::Done
                }
            }
        });
        match (asked, outcome) {
            (Asked::Done, Some(result)) => result,
            _ => Err(CommandError::passphrase_canceled()),
        }
    }

    /// Upgrades the database waiting under `awaiting_id` after backing it up,
    /// and opens it (009 FR-011 to FR-017). The database waits again for a
    /// retry when the backup can't be made at its location or in
    /// `backup_folder`, the folder the user chose for this one backup
    /// (009 FR-012). The passphrase kept for the keyring is saved now.
    pub fn upgrade_database(
        session: &Session,
        machine: &MachineSettings,
        awaiting_id: u64,
        backup_folder: Option<&Path>,
    ) -> Result<DatabaseStatus, CommandError> {
        let upgraded = crate::session::upgrade::upgrade_database(
            session,
            machine,
            awaiting_id,
            backup_folder,
        )?;
        if let Some(passphrase) = &upgraded.save_passphrase
            && let Some(path) = session.open_path()
            && let Some(id) = open_database_id(session)
        {
            save_for(machine, &path, &id, passphrase);
        }
        database_status(session, machine)
    }

    /// [`upgrade_database`] with the backup in the folder the user picked in
    /// `choose_upgrade_backup_folder` for the database waiting under
    /// `awaiting_id`, held under `folder_token`, or, without one, at its
    /// backup location. A token that isn't a held answer for that database is
    /// refused with a fixed `VALIDATION_ERROR`. The answer is used once:
    /// after a backup that couldn't be made there, the user picks again.
    pub fn upgrade_database_chosen(
        session: &Session,
        machine: &MachineSettings,
        awaiting_id: u64,
        folder_token: Option<&str>,
    ) -> Result<DatabaseStatus, CommandError> {
        let folder = match folder_token {
            Some(token) => {
                let id = SessionId::from_request(awaiting_id).ok_or_else(not_picked)?;
                Some(session.take_pick(id, PickKind::UpgradeBackupFolder, token)?)
            }
            None => None,
        };
        upgrade_database(session, machine, awaiting_id, folder.as_deref())
    }

    /// `cancel_upgrade` (009 FR-010, FR-016): drops the database waiting under
    /// `awaiting_id`, or stops its backup; nothing once the upgrade has
    /// started, or for an id that isn't current.
    pub fn cancel_upgrade(session: &Session, awaiting_id: u64) -> Result<(), CommandError> {
        crate::session::upgrade::cancel_upgrade(session, awaiting_id)
    }

    /// Saves `passphrase` in the keyring for the database `database_id`,
    /// listed at `path`, and records whether that worked. A failure is
    /// logged, not reported: the database is open either way.
    pub(crate) fn save_for(
        machine: &MachineSettings,
        path: &Path,
        database_id: &str,
        passphrase: &Passphrase,
    ) -> bool {
        let saved = machine.keyring().save(database_id, passphrase).is_ok();
        machine.set_passphrase_saved(path, database_id, saved);
        saved
    }

    /// Replaces the passphrase saved for the database at `path`, if one is,
    /// with `passphrase`, the one it opens with now: after a passphrase
    /// change (003 FR-018) or a restore (003 research.md §8). Returns whether one is
    /// saved afterwards.
    pub(crate) fn refresh_saved(
        machine: &MachineSettings,
        path: &Path,
        database_id: &str,
        passphrase: &Passphrase,
    ) -> bool {
        let was_saved = machine.recent_entry(path).is_some_and(|entry| {
            entry.passphrase_saved && entry.database_id.as_deref() == Some(database_id)
        });
        was_saved && save_for(machine, path, database_id, passphrase)
    }

    /// Whether this computer knows of backups of the database at `path`,
    /// from its recent entry's cached folder and id, since the file itself
    /// may not open.
    fn has_backups(machine: &MachineSettings, path: &Path) -> bool {
        machine
            .recent()
            .into_iter()
            .find(|entry| entry.path == path)
            .and_then(|entry| Some((entry.backup_folder?, entry.database_id?)))
            .and_then(|(folder, id)| backups::list(&folder, &id).ok())
            .is_some_and(|listed| !listed.is_empty())
    }

    /// Closes the open database or switches away from it (003 FR-010). The
    /// frontend has already dealt with unsaved changes.
    pub fn close_database(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        reason: CloseReason,
    ) -> Result<CloseOutcome, CommandError> {
        if !matches!(reason, CloseReason::Closed | CloseReason::Switched) {
            return Err(CommandError::validation(
                "A database can only be closed or switched from here.",
                [("reason".to_owned(), "Use closed or switched.".to_owned())].into(),
            ));
        }
        lifecycle::close_normal(session, id, machine, reason)
    }

    /// Takes `path` off this computer's recent list, and forgets its saved
    /// passphrase (003 FR-018). The database file is never touched (003 FR-012,
    /// US2-5).
    pub fn remove_recent_database(machine: &MachineSettings, path: &str) -> RecentRemoved {
        let removed = machine.remove_recent(Path::new(path));
        if let Some(entry) = removed.filter(|entry| entry.passphrase_saved)
            && let Some(id) = entry.database_id
        {
            // Logged by the keyring; the entry is off the list either way.
            if machine.keyring().forget(&id).is_ok() {
                machine.clear_passphrase_saved(&id);
            }
        }
        RecentRemoved { removed: true }
    }

    /// This computer's way of opening a document (007 FR-011); no database
    /// need be open.
    pub fn get_document_opening(machine: &MachineSettings) -> DocumentOpening {
        machine.document_opening()
    }

    /// Sets this computer's way of opening a document (007 FR-011, FR-012).
    /// Choosing `External` while it is `Preview` asks first, and Cancel
    /// leaves it unchanged; every other change is made without asking; the
    /// current value is a no-op. The answer is not the session's: it never
    /// sets `external_open_confirmed` (007 US3-2). A change to `External` clears
    /// an earlier yes in the open database (007 research.md §17, amended
    /// 2026-10-07), so the next open asks once with the "won't be asked
    /// again" line (007 US3-3). No database need be open: `session` is touched
    /// only if one is. While the dialog is up the idle clock waits for it
    /// (007 research.md §16).
    pub fn set_document_opening(
        session: &Session,
        machine: &MachineSettings,
        consent: &dyn Consent,
        value: DocumentOpening,
    ) -> DocumentOpeningChanged {
        if machine.document_opening() == value {
            return DocumentOpeningChanged { changed: false };
        }
        if value == DocumentOpening::External {
            let answer = {
                let _paused = session.is_open().then(|| IdlePause::new(session));
                consent.ask(ConsentRequest::Setting)
            };
            if answer == ConsentAnswer::Cancel {
                return DocumentOpeningChanged { changed: false };
            }
        }
        machine.set_document_opening(value);
        if value == DocumentOpening::External {
            // `DATABASE_CLOSED` only means there is no earlier yes to clear.
            let _ = session.inspect_mut(session.current_id(), |open| {
                open.external_open_confirmed = false;
                Ok(())
            });
        }
        DocumentOpeningChanged { changed: true }
    }

    /// Saves the open database's passphrase in this computer's keyring
    /// (003 FR-017), once it is proved to be the one the file opens with,
    /// against its first page (003 research.md §1a), typed in the native
    /// dialog that says what that gives away (`save_passphrase_typed`).
    /// `scratch_dir` takes the page-1 probe.
    pub fn save_passphrase(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        scratch_dir: &Path,
        passphrase: &Passphrase,
    ) -> Result<PassphraseSaved, CommandError> {
        if !machine.keyring().is_available() {
            return Err(CommandError::keyring_unavailable());
        }
        let (path, database_id) = session.inspect(id, |open| {
            match db::verify_passphrase(&open.conn, passphrase, scratch_dir) {
                Ok(true) => Ok((open.path.clone(), open.database_id.clone())),
                Ok(false) => Err(CommandError::passphrase_incorrect(None, None)
                    .on_field("passphrase", "That isn't this database's passphrase.".to_owned())),
                Err(err) => {
                    log::error!("could not check the passphrase to save: {}", err.for_log());
                    Err(CommandError::new("INTERNAL_ERROR", "The passphrase couldn't be checked."))
                }
            }
        })?;
        machine.keyring().save(&database_id, passphrase)?;
        machine.set_passphrase_saved(&path, &database_id, true);
        Ok(PassphraseSaved { passphrase_saved: true })
    }

    /// Deletes the passphrase saved for the database at `path`, or for the
    /// open one (003 FR-018). `KEYRING_UNAVAILABLE`, with nothing changed, when
    /// the keyring can't be reached to delete it.
    pub fn forget_saved_passphrase(
        session: &Session,
        machine: &MachineSettings,
        target: Target<'_>,
    ) -> Result<PassphraseSaved, CommandError> {
        let database_id = match target {
            Target::At(path) => {
                machine.recent_entry(Path::new(path)).and_then(|entry| entry.database_id)
            }
            Target::Open(id) => session.inspect(id, |open| Ok(Some(open.database_id.clone())))?,
        };
        // The mark is cleared under every path the database is listed at.
        if let Some(id) = database_id {
            machine.keyring().forget(&id)?;
            machine.clear_passphrase_saved(&id);
        }
        Ok(PassphraseSaved { passphrase_saved: false })
    }

    /// Points an unavailable recent entry at where the user found its file
    /// (003 FR-012), keeping everything else about it. A `new_path` that names
    /// a server or a device is taken only as the user's own pick in
    /// `choose_database_file`, which this takes, and is refused before
    /// anything looks at it otherwise.
    pub fn locate_database(
        session: &Session,
        machine: &MachineSettings,
        path: &str,
        new_path: &str,
        reach: &Reach,
    ) -> Result<RecentDatabase, CommandError> {
        let new_path = Path::new(new_path);
        if is_server_or_device(new_path) {
            session
                .take_pick_at(SessionId::NONE, PickKind::DatabaseFile, new_path)
                .map_err(|_| not_a_local_path())?;
        }
        let new_path = reach.check(new_path, Need::DatabaseFolder)?;
        machine
            .locate_recent(Path::new(path), &new_path)
            .map(|entry| recent_database(entry, reach))
            .ok_or_else(|| CommandError::not_found("That database isn't in the recent list."))
    }

    /// The open database as the frontend needs it.
    pub fn database_status(
        session: &Session,
        machine: &MachineSettings,
    ) -> Result<DatabaseStatus, CommandError> {
        // The frontend asks which session is open: whatever is.
        session.inspect(session.current_id(), |open| status(open, machine, session.reach()))
    }

    pub(crate) fn status(
        open: &OpenDatabase,
        machine: &MachineSettings,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        let note_dismissed: bool = open
            .conn
            .query_row("SELECT disk_encryption_note_dismissed FROM app_state", [], |row| row.get(0))
            .map_err(CommandError::from_db)?;
        let passphrase_saved =
            machine.recent().iter().any(|entry| entry.path == open.path && entry.passphrase_saved);
        Ok(DatabaseStatus {
            session_id: open.session_id,
            path: open.path.to_string_lossy().into_owned(),
            name: open.name.clone(),
            passphrase_saved,
            keyring_available: machine.keyring().is_available(),
            screen_lock_supported: crate::platform::screen_lock_supported(),
            flatpak: reach.is_flatpak(),
            settings: collection_settings(machine, open, reach)?,
            pending_changes: pending::summary(&open.conn)?,
            notes: DatabaseNotes { disk_encryption: !note_dismissed, ..open.notes.clone() },
        })
    }

    /// The backup and lock settings kept in the database, with the backup
    /// folder resolved on this computer: a custom one only if it was chosen
    /// here (code scanning alert
    /// paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder). A backup
    /// folder out of reach is `available: false` with the reason (011 FR-004),
    /// judged without touching it.
    pub fn collection_settings(
        machine: &MachineSettings,
        open: &OpenDatabase,
        reach: &Reach,
    ) -> Result<CollectionSettings, CommandError> {
        let database_path = open.path.as_path();
        open.conn
            .query_row(
                "SELECT backups_enabled, backup_keep_count, backup_location, idle_lock_enabled,
                    idle_lock_minutes, lock_on_screen_lock, value_review_months,
                    verification_review_months
             FROM collection_settings",
                [],
                |row| {
                    let stored: String = row.get(2)?;
                    let location = machine.backup_location(&open.database_id, &stored);
                    let folder = backups::resolve_folder(database_path, location);
                    let out_of_reach = reach.check(&folder, Need::BackupFolder).is_err();
                    let (kind, exists) = if location == "default" {
                        // Made at the first backup, beside the database.
                        (BackupLocationKind::Default, folder.is_dir() || database_path.exists())
                    } else {
                        (BackupLocationKind::Custom, folder.is_dir())
                    };
                    Ok(CollectionSettings {
                        backups: BackupSettings {
                            enabled: row.get(0)?,
                            keep_count: row.get(1)?,
                            location: BackupLocation {
                                kind,
                                path: folder.to_string_lossy().into_owned(),
                                available: exists && !out_of_reach,
                                unavailable_reason: out_of_reach
                                    .then_some(UnavailableReason::OutOfReach),
                                chosen_elsewhere: location != stored,
                            },
                        },
                        lock: LockSettings {
                            idle_enabled: row.get(3)?,
                            idle_minutes: crate::models::database::idle_minutes_in_range(
                                row.get(4)?,
                            ),
                            on_screen_lock: row.get(5)?,
                        },
                        review: ReviewPeriods {
                            value_months: row.get(6)?,
                            verification_months: row.get(7)?,
                        },
                    })
                },
            )
            .map_err(CommandError::from_db)
    }

    /// Dismisses a note for good (`diskEncryption`, 003 FR-008) or for this
    /// session. Dismissing is housekeeping, not a change to back up.
    pub fn dismiss_note(
        session: &Session,
        id: SessionId,
        note: NoteKind,
    ) -> Result<(), CommandError> {
        match note {
            NoteKind::DiskEncryption => session.write_housekeeping(id, |conn| {
                conn.execute("UPDATE app_state SET disk_encryption_note_dismissed = 1", [])
                    .map(|_| ())
                    .map_err(CommandError::from_db)
            }),
            // Session-only notes, shown until dismissed in this session.
            NoteKind::OpenedBackup => session.inspect_mut(id, |open| {
                open.notes.opened_backup = None;
                Ok(())
            }),
            NoteKind::Restored => session.inspect_mut(id, |open| {
                open.notes.restored_with_passphrase_of = None;
                open.notes.damaged_file_kept_at = None;
                Ok(())
            }),
            // 009 FR-017: once, after an open or a restore that upgraded it.
            NoteKind::Upgraded => session.inspect_mut(id, |open| {
                open.notes.upgraded = None;
                Ok(())
            }),
        }
    }

    /// [`update_backup_settings`] with the location the settings dialog chose:
    /// the default, the one saved now, or the folder the user picked in
    /// `choose_backup_folder` for session `id`, held under its token. A token
    /// that isn't a held answer is refused with a fixed `VALIDATION_ERROR`.
    /// A save that fails, or waits for the question about the backups at the
    /// old location, puts the answer back, so the dialog can send it again.
    pub fn update_backup_settings_chosen(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        choice: BackupSettingsChoice,
        reach: &Reach,
    ) -> Result<BackupSettingsSaved, CommandError> {
        let mut picked = None;
        let location = match choice.location {
            BackupLocationChoice::Default => BackupLocationInput::Default,
            BackupLocationChoice::Current => BackupLocationInput::Saved,
            BackupLocationChoice::Chosen { token } => {
                let folder = session.take_pick(id, PickKind::BackupFolder, &token)?;
                let path = folder.to_string_lossy().into_owned();
                picked = Some((token, folder));
                BackupLocationInput::Custom { path }
            }
        };
        let input = BackupSettingsInput {
            enabled: choice.enabled,
            keep_count: choice.keep_count,
            location,
            existing_backups: choice.existing_backups,
        };
        let result = update_backup_settings(session, id, machine, &input, reach);
        if result.is_err()
            && let Some((token, folder)) = picked
        {
            session.put_back_pick(id, PickKind::BackupFolder, token, folder);
        }
        result
    }

    /// What `update_backup_settings` is sent.
    pub struct BackupSettingsChoice {
        pub enabled: bool,
        pub keep_count: i64,
        pub location: BackupLocationChoice,
        pub existing_backups: Option<ExistingBackupsChoice>,
    }

    /// Saves the backup settings (003 FR-024, FR-026), a change to the
    /// collection (003 FR-025). Lowering the number kept deletes nothing now:
    /// the next backup rotates.
    ///
    /// A changed location (its resolved folder, however spelled) with
    /// backups of the database at the old one saves nothing until
    /// `existing_backups` says what to do with them (003 research.md §22):
    /// `leave` saves; `delete` deletes them as "delete all backups" does and
    /// saves only when every one went; `move` checks the new folder and its
    /// space, saves, then moves them. An old folder that can't be read
    /// allows only `leave`. The recent entry's cached backup folder follows
    /// every save.
    ///
    /// Inside a Flatpak a changed custom location out of reach is refused
    /// before the question about existing backups, with nothing saved or made:
    /// as a `VALIDATION_ERROR` on the location field, or, with the backups to
    /// `move`, as `BACKUP_LOCATION_UNAVAILABLE` with the reason `outOfReach`
    /// (011 FR-004, 011 US1-8). The stored location is the host path of a
    /// Documents-portal one that is within reach. A location left as it was
    /// is not checked: saving the other settings writes nothing there.
    pub fn update_backup_settings(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        input: &BackupSettingsInput,
        reach: &Reach,
    ) -> Result<BackupSettingsSaved, CommandError> {
        let chosen = validate_backup_settings_input(input)?;
        let (database_path, database_id, saved_location) = session.inspect(id, |open| {
            let saved: String = open
                .conn
                .query_row("SELECT backup_location FROM collection_settings", [], |row| row.get(0))
                .map_err(CommandError::from_db)?;
            Ok((open.path.clone(), open.database_id.clone(), saved))
        })?;
        // The location as this computer uses it: one the file arrived with is
        // not (code scanning alert
        // paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder).
        let old_location = machine.backup_location(&database_id, &saved_location).to_owned();
        let old_folder = backups::resolve_folder(&database_path, &old_location);
        let chosen_here = chosen.is_some();
        let mut location = chosen.unwrap_or_else(|| saved_location.clone());
        let mut new_folder = if chosen_here {
            backups::resolve_folder(&database_path, &location)
        } else {
            old_folder.clone()
        };
        if location != "default" && !backups::same_path(&old_folder, &new_folder) {
            match reach.check(&new_folder, Need::BackupFolder) {
                Ok(usable) => {
                    new_folder = usable;
                    location = new_folder.to_string_lossy().into_owned();
                }
                Err(_) if input.existing_backups == Some(ExistingBackupsChoice::Move) => {
                    return Err(CommandError::backup_location_unavailable(
                        &new_folder,
                        LocationProblem::OutOfReach.as_reason(),
                    ));
                }
                Err(refusal) => {
                    let message = refusal.message.clone();
                    return Err(CommandError::validation(
                        "Check the backup settings.",
                        [("location".to_owned(), message)].into(),
                    ));
                }
            }
        }
        let change = LocationChange {
            id,
            input,
            location: &location,
            chosen_here,
            database_id: &database_id,
            folder: &new_folder,
            database_path: &database_path,
            reach,
        };
        let saved = |settings, existing_backups| BackupSettingsSaved { settings, existing_backups };
        if backups::same_path(&old_folder, &new_folder) {
            return Ok(saved(change.save(session, machine)?, None));
        }

        // The default folder sits beside the open database, so it is only
        // missing when no backup has been made yet; a custom one that is
        // missing is on a drive that isn't there.
        let listed = if old_location != "default" && !old_folder.is_dir() {
            None
        } else {
            backups::list(&old_folder, &database_id).ok()
        };
        let Some(listed) = listed else {
            return match input.existing_backups {
                Some(ExistingBackupsChoice::Leave) => {
                    Ok(saved(change.save(session, machine)?, Some(ExistingBackupsOutcome::Leave)))
                }
                _ => Err(CommandError::old_backup_location_unavailable(&old_folder)),
            };
        };
        if listed.is_empty() {
            return Ok(saved(change.save(session, machine)?, None));
        }
        match input.existing_backups {
            None => Err(CommandError::backups_at_old_location(
                &old_folder,
                listed.len() as u64,
                listed.iter().map(|backup| backup.size_bytes).sum(),
            )),
            Some(ExistingBackupsChoice::Leave) => {
                Ok(saved(change.save(session, machine)?, Some(ExistingBackupsOutcome::Leave)))
            }
            Some(ExistingBackupsChoice::Delete) => {
                let deleted = delete_backups_in(session, &old_folder, &database_id)?;
                if !deleted.failed_paths.is_empty() {
                    return Err(CommandError::backups_not_all_deleted(
                        deleted.deleted_count,
                        &deleted.failed_paths,
                    ));
                }
                let outcome =
                    ExistingBackupsOutcome::Delete { deleted_count: deleted.deleted_count };
                Ok(saved(change.save(session, machine)?, Some(outcome)))
            }
            Some(ExistingBackupsChoice::Move) => {
                let new_is_default = location == "default";
                move_existing(
                    session,
                    machine,
                    &change,
                    &database_id,
                    &old_folder,
                    &new_folder,
                    new_is_default,
                )
            }
        }
    }

    /// The backup settings a save writes.
    struct LocationChange<'a> {
        id: SessionId,
        input: &'a BackupSettingsInput,
        /// As `backup_location` stores it.
        location: &'a str,
        /// The user chose `location` now, on this computer, so it is recorded
        /// as chosen here; otherwise it is the saved one, kept as it was.
        chosen_here: bool,
        database_id: &'a str,
        /// Where backups go on this computer after the save.
        folder: &'a Path,
        database_path: &'a Path,
        reach: &'a Reach,
    }

    impl LocationChange<'_> {
        /// Saves the settings through `session.write`, so a take-over is
        /// found first, and points the recent entry at the new folder.
        fn save(
            &self,
            session: &Session,
            machine: &MachineSettings,
        ) -> Result<CollectionSettings, CommandError> {
            session.write(self.id, |conn| {
                conn.execute(
                    "UPDATE collection_settings
                     SET backups_enabled = ?1, backup_keep_count = ?2, backup_location = ?3",
                    rusqlite::params![self.input.enabled, self.input.keep_count, self.location],
                )
                .map(|_| ())
                .map_err(CommandError::from_db)
            })?;
            if self.chosen_here {
                machine.set_backup_location_chosen(self.database_id, self.location);
            }
            machine.set_backup_folder(self.database_path, self.folder);
            session.inspect(self.id, |open| collection_settings(machine, open, session.reach()))
        }
    }

    /// Moves the backups at the old location to the new one (003 FR-026,
    /// research.md §22): the new folder is checked for availability and
    /// room first, with nothing saved if it fails; then the settings are
    /// saved, and kept whatever happens to the move, which runs as the
    /// `moveBackups` operation.
    fn move_existing(
        session: &Session,
        machine: &MachineSettings,
        change: &LocationChange,
        database_id: &str,
        old_folder: &Path,
        new_folder: &Path,
        new_is_default: bool,
    ) -> Result<BackupSettingsSaved, CommandError> {
        backups::check_location(new_folder, new_is_default, Need::BackupFolder, change.reach)
            .map_err(|problem| {
                CommandError::backup_location_unavailable(new_folder, problem.as_reason())
            })?;
        let plan = backups::plan_move(old_folder, new_folder, database_id)
            .map_err(|_| CommandError::old_backup_location_unavailable(old_folder))?;
        disk_space::check_room_for_copy(plan.bytes(), new_folder)?;
        let operation = session.operations().begin(OperationKind::MoveBackups, None)?;
        operation.record_folder(old_folder);
        let settings = change.save(session, machine)?;

        let events = session.events();
        let moved = backups::move_backups(MoveJob {
            machine,
            database_path: change.database_path,
            database_id,
            from: old_folder,
            to: new_folder,
            plan: &plan,
            cancel: &|| operation.is_canceled(),
            progress: &mut |processed, total| {
                events.emit(
                    "backups_move:progress",
                    json!({
                        "processed": processed,
                        "total": total,
                        "showNow": backups::shows_progress_at_once(total),
                    }),
                );
            },
            not_yet_moved: &|count| operation.record_done(count),
        });
        if moved.stopped {
            return Err(CommandError::move_stopped(moved.left_behind, old_folder));
        }
        let left_behind = moved.reason.map(|reason| LeftBehind {
            count: moved.left_behind,
            folder: old_folder.to_string_lossy().into_owned(),
            reason,
        });
        Ok(BackupSettingsSaved {
            settings,
            existing_backups: Some(ExistingBackupsOutcome::Move {
                moved_count: moved.moved,
                left_behind,
            }),
        })
    }

    /// Stops the backup the current close is making (003 FR-027). Its partial
    /// file is removed and the changes stay waiting. Anything else running
    /// is left alone.
    pub fn skip_backup(operations: &Operations) {
        if operations.running_kind() == Some(OperationKind::Backup) {
            operations.stop_running();
        }
    }

    /// Saves the lock settings (003 FR-034, FR-038), a change to the collection
    /// (003 FR-025). They take effect at once: the idle time starts again.
    pub fn update_lock_settings(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        input: &LockSettingsInput,
    ) -> Result<CollectionSettings, CommandError> {
        validate_lock_settings_input(input)?;
        session.write(id, |conn| {
            conn.execute(
                "UPDATE collection_settings
                 SET idle_lock_enabled = ?1, idle_lock_minutes = ?2, lock_on_screen_lock = ?3",
                rusqlite::params![input.idle_enabled, input.idle_minutes, input.on_screen_lock],
            )
            .map(|_| ())
            .map_err(CommandError::from_db)
        })?;
        let settings = LockSettings {
            idle_enabled: input.idle_enabled,
            idle_minutes: input.idle_minutes,
            on_screen_lock: input.on_screen_lock,
        };
        session.inspect_mut(id, |open| {
            open.lock_settings = settings.clone();
            Ok(())
        })?;
        session.idle().start(settings, session.clock().now().timestamp());
        session.inspect(id, |open| collection_settings(machine, open, session.reach()))
    }

    /// Saves the review periods (023 FR-013), a change to the collection, as
    /// the lock settings are (003 FR-025).
    pub fn update_review_settings(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        input: &ReviewSettingsInput,
    ) -> Result<CollectionSettings, CommandError> {
        validate_review_settings_input(input)?;
        session.write(id, |conn| {
            conn.execute(
                "UPDATE collection_settings
                 SET value_review_months = ?1, verification_review_months = ?2",
                rusqlite::params![input.value_months, input.verification_months],
            )
            .map(|_| ())
            .map_err(CommandError::from_db)
        })?;
        session.inspect(id, |open| collection_settings(machine, open, session.reach()))
    }

    /// "Lock now" (003 FR-033, FR-035): `draft`, the form's unsaved input, is
    /// kept as pending changes, then the database closes as a lock. No
    /// confirmation.
    pub fn lock_database(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        draft: Option<Draft>,
    ) -> Result<CloseOutcome, CommandError> {
        // Seen by an open or restore that installs a database after it.
        session.note_lock(CloseReason::LockedByUser);
        lifecycle::lock(session, id, machine, CloseReason::LockedByUser, draft)
    }

    /// Mirrors the open form's unsaved input into memory, for a lock the
    /// backend starts on its own (003 research.md §16). `None` clears it.
    pub fn stage_pending_changes(
        session: &Session,
        id: SessionId,
        draft: Option<Draft>,
    ) -> Result<(), CommandError> {
        pending::stage(session, id, draft)
    }

    /// Moves the pending changes along: resume, opened, notOpened or discard
    /// (003 FR-039; 008 FR-003, contracts/tauri-commands.md).
    pub fn resolve_pending_changes(
        session: &Session,
        id: SessionId,
        action: PendingAction,
    ) -> Result<PendingResolved, CommandError> {
        pending::resolve(session, id, action)
    }

    /// Input to the application's windows restarts the idle time (003 FR-035).
    pub fn note_activity(session: &Session) {
        session.idle().note_activity(session.clock().now().timestamp());
    }

    /// A native file or folder dialog opened or closed: the idle clock
    /// pauses while it is open (003 research.md §15).
    pub fn set_idle_paused(session: &Session, reason: IdlePauseReason, paused: bool) {
        session.idle().set_paused(reason, paused, session.clock().now().timestamp());
    }
}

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
/// holds it while nothing is open, so `open_database` takes it even where it
/// takes no path the page names (a server's or a device's). `None` when the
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
    idle_enabled: bool,
    idle_minutes: i64,
    on_screen_lock: bool,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<CollectionSettings, CommandError> {
    ops::update_lock_settings(
        &session.session,
        session.id,
        &machine,
        &LockSettingsInput { idle_enabled, idle_minutes, on_screen_lock },
    )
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

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::Path;

    use super::ops::folder_error;

    /// A folder that can't be made because the disk is full says so
    /// (issue #110), rather than "couldn't create this folder" on the field.
    #[test]
    fn a_folder_that_cannot_be_made_for_lack_of_room_says_the_disk_is_full() {
        let folder = Path::new("/somewhere/HoploDex");
        #[cfg(unix)]
        let code = 28;
        #[cfg(windows)]
        let code = 112;
        let full = folder_error(folder, &io::Error::from_raw_os_error(code));
        assert_eq!(full.code, "DISK_FULL");
        assert!(full.message.contains("Free some space"), "{}", full.message);
        let denied = folder_error(folder, &io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(denied.code, "VALIDATION_ERROR");
    }
}
