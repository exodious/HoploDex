//! The file and folder choosers whose answers Rust holds (code scanning
//! alerts `paths/cwe-73` on `import_collection` and `export_collection`).
//!
//! The import's files, the export's folder, a new database's folder, the
//! backup location, the folder for the backup before an upgrade and a
//! database file to open are picked in a native chooser that Rust opens, and
//! only Rust holds the answer: the page gets a token for it
//! (`session::grants`). So a compromised page can't name a file to read or a
//! folder to write, only ask the user to pick one. [`Chooser`] is the seam:
//! the desktop app shows the OS's chooser, and an E2E build's `E2eChooser`
//! answers from a queue file, since no WebDriver can click one.

use std::path::PathBuf;

use serde::Serialize;

/// What the user is asked to pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// One spreadsheet, or the firearm and accessory spreadsheets together.
    ImportFiles,
    /// The folder an export is written to.
    ExportFolder,
    /// The folder a new database goes in.
    DatabaseFolder,
    /// Where the open database's backups go.
    BackupFolder,
    /// The folder for the one backup made before an upgrade.
    UpgradeBackupFolder,
    /// A database file to open.
    DatabaseFile,
    /// A backup file to restore records from (031 FR-002).
    BackupFile,
    /// The folder linked copies exchange changes files through (042 FR-002).
    ExchangeFolder,
    /// The folder a new linked copy is made in (042 FR-013).
    CopyFolder,
    /// Another copy's file to compare with (042 FR-022).
    OtherCopyFile,
}

/// Asks the user. Blocks until they answer, so a caller must not hold the
/// session's lock, nor run on the main thread. Canceling, or a chooser that
/// couldn't be shown, is no paths.
pub trait Chooser: Send + Sync {
    fn pick(&self, pick: Pick) -> Vec<PathBuf>;

    /// The sandbox's refusal of reading `path`, where the app runs in one.
    fn within_reach(&self, _path: &std::path::Path) -> Result<(), crate::commands::CommandError> {
        Ok(())
    }
}

/// A file or folder the user picked: the token a command takes it by, and its
/// path for the dialog to show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChosenPath {
    pub token: String,
    pub path: String,
}

/// The E2E build's stand-in for the chooser: each pick takes the top line of
/// the file named by `HOPLODEX_E2E_CHOOSER`, a JSON array of paths (`[]` is a
/// cancel), and an empty or missing queue is a cancel. Never in a release
/// build (`scripts/check-no-webdriver.mjs`).
#[cfg(feature = "e2e")]
pub struct E2eChooser;

#[cfg(feature = "e2e")]
impl Chooser for E2eChooser {
    fn pick(&self, _pick: Pick) -> Vec<PathBuf> {
        let Some(queue) = std::env::var_os("HOPLODEX_E2E_CHOOSER") else { return Vec::new() };
        let Ok(text) = std::fs::read_to_string(&queue) else { return Vec::new() };
        let mut lines = text.lines().filter(|line| !line.trim().is_empty());
        let Some(first) = lines.next() else { return Vec::new() };
        let rest: String = lines.map(|line| format!("{line}\n")).collect();
        if let Err(err) = std::fs::write(&queue, rest) {
            log::warn!("could not take an answer off the chooser queue: {err}");
        }
        serde_json::from_str(first).unwrap_or_else(|err| {
            log::warn!("a queued chooser answer isn't JSON: {}", crate::logging::json_error(&err));
            Vec::new()
        })
    }
}
