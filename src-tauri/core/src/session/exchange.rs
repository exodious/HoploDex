//! What a session knows of its collection's linked copies while it is open
//! (042 data-model.md "In memory"). Only memory: dropped with the session (lock,
//! close, restore, take-over), written nowhere, and none of it reaches the log.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::commands::linked_copies::{
    Conflict, Cycle, HeldView, ProblemView, RefusedView, Summary,
};

/// How long after the last save the copy's changes are sent (042 FR-004).
pub const QUIET_SECONDS: i64 = 5 * 60;
/// How often the exchange folder's file names are listed (042 Clarification 3).
pub const LISTING_SECONDS: i64 = 60;

#[derive(Default)]
pub struct ExchangeState {
    /// The folder this computer exchanges through, from the recent list.
    pub folder: Option<PathBuf>,
    /// A save since the last write, and when (seconds of the session's clock).
    pub saved_since_write: bool,
    pub last_saved_at: Option<i64>,
    /// Set by a write that sends every save so far, and taken before the session
    /// is released, so that a later save still counts (042 FR-004).
    pub sent: std::cell::Cell<bool>,
    /// The finished names the last listing saw, and when.
    pub folder_names: Option<BTreeSet<String>>,
    pub last_listed_at: Option<i64>,
    /// The last cycle left an apply for later (042 FR-007).
    pub apply_waiting: std::cell::Cell<bool>,
    /// What the last cycle did, and when.
    pub last_cycle: Option<Cycle>,
    pub last_cycle_at: Option<String>,
    pub notice_waiting: bool,
    /// Another copy has yet to accept this one's move (042 US5-3).
    pub move_unconfirmed: bool,
    pub conflicts: Vec<Conflict>,
    /// The rows the page was last given to settle.
    pub listed: Vec<Conflict>,
    /// What applies along with a settle, and as the page was last given it.
    pub others: Option<crate::commands::linked_copies::Others>,
    pub listed_others: std::collections::BTreeMap<String, Option<String>>,
    pub summary: Option<Summary>,
    pub problems: Vec<ProblemView>,
    pub held: Vec<HeldView>,
    pub refused: Vec<RefusedView>,
    /// How many refused files there were beyond the ones listed (042 FR-027).
    pub refused_more: usize,
    /// The files the folder scans have read, in memory only: each is read once
    /// while the collection stays open, and a lock, a close or a new launch starts
    /// empty (042 FR-027).
    pub seen: std::sync::Arc<std::sync::Mutex<crate::services::link::Seen>>,
    /// The comparison with another copy's file, while its dialog is open.
    pub compare: Option<crate::commands::linked_copies::CompareHeld>,
    /// The comparison is out of `compare` while its choices are applied, and
    /// its dialog still open (042 FR-007).
    pub compare_applying: bool,
}

impl ExchangeState {
    /// A save by this copy's person (042 FR-004).
    pub fn note_saved(&mut self, now: i64) {
        self.saved_since_write = true;
        self.last_saved_at = Some(now);
    }

    /// The quiet stretch has passed with something saved.
    pub fn quiet_due(&self, now: i64) -> bool {
        self.saved_since_write && self.last_saved_at.is_some_and(|at| now - at >= QUIET_SECONDS)
    }

    pub fn listing_due(&self, now: i64) -> bool {
        self.last_listed_at.is_none_or(|at| now - at >= LISTING_SECONDS)
    }
}
