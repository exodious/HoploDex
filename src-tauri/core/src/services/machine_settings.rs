//! `machine.json`: what this computer (this OS account) keeps about
//! databases, and nothing more (003 FR-013, research.md §6, §11; 003 data-model.md
//! "Machine-local"). It holds paths, names and times only, never collection
//! data or secrets. The config directory is always passed in, so tests and
//! tools use throwaway ones.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::db::{now_utc, random_hex};
use crate::models::appearance::{Appearance, Zoom, ZoomStep};
use crate::models::database::{
    ChooserNotice, IDLE_MINUTES, LockSettings, PASSPHRASE_PERIOD_DAYS, PassphraseTerm,
};
use crate::models::document_opening::DocumentOpening;
use crate::models::troubleshooting_log::LogChoice;
use crate::services::keyring::Keyring;
use crate::services::passphrase::Passphrase;
use crate::services::scratch;
use crate::services::secure_delete::{secure_delete_dir, secure_delete_file};

const FILE_NAME: &str = "machine.json";
const VERSION: u32 = 1;
/// `app_state.open_machine_name` holds at most this many characters.
const MAX_DISPLAY_NAME_CHARS: usize = 255;

/// This computer as the open marker records it (003 FR-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineIdentity {
    /// 32 hex digits, random on first run.
    pub id: String,
    /// The host name, shown to someone on another computer.
    pub display_name: String,
}

/// No time is written as `""`, not left out: 0.2.0 and earlier need a string
/// there and would set the whole file aside (009 research.md §15).
mod blank_when_never {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(time: &Option<String>, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(time.as_deref().unwrap_or_default())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
        Ok(Some(String::deserialize(from)?).filter(|time| !time.is_empty()))
    }
}

/// One entry of the recent-databases list (003 FR-012).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    pub path: PathBuf,
    /// The file name without its extension, refreshed at each open.
    pub name: String,
    /// UTC ISO-8601. `None` for a database listed without having been opened
    /// (037 FR-012).
    #[serde(default, with = "blank_when_never")]
    pub last_opened_at: Option<String>,
    /// Cached at each open, and by the export that made the database.
    pub database_id: Option<String>,
    /// Resolved and cached with `database_id`, for restoring a database that
    /// no longer opens.
    pub backup_folder: Option<PathBuf>,
    /// The folder this computer's copy of the database exchanges changes
    /// through (042 data-model.md). Only ever set from a folder the person
    /// picked, never in the database or a changes file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange_folder: Option<PathBuf>,
    /// 003 FR-017. The passphrase itself is only ever in the keyring.
    pub passphrase_saved: bool,
    /// When this computer last saved the passphrase in the keyring, UTC
    /// ISO-8601, kept only while a passphrase period is chosen (044 FR-004).
    #[serde(default, deserialize_with = "lenient_time", skip_serializing_if = "Option::is_none")]
    pub passphrase_saved_at: Option<String>,
    /// The file's modification time, UTC ISO-8601 to the millisecond, when
    /// this computer last closed it (003 FR-040). `None` while it is open here
    /// or after it ended without a close (a crash), after a close that found
    /// it out of reach or taken over, and after the entry is re-located:
    /// then nothing is said about changes made elsewhere.
    #[serde(default)]
    pub left_modified_at: Option<String>,
    /// Set when the user re-located the entry and cleared at the next open:
    /// until the database has opened at this path, nothing says the file
    /// there is the one its id and backup folder were cached from, so a
    /// damaged restore won't replace it (SECURITY: issue #62).
    #[serde(default)]
    pub located: bool,
    /// Set with `located` when the user picked the new path in the file
    /// chooser Rust opened. Versions before this took a path the page named.
    #[serde(default)]
    pub picked: bool,
}

impl RecentEntry {
    /// Whether the page may have named `path`, so nothing looks it up: a
    /// look-up can contact a host named in the path (code scanning alert
    /// paths/cwe-73/src-tauri/src/session/grants.rs#is_server_or_device).
    pub fn may_be_page_named(&self) -> bool {
        self.located && !self.picked
    }
}

/// The backups this computer made of the database `database_id` at
/// `database_path`, by file name, less those rotation deleted. Only these
/// rotate: a name shows only 8 digits of an id, and a file can store any id,
/// so a database at another path never takes them for its own (code scanning
/// alert database-files/cwe-639/src-tauri/src/services/backups.rs#rotate).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeBackups {
    pub database_path: PathBuf,
    pub database_id: String,
    pub file_names: Vec<String>,
}

impl MadeBackups {
    fn is(&self, path: &Path, database_id: &str) -> bool {
        self.database_path == path && self.database_id == database_id
    }
}

/// The modification time of the file at `path`, as `left_modified_at`
/// records it, or `None` when it can't be read. Only `stat`s the file, so
/// it is safe on a database this process holds open.
pub fn modified_at(path: &Path) -> Option<String> {
    let modified = fs::metadata(path).and_then(|meta| meta.modified()).ok()?;
    let modified = jiff::Timestamp::try_from(modified).ok()?;
    Some(modified.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
}

/// A backup that was being written when HoploDex stopped (003 research.md §7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfinishedBackup {
    pub database_path: PathBuf,
    pub partial_path: PathBuf,
    pub started_at: String,
    /// The backup made before an upgrade (009 research.md §6). The launch
    /// sweep removes its partial file without a chooser notice: an
    /// interrupted upgrade is not reported (009 FR-015). A file written
    /// before this field existed reads as `false`.
    #[serde(default)]
    pub before_upgrade: bool,
}

/// A move of backups to a new location that was under way when HoploDex
/// stopped (003 research.md §22).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfinishedBackupMove {
    pub database_path: PathBuf,
    pub database_id: String,
    /// The old location, where the backups not yet moved still are.
    pub from_folder: PathBuf,
    /// The copy being made, if a backup was being copied rather than linked.
    pub partial_path: Option<PathBuf>,
}

/// The PDF preview hold (007 FR-003a, research.md §7, §17): the macOS watch caught
/// a copy of a document. Paths and a version only, never a document's name or
/// content.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPreviewHold {
    /// The HoploDex version during which a copy was caught. While it equals
    /// the running version, PDF preview is off.
    #[serde(default)]
    pub version: Option<String>,
    /// Caught `WebKitPDFs-*` folders not yet confirmed gone.
    #[serde(default)]
    pub leftovers: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MachineFile {
    version: u32,
    machine_id: String,
    #[serde(default)]
    recent_databases: Vec<RecentEntry>,
    /// The backup locations the user chose on this computer for each database,
    /// by its id, as `collection_settings.backup_location` stores them. A
    /// location stored in a database is used only when it is one recorded
    /// here (code scanning alert
    /// paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder). Absent
    /// in a file an earlier version wrote, whose cached backup folders the load
    /// then checks once ([`forget_unchosen_backup_folders`]). A value this
    /// version can't read is absent too (009 research.md §15): nothing is then
    /// used but the default folders until chosen again.
    #[serde(default, deserialize_with = "lenient_backup_locations")]
    backup_locations: Option<BTreeMap<String, Vec<String>>>,
    /// Kept when a database leaves the recent list, so its backups still
    /// rotate when it is opened at that path again. A value this version can't
    /// read is empty (009 research.md §15): nothing rotates until recorded.
    #[serde(default, deserialize_with = "lenient_made_backups")]
    made_backups: Vec<MadeBackups>,
    #[serde(default)]
    unfinished_backup: Option<UnfinishedBackup>,
    #[serde(default)]
    unfinished_backup_move: Option<UnfinishedBackupMove>,
    /// Partial files of stopped backups not yet overwritten (003 FR-037), for
    /// the next launch to remove. Apart from `unfinished_backup`, which a later
    /// backup replaces.
    #[serde(default)]
    stopped_backups: Vec<PathBuf>,
    /// Read entry by entry (009 research.md §15): a notice this version
    /// doesn't know is dropped, not the whole file.
    #[serde(default, deserialize_with = "lenient_notices")]
    notices: Vec<ChooserNotice>,
    /// 007 FR-011. A file written before this field existed reads as Preview, so
    /// `VERSION` stays 1. A value this version doesn't know reads as Preview
    /// too (009 research.md §15).
    #[serde(default, deserialize_with = "lenient_document_opening")]
    document_opening: DocumentOpening,
    /// 007 FR-003a. `None` (JSON `null`) unless a hold or a leftover is recorded.
    #[serde(default)]
    pdf_preview_hold: Option<PdfPreviewHold>,
    /// 013 FR-002. Absent means follow the version's default. A value this
    /// version doesn't know reads as absent too (009 research.md §15).
    #[serde(
        default,
        deserialize_with = "lenient_troubleshooting_log",
        skip_serializing_if = "Option::is_none"
    )]
    troubleshooting_log: Option<LogChoice>,
    /// 013 FR-020: the notice has been queued on this computer.
    #[serde(default)]
    troubleshooting_log_notice_shown: bool,
    /// 043 FR-001, FR-002: how this computer locks, for every database. Absent
    /// until chosen, which reads as the defaults; a time that isn't one of
    /// [`IDLE_MINUTES`] or a value that can't be read is absent too (009
    /// research.md §15).
    #[serde(default, deserialize_with = "lenient_lock", skip_serializing_if = "Option::is_none")]
    lock: Option<LockSettings>,
    /// 043 FR-013: the notice that locking moved has been queued on this
    /// computer. A file an earlier version wrote lacks it, which is what asks
    /// for the notice; a new file has it.
    #[serde(default)]
    lock_notice_shown: bool,
    /// 044 FR-002: how long a saved passphrase may be used. Absent is Never,
    /// as is a value that can't be read or a period that isn't a choice.
    #[serde(
        default,
        deserialize_with = "lenient_passphrase_period",
        skip_serializing_if = "Option::is_none"
    )]
    passphrase_period: Option<PassphrasePeriod>,
    /// The page's color mode and layout, which the incognito main web view
    /// can't keep (code scanning alert `plaintext-lifetime/cwe-922`). A value
    /// this version can't read reads as the defaults (009 research.md §15).
    #[serde(default, deserialize_with = "crate::models::appearance::lenient")]
    appearance: Appearance,
    /// The main window's zoom (033 FR-006), which only the `zoom` command
    /// writes. A value that isn't a step reads as 100% (033 FR-007).
    #[serde(default, deserialize_with = "crate::models::appearance::lenient")]
    zoom: Zoom,
}

/// Reads `notices` one entry at a time (009 research.md §15): a file that a
/// later version wrote may hold a notice kind this version doesn't know, and
/// going back to this version must not cost the recent list. An entry that
/// doesn't parse is dropped and logged, without its contents.
fn lenient_notices<'de, D>(deserializer: D) -> Result<Vec<ChooserNotice>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let entries = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .enumerate()
        .filter_map(|(index, entry)| match serde_json::from_value(entry) {
            Ok(notice) => Some(notice),
            Err(_) => {
                log::warn!(
                    "dropped notice {index} of {FILE_NAME}: not a notice this version knows"
                );
                None
            }
        })
        .collect())
}

/// Reads `documentOpening`, with the default for a value this version doesn't
/// know (009 research.md §15).
fn lenient_document_opening<'de, D>(deserializer: D) -> Result<DocumentOpening, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_else(|_| {
        log::warn!("{FILE_NAME} names a way of opening documents this version doesn't know");
        DocumentOpening::default()
    }))
}

/// Reads `lock`, as absent for a value this version can't use: not an object
/// of this shape, or a time that isn't one of the choices (043 FR-002).
fn lenient_lock<'de, D>(deserializer: D) -> Result<Option<LockSettings>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<LockSettings>(value)
        .ok()
        .filter(|lock| IDLE_MINUTES.contains(&lock.idle_minutes)))
}

/// The period for saved passphrases, and since when it has been on (044
/// data-model.md).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PassphrasePeriod {
    days: u32,
    since: String,
}

/// Reads `passphrasePeriod`, as absent for a value this version can't use.
fn lenient_passphrase_period<'de, D>(deserializer: D) -> Result<Option<PassphrasePeriod>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<PassphrasePeriod>(value).ok().filter(|period| {
        PASSPHRASE_PERIOD_DAYS.contains(&period.days) && period.since.parse::<Timestamp>().is_ok()
    }))
}

/// Reads an optional time, as absent for anything that isn't one.
fn lenient_time<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().filter(|time| time.parse::<Timestamp>().is_ok()).map(str::to_owned))
}

/// Where `database_id` stands in the chosen period at `now`, whether or not
/// anything is marked as saved for it (044 FR-004, FR-005): counted from its
/// latest date under any path, or else from when the option was turned on.
fn term(file: &MachineFile, database_id: &str, now: Timestamp) -> Option<PassphraseTerm> {
    let period = file.passphrase_period.as_ref()?;
    let time = |text: &str| text.parse::<Timestamp>().ok();
    let start = file
        .recent_databases
        .iter()
        .filter(|entry| entry.database_id.as_deref() == Some(database_id))
        .filter_map(|entry| time(entry.passphrase_saved_at.as_deref()?))
        .max()
        .or_else(|| time(&period.since))?;
    let length = SignedDuration::from_hours(24 * i64::from(period.days));
    // A start over a day ahead means the clock was set back.
    let run_out = now.duration_since(start) >= length
        || start.duration_since(now) > SignedDuration::from_hours(24);
    let until = start.saturating_add(length).ok()?.to_string();
    Some(PassphraseTerm { days: period.days, until, run_out })
}

/// Reads `troubleshootingLog`, as absent for a value this version doesn't know.
fn lenient_troubleshooting_log<'de, D>(deserializer: D) -> Result<Option<LogChoice>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Reads `madeBackups`, as empty for a value this version can't read.
fn lenient_made_backups<'de, D>(deserializer: D) -> Result<Vec<MadeBackups>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Reads `backupLocations`, as absent for a value this version can't read.
fn lenient_backup_locations<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, Vec<String>>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn update_file(path: &Path, file: &Mutex<MachineFile>, change: impl FnOnce(&mut MachineFile)) {
    let mut file = file.lock().expect("machine settings mutex poisoned");
    change(&mut file);
    if let Err(err) = write_atomically(path, &file) {
        log::error!("could not write {}: {err}", crate::logging::place(path));
    }
}

impl MachineFile {
    fn fresh() -> io::Result<Self> {
        Ok(Self {
            version: VERSION,
            machine_id: random_hex(16).map_err(io::Error::other)?,
            recent_databases: Vec::new(),
            backup_locations: Some(BTreeMap::new()),
            made_backups: Vec::new(),
            unfinished_backup: None,
            unfinished_backup_move: None,
            stopped_backups: Vec::new(),
            notices: Vec::new(),
            document_opening: DocumentOpening::default(),
            pdf_preview_hold: None,
            troubleshooting_log: None,
            troubleshooting_log_notice_shown: false,
            lock: None,
            lock_notice_shown: true,
            passphrase_period: None,
            appearance: Appearance::default(),
            zoom: Zoom::default(),
        })
    }

    /// Whether this version can use the file: it is this version's layout, or
    /// a later one, read by the fields this version knows (009 research.md §15,
    /// the owner's decision of 2026-10-17: going back to an earlier release
    /// keeps the computer's recent list). An earlier layout (version 0) is
    /// not one this build wrote.
    fn is_valid(&self) -> bool {
        self.version >= VERSION
            && self.machine_id.len() == 32
            && self.machine_id.chars().all(|c| c.is_ascii_hexdigit())
    }
}

/// The loaded `machine.json`, kept as Tauri state. Every change is written
/// straight back, atomically. A write that fails is logged and not
/// reported: losing the recent list must never stop a database opening.
///
/// It also holds this computer's [`Keyring`], where the passphrases its
/// `passphraseSaved` flags stand for are kept (003 FR-017). A loaded one has the
/// keyring [`off`](Keyring::off), so tests and tools never reach the OS
/// keyring; the app gives it the real one with
/// [`with_keyring`](Self::with_keyring).
pub struct MachineSettings {
    path: PathBuf,
    file: Arc<Mutex<MachineFile>>,
    keyring: Keyring,
}

impl MachineSettings {
    /// Loads `machine.json` from `config_dir`, creating the directory and a
    /// new file with a new machine id when there is none. A corrupt or
    /// unreadable file, or one of an earlier version, is set aside as
    /// `machine.json.bad` and a new one started: that loses the recent list,
    /// and nothing else. A file of a later version is read by the fields this
    /// version knows (009 research.md §15); the first change written back
    /// keeps this version's `version` and drops the fields only a later one
    /// knows.
    pub fn load(config_dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(config_dir)?;
        let path = config_dir.join(FILE_NAME);
        let file = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<MachineFile>(&bytes) {
                Ok(mut file) if file.is_valid() => {
                    if file.version > VERSION {
                        // Not written back by the load. Whatever writes
                        // next is this version's layout, with only the
                        // fields it knows, so it says so.
                        log::info!(
                            "{} is version {}; reading the fields this version knows",
                            crate::logging::place(&path),
                            file.version
                        );
                        file.version = VERSION;
                    }
                    Some(file)
                }
                _ => None,
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let fresh = MachineFile::fresh()?;
                write_atomically(&path, &fresh)?;
                return Ok(Self {
                    path,
                    file: Arc::new(Mutex::new(fresh)),
                    keyring: Keyring::off(),
                });
            }
            Err(_) => None,
        };
        let mut file = match file {
            Some(file) => file,
            None => {
                log::warn!("{} is unreadable; starting a new one", crate::logging::place(&path));
                fs::rename(&path, config_dir.join(format!("{FILE_NAME}.bad")))?;
                let fresh = MachineFile::fresh()?;
                write_atomically(&path, &fresh)?;
                fresh
            }
        };
        forget_unchosen_backup_folders(&mut file);
        Ok(Self { path, file: Arc::new(Mutex::new(file)), keyring: Keyring::off() })
    }

    /// The same settings with `keyring` as this computer's keyring.
    pub fn with_keyring(self, keyring: Keyring) -> Self {
        Self { keyring, ..self }
    }

    pub fn keyring(&self) -> &Keyring {
        &self.keyring
    }

    fn lock(&self) -> MutexGuard<'_, MachineFile> {
        self.file.lock().expect("machine settings mutex poisoned")
    }

    /// Applies `change` and writes the file.
    fn update(&self, change: impl FnOnce(&mut MachineFile)) {
        update_file(&self.path, &self.file, change);
    }

    pub fn machine_id(&self) -> String {
        self.lock().machine_id.clone()
    }

    pub fn identity(&self) -> MachineIdentity {
        MachineIdentity { id: self.machine_id(), display_name: host_display_name() }
    }

    /// The recent list, most recent first.
    pub fn recent(&self) -> Vec<RecentEntry> {
        self.lock().recent_databases.clone()
    }

    /// Adds `path` to the top of the recent list, or moves it there and
    /// refreshes what an open learns about it. Whether a passphrase is saved
    /// for it is kept when it is still the same database: an entry the page
    /// re-located onto another database's file, or a backup opened directly,
    /// doesn't pass the mark on (003 FR-017).
    pub fn touch_recent(&self, path: &Path, name: &str, database_id: &str, backup_folder: &Path) {
        self.update(|file| {
            let passphrase_saved =
                file.recent_databases.iter().find(|entry| entry.path == path).is_some_and(
                    |entry| {
                        entry.passphrase_saved && entry.database_id.as_deref() == Some(database_id)
                    },
                );
            let same = file.recent_databases.iter().find(|entry| {
                entry.path == path && entry.database_id.as_deref() == Some(database_id)
            });
            let exchange_folder = same.and_then(|entry| entry.exchange_folder.clone());
            let passphrase_saved_at = same.and_then(|entry| entry.passphrase_saved_at.clone());
            file.recent_databases.retain(|entry| entry.path != path);
            file.recent_databases.insert(
                0,
                RecentEntry {
                    path: path.to_owned(),
                    name: name.to_owned(),
                    last_opened_at: Some(now_utc()),
                    database_id: Some(database_id.to_owned()),
                    backup_folder: Some(backup_folder.to_owned()),
                    exchange_folder,
                    passphrase_saved,
                    passphrase_saved_at,
                    left_modified_at: None,
                    located: false,
                    picked: false,
                },
            );
        });
    }

    /// Lists a database that has not been opened just below that of `above`
    /// (037 FR-012). A listing already at `path` was of another database, so
    /// nothing of it is kept.
    pub fn list_unopened(
        &self,
        path: &Path,
        name: &str,
        database_id: &str,
        backup_folder: &Path,
        above: &Path,
    ) {
        self.update(|file| {
            let recent = &mut file.recent_databases;
            recent.retain(|entry| entry.path != path);
            let below = recent.iter().position(|entry| entry.path == above);
            recent.insert(
                below.map_or(recent.len(), |above| above + 1),
                RecentEntry {
                    path: path.to_owned(),
                    name: name.to_owned(),
                    last_opened_at: None,
                    database_id: Some(database_id.to_owned()),
                    backup_folder: Some(backup_folder.to_owned()),
                    exchange_folder: None,
                    passphrase_saved: false,
                    passphrase_saved_at: None,
                    left_modified_at: None,
                    located: false,
                    picked: false,
                },
            );
        });
    }

    /// Records where the backups of the database at `path` now go, after
    /// its backup location was saved (003 research.md §8, §11). Nothing happens
    /// when `path` isn't in the list.
    pub fn set_backup_folder(&self, path: &Path, backup_folder: &Path) {
        self.update(|file| {
            if let Some(entry) = file.recent_databases.iter_mut().find(|entry| entry.path == path) {
                entry.backup_folder = Some(backup_folder.to_owned());
            }
        });
    }

    /// Records the folder the database at `path` exchanges changes through on
    /// this computer (042). Nothing happens when `path` isn't in the list.
    pub fn set_exchange_folder(&self, path: &Path, folder: &Path) {
        self.update(|file| {
            if let Some(entry) = file.recent_databases.iter_mut().find(|entry| entry.path == path) {
                entry.exchange_folder = Some(folder.to_owned());
            }
        });
    }

    /// Forgets the exchange folder of the database at `path`, after it is
    /// unlinked.
    pub fn clear_exchange_folder(&self, path: &Path) {
        self.update(|file| {
            if let Some(entry) = file.recent_databases.iter_mut().find(|entry| entry.path == path) {
                entry.exchange_folder = None;
            }
        });
    }

    /// `stored`, a database's `collection_settings.backup_location`, as this
    /// computer uses it: `default`, or a custom location only when the user
    /// chose it here for the database `database_id`, now or before. One the
    /// file arrived with is not used, and backups go to the default folder
    /// instead (code scanning alert
    /// paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder).
    pub fn backup_location<'a>(&self, database_id: &str, stored: &'a str) -> &'a str {
        let file = self.lock();
        let chosen = file.backup_locations.as_ref().and_then(|chosen| chosen.get(database_id));
        let chosen = chosen.is_some_and(|locations| locations.iter().any(|l| l == stored));
        if chosen { stored } else { "default" }
    }

    /// Records that the user chose `location` here as the backup location of
    /// the database `database_id`. `default` needs no record, and forgets
    /// none: a restore can bring back any location chosen here.
    pub fn set_backup_location_chosen(&self, database_id: &str, location: &str) {
        if location == "default" {
            return;
        }
        self.update(|file| {
            let chosen = file.backup_locations.get_or_insert_default();
            let chosen = chosen.entry(database_id.to_owned()).or_default();
            if !chosen.iter().any(|l| l == location) {
                chosen.push(location.to_owned());
            }
        });
    }

    /// The backups this computer recorded making of the database `database_id`
    /// at `path` ([`MadeBackups`]).
    pub fn made_backups(&self, path: &Path, database_id: &str) -> Vec<String> {
        let file = self.lock();
        let made = file.made_backups.iter().find(|made| made.is(path, database_id));
        made.map(|made| made.file_names.clone()).unwrap_or_default()
    }

    /// Records that this computer made the backup `file_name` of the database
    /// `database_id` at `path`, whether or not it is in the recent list yet.
    pub fn record_backup_made(&self, path: &Path, database_id: &str, file_name: &str) {
        self.update(|file| {
            let index = file.made_backups.iter().position(|made| made.is(path, database_id));
            let index = index.unwrap_or_else(|| {
                file.made_backups.push(MadeBackups {
                    database_path: path.to_owned(),
                    database_id: database_id.to_owned(),
                    file_names: Vec::new(),
                });
                file.made_backups.len() - 1
            });
            let recorded = &mut file.made_backups[index].file_names;
            if !recorded.iter().any(|name| name == file_name) {
                recorded.push(file_name.to_owned());
            }
        });
    }

    /// Forgets the recorded backups of the database `database_id` at `path`
    /// for which `keep` is false.
    pub fn keep_made_backups(&self, path: &Path, database_id: &str, keep: impl Fn(&str) -> bool) {
        self.update(|file| {
            for made in file.made_backups.iter_mut().filter(|made| made.is(path, database_id)) {
                made.file_names.retain(|name| keep(name));
            }
            file.made_backups.retain(|made| !made.file_names.is_empty());
        });
    }

    /// Records the modification time of the file at `path` as this
    /// computer leaves it, at a close (003 FR-040). Nothing happens when `path`
    /// isn't in the list.
    pub fn set_left_modified(&self, path: &Path, left_modified_at: Option<String>) {
        self.update(|file| {
            if let Some(entry) = file.recent_databases.iter_mut().find(|entry| entry.path == path) {
                entry.left_modified_at = left_modified_at;
            }
        });
    }

    /// The recent entry for `path`, if there is one.
    pub fn recent_entry(&self, path: &Path) -> Option<RecentEntry> {
        self.lock().recent_databases.iter().find(|entry| entry.path == path).cloned()
    }

    /// [`recent_entry`](Self::recent_entry), for a path the page names: only
    /// one that may be looked up.
    pub fn listed_entry(&self, path: &Path) -> Option<RecentEntry> {
        self.recent_entry(path).filter(|entry| !entry.may_be_page_named())
    }

    /// Removes `path` from the recent list, returning the entry that was
    /// there. The database file is never touched (003 FR-012).
    pub fn remove_recent(&self, path: &Path) -> Option<RecentEntry> {
        let mut removed = None;
        self.update(|file| {
            if let Some(index) = file.recent_databases.iter().position(|entry| entry.path == path) {
                removed = Some(file.recent_databases.remove(index));
            }
        });
        removed
    }

    /// Records whether a passphrase is saved for the database `database_id`
    /// at `path` (003 FR-017). Nothing happens when its entry isn't at
    /// `path`: the page chooses which entry is where (`locate_database`), so
    /// the mark never goes on another database's.
    pub fn set_passphrase_saved(&self, path: &Path, database_id: &str, saved: bool) {
        self.update(|file| {
            // 044 FR-004: every save follows a typed passphrase, so this is the
            // one place a period starts again.
            let saved_at = (saved && file.passphrase_period.is_some()).then(now_utc);
            if let Some(entry) = file.recent_databases.iter_mut().find(|entry| {
                entry.path == path && entry.database_id.as_deref() == Some(database_id)
            }) {
                entry.passphrase_saved = saved;
                entry.passphrase_saved_at = saved_at.clone();
                if saved_at.is_some() {
                    for other in &mut file.recent_databases {
                        if other.path != path && other.database_id.as_deref() == Some(database_id) {
                            other.passphrase_saved_at = None;
                        }
                    }
                }
            }
        });
    }

    /// Records that nothing is saved any more for the database
    /// `database_id`, under every path it is listed at: its keyring entry
    /// is shared by them all.
    pub fn clear_passphrase_saved(&self, database_id: &str) {
        self.update(|file| {
            for entry in &mut file.recent_databases {
                if entry.database_id.as_deref() == Some(database_id) {
                    entry.passphrase_saved = false;
                    entry.passphrase_saved_at = None;
                }
            }
        });
    }

    /// Points the recent entry for `path` at `new_path`, which the user picked
    /// as where the file is, keeping everything else about it but the time it was left
    /// (003 FR-012, FR-040), and marks it `located` until it next opens. An entry
    /// already at `new_path` is merged away, since entries are identified by
    /// path. `None` when `path` isn't in the list.
    pub fn locate_recent(&self, path: &Path, new_path: &Path) -> Option<RecentEntry> {
        let mut located = None;
        self.update(|file| {
            let Some(index) = file.recent_databases.iter().position(|entry| entry.path == path)
            else {
                return;
            };
            let mut entry = file.recent_databases.remove(index);
            entry.path = new_path.to_owned();
            // The file found may be a copy, with a time of its own.
            entry.left_modified_at = None;
            entry.located = true;
            entry.picked = true;
            file.recent_databases.retain(|other| other.path != new_path);
            let index = index.min(file.recent_databases.len());
            file.recent_databases.insert(index, entry.clone());
            located = Some(entry);
        });
        located
    }

    /// Keeps `notice` until the chooser next shows its notices.
    pub fn push_notice(&self, notice: ChooserNotice) {
        self.update(|file| file.notices.push(notice));
    }

    /// The waiting notices, which are then gone.
    pub fn take_notices(&self) -> Vec<ChooserNotice> {
        let mut taken = Vec::new();
        self.update(|file| taken = std::mem::take(&mut file.notices));
        taken
    }

    /// How this computer opens a document (007 FR-011), for every database.
    pub fn document_opening(&self) -> DocumentOpening {
        self.lock().document_opening
    }

    pub fn set_document_opening(&self, value: DocumentOpening) {
        self.update(|file| file.document_opening = value);
    }

    pub fn appearance(&self) -> Appearance {
        self.lock().appearance
    }

    pub fn set_appearance(&self, value: Appearance) {
        if self.appearance() != value {
            self.update(|file| file.appearance = value);
        }
    }

    pub fn zoom(&self) -> Zoom {
        self.lock().zoom
    }

    /// Moves the zoom one `step`, hands the new zoom to `apply` while the file
    /// is held, so presses in quick succession reach the web view in order, and
    /// writes it if it changed (033 FR-002, FR-006).
    pub fn step_zoom(&self, step: ZoomStep, apply: impl FnOnce(Zoom)) -> Zoom {
        let mut file = self.lock();
        let zoom = file.zoom.step(step);
        apply(zoom);
        if zoom != file.zoom {
            file.zoom = zoom;
            if let Err(err) = write_atomically(&self.path, &file) {
                log::error!("could not write {}: {err}", crate::logging::place(&self.path));
            }
        }
        zoom
    }

    /// How this computer locks, for every database (043 FR-001): what was
    /// chosen here, or the defaults.
    pub fn lock_settings(&self) -> LockSettings {
        self.lock().lock.clone().unwrap_or_default()
    }

    /// Writes `machine.json` only when the choice changes.
    pub fn set_lock_settings(&self, settings: LockSettings) {
        if self.lock_settings() != settings || self.lock().lock.is_none() {
            self.update(|file| file.lock = Some(settings));
        }
    }

    /// This computer's passphrase period in days, `None` for Never (044 FR-001).
    pub fn passphrase_period_days(&self) -> Option<u32> {
        self.lock().passphrase_period.as_ref().map(|period| period.days)
    }

    /// Chooses the period, `None` for Never; a number that isn't one of
    /// [`PASSPHRASE_PERIOD_DAYS`] changes nothing. Turning it on or off drops
    /// every database's date, so that turning it on starts every period then
    /// (044 FR-004, FR-006).
    pub fn set_passphrase_period(&self, days: Option<u32>) {
        if days == self.passphrase_period_days()
            || days.is_some_and(|days| !PASSPHRASE_PERIOD_DAYS.contains(&days))
        {
            return;
        }
        self.update(|file| {
            if let (Some(days), Some(period)) = (days, file.passphrase_period.as_mut()) {
                period.days = days;
                return;
            }
            file.passphrase_period = days.map(|days| PassphrasePeriod { days, since: now_utc() });
            for entry in &mut file.recent_databases {
                entry.passphrase_saved_at = None;
            }
        });
    }

    /// Where the database `database_id` stands in the period at `now`
    /// (044 FR-005), `None` for Never or with nothing marked as saved for it.
    pub fn passphrase_term(&self, database_id: &str, now: Timestamp) -> Option<PassphraseTerm> {
        let file = self.lock();
        let saved = file.recent_databases.iter().any(|entry| {
            entry.passphrase_saved && entry.database_id.as_deref() == Some(database_id)
        });
        term(&file, database_id, now).filter(|_| saved)
    }

    /// The passphrase saved for `database_id`, only while its period runs
    /// (044 FR-003). The one way to read a saved passphrase for use. A keyring
    /// entry nothing is marked for is held to the period too.
    pub fn saved_passphrase(&self, database_id: &str, now: Timestamp) -> Option<Passphrase> {
        if term(&self.lock(), database_id, now).is_some_and(|term| term.run_out) {
            return None;
        }
        self.keyring.load(database_id)
    }

    /// Queues the notice that locking is now a setting of this computer, once:
    /// on a computer whose file an earlier version wrote, never on a new one
    /// (043 FR-013).
    pub fn queue_lock_moved_notice(&self) {
        if !self.lock().lock_notice_shown {
            self.update(|file| {
                file.lock_notice_shown = true;
                file.notices.push(ChooserNotice::LockMoved);
            });
        }
    }

    /// The user's choice about the troubleshooting log, if they made one
    /// (013 FR-002).
    pub fn troubleshooting_log(&self) -> Option<LogChoice> {
        self.lock().troubleshooting_log
    }

    /// Writes `machine.json` only when the choice changes (#232).
    pub fn set_troubleshooting_log(&self, choice: LogChoice) {
        if self.troubleshooting_log() != Some(choice) {
            self.update(|file| file.troubleshooting_log = Some(choice));
        }
    }

    /// Queues the notice about the log on its first call on this computer
    /// (013 FR-020).
    pub fn queue_troubleshooting_log_notice(&self) {
        if !self.lock().troubleshooting_log_notice_shown {
            self.update(|file| {
                file.troubleshooting_log_notice_shown = true;
                file.notices.push(ChooserNotice::TroubleshootingLog);
            });
        }
    }

    /// The PDF preview hold, or `None` when there is none (007 FR-003a).
    pub fn pdf_preview_hold(&self) -> Option<PdfPreviewHold> {
        self.lock().pdf_preview_hold.clone()
    }

    /// Holds PDF preview off for `version`, keeping the leftovers recorded.
    pub fn hold_pdf_preview(&self, version: &str) {
        self.update(|file| {
            file.pdf_preview_hold.get_or_insert_with(Default::default).version =
                Some(version.to_owned());
        });
    }

    /// Records a caught `WebKitPDFs-*` folder to delete.
    pub fn add_hold_leftover(&self, path: &Path) {
        self.update(|file| {
            let hold = file.pdf_preview_hold.get_or_insert_with(Default::default);
            if !hold.leftovers.iter().any(|known| known == path) {
                hold.leftovers.push(path.to_owned());
            }
        });
    }

    /// Forgets a leftover that is gone. The hold returns to `None` when it
    /// has neither a version nor a leftover left.
    pub fn drop_hold_leftover(&self, path: &Path) {
        self.update(|file| {
            if let Some(hold) = &mut file.pdf_preview_hold {
                hold.leftovers.retain(|known| known != path);
            }
            normalize_hold(&mut file.pdf_preview_hold);
        });
    }

    /// At startup: a hold for a version other than `running` loses its
    /// version, so this version tries PDF preview again. Leftovers stay until
    /// each path is gone.
    pub fn clear_stale_hold(&self, running: &str) {
        self.update(|file| {
            if let Some(hold) = file
                .pdf_preview_hold
                .as_mut()
                .filter(|hold| hold.version.as_deref().is_some_and(|version| version != running))
            {
                hold.version = None;
            }
            normalize_hold(&mut file.pdf_preview_hold);
        });
    }

    /// Deletes each recorded leftover and drops the ones that are gone,
    /// touching nothing else. Run at a surface's close, at startup and at a
    /// shutdown signal. Only a path named `WebKitPDFs-*` is ever deleted, so
    /// an edited `machine.json` cannot point the sweep elsewhere; any other
    /// entry is dropped unread.
    pub fn sweep_hold_leftovers(&self) {
        let leftovers = match &self.lock().pdf_preview_hold {
            Some(hold) => hold.leftovers.clone(),
            None => return,
        };
        for path in leftovers {
            let is_webkit_copy = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("WebKitPDFs-"));
            let gone = if !is_webkit_copy {
                true
            } else {
                match fs::symlink_metadata(&path) {
                    Err(err) => err.kind() == io::ErrorKind::NotFound,
                    Ok(meta) if meta.is_dir() => {
                        secure_delete_dir(&path);
                        !path.exists()
                    }
                    Ok(_) => secure_delete_file(&path).is_ok() || !path.exists(),
                }
            };
            if gone {
                self.drop_hold_leftover(&path);
            }
        }
    }

    pub fn unfinished_backup(&self) -> Option<UnfinishedBackup> {
        self.lock().unfinished_backup.clone()
    }

    pub fn set_unfinished_backup(&self, record: UnfinishedBackup) {
        self.update(|file| file.unfinished_backup = Some(record));
    }

    pub fn clear_unfinished_backup(&self) {
        self.update(|file| file.unfinished_backup = None);
    }

    pub fn stopped_backups(&self) -> Vec<PathBuf> {
        self.lock().stopped_backups.clone()
    }

    pub(crate) fn add_stopped_backup(&self, partial: &Path) {
        self.update(|file| file.stopped_backups.push(partial.to_owned()));
    }

    /// Takes a stopped backup's file off the list, for a thread that outlives
    /// this borrow.
    pub(crate) fn stopped_backup_forgetter(&self) -> impl FnOnce(&Path) + Send + 'static + use<> {
        let (path, file) = (self.path.clone(), Arc::clone(&self.file));
        move |partial| {
            update_file(&path, &file, |file| file.stopped_backups.retain(|p| p != partial))
        }
    }

    pub fn unfinished_backup_move(&self) -> Option<UnfinishedBackupMove> {
        self.lock().unfinished_backup_move.clone()
    }

    pub fn set_unfinished_backup_move(&self, record: UnfinishedBackupMove) {
        self.update(|file| file.unfinished_backup_move = Some(record));
    }

    /// Records the copy the move is making now, or none.
    pub fn set_unfinished_backup_move_partial(&self, partial_path: Option<&Path>) {
        self.update(|file| {
            if let Some(record) = &mut file.unfinished_backup_move {
                record.partial_path = partial_path.map(Path::to_owned);
            }
        });
    }

    pub fn clear_unfinished_backup_move(&self) {
        self.update(|file| file.unfinished_backup_move = None);
    }
}

/// Returns the hold to `None` when it records nothing.
fn normalize_hold(hold: &mut Option<PdfPreviewHold>) {
    if hold.as_ref().is_some_and(|hold| hold.version.is_none() && hold.leftovers.is_empty()) {
        *hold = None;
    }
}

/// In a file an earlier version wrote, which cached whatever backup location a
/// database stored, and which the chooser lists at every launch (code scanning
/// alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder):
/// drops each recent entry's cached backup folder but the default one beside
/// it, and starts the record of chosen locations, so this runs once. The next
/// open caches the folder again. Every folder cached since is one this
/// computer resolved through [`MachineSettings::backup_location`].
fn forget_unchosen_backup_folders(file: &mut MachineFile) {
    if file.backup_locations.is_some() {
        return;
    }
    for entry in &mut file.recent_databases {
        let default = crate::services::backups::resolve_folder(&entry.path, "default");
        if entry.backup_folder.as_deref() != Some(default.as_path()) {
            entry.backup_folder = None;
        }
    }
    file.backup_locations = Some(BTreeMap::new());
}

/// Writes to a temporary file beside `path`, flushes it, then renames it
/// over `path`, so a crash leaves either the old file or the new one. The
/// temporary file has an unpredictable name (nothing recovers it by name) and
/// is created exclusively, so a file or symlink planted in the folder is
/// never truncated or followed, and only a file this call created is removed
/// (#63).
fn write_atomically(path: &Path, file: &MachineFile) -> io::Result<()> {
    let id = random_hex(8).map_err(io::Error::other)?;
    let temp = path.with_extension(format!("json.{id}.tmp"));
    let json = serde_json::to_vec_pretty(file).map_err(io::Error::other)?;
    let mut out = scratch::create(&temp)?;
    let written = out.write_all(&json).and_then(|()| out.sync_all());
    drop(out);
    match written.and_then(|()| fs::rename(&temp, path)) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(err)
        }
    }
}

/// The host name, without macOS's `.local` suffix, as someone on another
/// computer would recognize it.
fn host_display_name() -> String {
    let host = gethostname::gethostname().to_string_lossy().into_owned();
    let host = if cfg!(target_vendor = "apple") {
        host.strip_suffix(".local").unwrap_or(&host).to_owned()
    } else {
        host
    };
    let host: String = host.trim().chars().take(MAX_DISPLAY_NAME_CHARS).collect();
    if host.is_empty() { "another computer".to_owned() } else { host }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 009 research.md §15: a `machine.json` that a later version wrote, with
    /// a notice kind and a way of opening documents this version doesn't know,
    /// still has its recent list; the notices it does know are kept.
    #[test]
    fn a_later_versions_file_keeps_the_recent_list() {
        let config = tempfile::TempDir::new().unwrap();
        let known = serde_json::to_value(ChooserNotice::BackupFailed {
            database_path: "/data/A.hoplodex".into(),
            reason: crate::models::database::BackupFailureReason::Io,
        })
        .unwrap();
        let file = serde_json::json!({
            "version": 1,
            "machineId": "0123456789abcdef0123456789abcdef",
            "recentDatabases": [{
                "path": "/data/A.hoplodex", "name": "A", "lastOpenedAt": "2027-01-15T09:30:12Z",
                "databaseId": null, "backupFolder": null, "passphraseSaved": false
            }],
            "notices": [{ "kind": "somethingNew", "databasePath": "/x" }, known.clone(), 7],
            "documentOpening": "somethingNew",
            "appearance": "somethingNew",
            "somethingElseNew": { "a": 1 },
        });
        fs::write(config.path().join(FILE_NAME), file.to_string()).unwrap();

        let settings = MachineSettings::load(config.path()).unwrap();

        assert_eq!(settings.recent().len(), 1);
        assert_eq!(settings.document_opening(), DocumentOpening::Preview);
        assert_eq!(settings.appearance(), Appearance::default());
        assert_eq!(
            settings
                .take_notices()
                .into_iter()
                .map(|n| serde_json::to_value(n).unwrap())
                .collect::<Vec<_>>(),
            [known]
        );
        assert!(!config.path().join("machine.json.bad").exists(), "the file was not set aside");
    }

    /// The page's color mode, layout and slideshow options (030 US1-11, US4-3)
    /// outlive the run in `machine.json`, as
    /// they did in the main web view's own storage before it went incognito
    /// (code scanning alert `plaintext-lifetime/cwe-922`); a file written
    /// before they were kept reads as the defaults.
    #[test]
    fn the_appearance_is_kept_across_loads() {
        use crate::models::appearance::{BrowseView, Theme};
        let config = tempfile::TempDir::new().unwrap();
        let settings = MachineSettings::load(config.path()).unwrap();
        assert_eq!(settings.appearance(), Appearance::default());
        let chosen = Appearance {
            theme: Theme::Dark,
            browse_view: BrowseView::Tile,
            slideshow_seconds: 15.try_into().unwrap(),
            slideshow_accessories: true,
        };
        settings.set_appearance(chosen);
        assert_eq!(MachineSettings::load(config.path()).unwrap().appearance(), chosen);
    }

    /// 033 US2-1, US2-2, FR-006: the zoom outlives the run in `machine.json`,
    /// beside the appearance and apart from it; a step at an end writes nothing.
    #[test]
    fn the_zoom_is_kept_across_loads() {
        let config = tempfile::TempDir::new().unwrap();
        let settings = MachineSettings::load(config.path()).unwrap();
        assert_eq!(settings.zoom(), Zoom::default());
        let mut applied = Vec::new();
        for _ in 0..3 {
            settings.step_zoom(ZoomStep::In, |zoom| applied.push(u16::from(zoom)));
        }
        assert_eq!(applied, [110, 125, 150]);
        let loaded = MachineSettings::load(config.path()).unwrap();
        assert_eq!(u16::from(loaded.zoom()), 150);
        assert_eq!(loaded.appearance(), Appearance::default());

        let file = config.path().join(FILE_NAME);
        settings.step_zoom(ZoomStep::Reset, |_| {});
        let written = fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(settings.step_zoom(ZoomStep::Out, |_| {}), Zoom::default());
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), written);
    }

    /// 033 US2-3, FR-007: a zoom that isn't a step, or isn't a number, reads as
    /// 100% and costs nothing else in the file.
    #[test]
    fn a_zoom_that_isnt_a_step_reads_as_100_and_keeps_the_appearance() {
        for bad in [
            serde_json::json!(120),
            serde_json::json!(1000),
            serde_json::json!(-5),
            serde_json::json!(1.5),
            serde_json::json!("150"),
            serde_json::Value::Null,
        ] {
            let config = tempfile::TempDir::new().unwrap();
            let file = serde_json::json!({
                "version": VERSION,
                "machineId": "0123456789abcdef0123456789abcdef",
                "recentDatabases": [],
                "appearance": { "theme": "dark" },
                "zoom": bad,
            });
            fs::write(config.path().join(FILE_NAME), file.to_string()).unwrap();
            let settings = MachineSettings::load(config.path()).unwrap();
            assert_eq!(settings.zoom(), Zoom::default(), "{bad}");
            assert_eq!(
                settings.appearance().theme,
                crate::models::appearance::Theme::Dark,
                "{bad}"
            );
        }
    }

    /// Setting the troubleshooting log to the choice already saved leaves
    /// `machine.json` unwritten; a new choice still writes it (#232).
    #[test]
    fn an_unchanged_troubleshooting_log_choice_writes_nothing() {
        let config = tempfile::TempDir::new().unwrap();
        let settings = MachineSettings::load(config.path()).unwrap();
        let file = config.path().join(FILE_NAME);
        settings.set_troubleshooting_log(LogChoice::On);
        fs::remove_file(&file).unwrap();

        settings.set_troubleshooting_log(LogChoice::On);
        assert!(!file.exists(), "an unchanged choice wrote machine.json");

        settings.set_troubleshooting_log(LogChoice::Off);
        assert_eq!(
            MachineSettings::load(config.path()).unwrap().troubleshooting_log(),
            Some(LogChoice::Off)
        );
    }

    /// A record written before `beforeUpgrade` existed reads as an ordinary
    /// unfinished backup.
    #[test]
    fn an_unfinished_backup_without_the_flag_is_an_ordinary_one() {
        let record: UnfinishedBackup = serde_json::from_value(serde_json::json!({
            "databasePath": "/data/A.hoplodex",
            "partialPath": "/data/A.hoplodex.partial",
            "startedAt": "2027-01-15T09:30:12Z",
        }))
        .unwrap();
        assert!(!record.before_upgrade);
    }
}
