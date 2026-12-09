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

/// The most backups open at once (031 FR-006, the owner's choice): each holds
/// a keyed connection and its cached decrypted pages. Opening one more closes
/// the one used least recently; it is never refused.
pub const MAX_SOURCES: usize = 5;

/// A count that only goes up, to tell which source was used last.
static USE_TICKS: AtomicU64 = AtomicU64::new(0);

fn tick() -> u64 {
    USE_TICKS.fetch_add(1, Ordering::Relaxed) + 1
}

/// A source and when it was last installed or read from.
struct Slot {
    source: RestoreSource,
    last_used: AtomicU64,
}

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
    slots: Vec<Slot>,
}

impl RestoreSources {
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Whether `file` is already open as a source.
    pub fn holds(&self, file: &FileId) -> bool {
        self.slots.iter().any(|slot| slot.source.is_file(file))
    }

    /// Keeps `source` as the most recently used. At [`MAX_SOURCES`] the one
    /// used least recently goes first and is returned with the new id, for the
    /// caller to drop once it has let go of the session's mutex (securely
    /// deleting a large temporary copy is not done while holding it).
    pub fn install(&mut self, source: RestoreSource) -> (u64, Option<RestoreSource>) {
        let evicted = if self.slots.len() >= MAX_SOURCES {
            let oldest = self
                .slots
                .iter()
                .enumerate()
                .min_by_key(|(_, slot)| slot.last_used.load(Ordering::Relaxed))
                .map(|(at, _)| at);
            oldest.map(|at| self.slots.remove(at).source)
        } else {
            None
        };
        let id = source.id();
        self.slots.push(Slot { source, last_used: AtomicU64::new(tick()) });
        (id, evicted)
    }

    /// The source `id`, or `RESTORE_SOURCE_CLOSED`.
    pub fn get(&self, id: u64) -> Result<&RestoreSource, CommandError> {
        let slot = self
            .slots
            .iter()
            .find(|slot| slot.source.id() == id)
            .ok_or_else(CommandError::restore_source_closed)?;
        slot.last_used.store(tick(), Ordering::Relaxed);
        Ok(&slot.source)
    }

    /// Takes every source out, for the caller to drop once it has let go of
    /// the session's mutex: securely deleting a large temporary copy is not
    /// done while holding it.
    pub fn take_all(&mut self) -> Vec<RestoreSource> {
        std::mem::take(&mut self.slots).into_iter().map(|slot| slot.source).collect()
    }
}
