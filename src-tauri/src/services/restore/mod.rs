//! Restoring individual records from a backup (031). A backup is opened as a
//! read-only second source inside the open session ([`source`]), compared with
//! the collection by the records' hidden identifiers ([`compare`]) and the
//! chosen differences written back through the save rules in one transaction
//! ([`apply`]). The shape is the one #31, importing from other HoploDex
//! databases, reuses: nothing past [`source`] reads a backup's path or name
//! (031 plan.md "What #31 would add").

pub mod apply;
pub mod compare;
pub mod source;

use std::sync::atomic::{AtomicU64, Ordering};

use crate::commands::CommandError;
use crate::session::fingerprint::FileId;

pub use source::RestoreSource;

/// The most backups open at once (031 FR-006): each holds a keyed connection
/// and its cached decrypted pages.
pub const MAX_SOURCES: usize = 8;

/// The last source id handed out. Ids only go up within a run and `0` is
/// never issued, so an id from before a lock means nothing to a later source.
static SOURCE_IDS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn next_source_id() -> u64 {
    SOURCE_IDS.fetch_add(1, Ordering::Relaxed) + 1
}

/// The backups opened for restoring in one open of one database
/// ([`crate::session::OpenDatabase::restore_sources`]). It holds keyed
/// connections to decrypted views of other files, so it belongs to this value
/// and nothing else: every path that drops the `OpenDatabase` (lock, idle
/// lock, close, switch, restore, take-over, sleep, shutdown) drops it, which
/// closes each connection and securely deletes any temporary copy (031 FR-006,
/// research.md §7). It holds no passphrase and no backup's path.
#[derive(Default)]
pub struct RestoreSources {
    sources: Vec<RestoreSource>,
}

impl RestoreSources {
    pub fn len(&self) -> usize {
        self.sources.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// Whether `file` is already open as a source.
    pub fn holds(&self, file: &FileId) -> bool {
        self.sources.iter().any(|source| source.is_file(file))
    }

    /// Keeps `source`, refusing a ninth.
    pub fn install(&mut self, source: RestoreSource) -> Result<u64, CommandError> {
        if self.sources.len() >= MAX_SOURCES {
            return Err(CommandError::restore_too_many_sources(MAX_SOURCES));
        }
        let id = source.id();
        self.sources.push(source);
        Ok(id)
    }

    /// The source `id`, or `RESTORE_SOURCE_CLOSED`.
    pub fn get(&self, id: u64) -> Result<&RestoreSource, CommandError> {
        self.sources
            .iter()
            .find(|source| source.id() == id)
            .ok_or_else(CommandError::restore_source_closed)
    }

    /// Takes every source out, for the caller to drop once it has let go of
    /// the session's mutex: securely deleting a large temporary copy is not
    /// done while holding it.
    pub fn take_all(&mut self) -> Vec<RestoreSource> {
        std::mem::take(&mut self.sources)
    }
}
