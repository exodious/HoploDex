//! Linked copies on the desktop (042): the exchange cycle that puts spec 041's
//! core to work, and the commands the screens call. A cycle reads what other
//! copies wrote, applies what needs no decision, asks about what does (a
//! conflict, a save the rules refuse, a notice), and writes this copy's own
//! changes. Nothing here keeps a name or a label anywhere but in memory
//! (042 FR-010), and no log line holds one (013 FR-016).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;

use crate::commands::CommandError;
use crate::db;
use crate::models::database::{ChooserNotice, OperationKind};
use crate::services::link::{
    self, Answer, Change, Choice, NoticeKind, Problem, Status, group_label,
};
use crate::services::machine_settings::MachineSettings;
use crate::services::passphrase::Passphrase;
use crate::session::operations::OperationGuard;
use crate::session::{OpenDatabase, Session, SessionId};

/// Why a cycle runs (042 research.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    Open,
    NewFile,
    Quiet,
    Now,
}

impl Why {
    /// Something the person asked for, which waits for another operation
    /// rather than skipping its turn.
    fn waits(self) -> bool {
        self == Why::Now
    }
}

/// What a cycle did (042 contracts "Outcome of a cycle").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Cycle {
    Nothing,
    Applied,
    Conflicts,
    NoticeWaiting,
    NoFolder,
    FolderUnreachable,
    Deferred,
    Busy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub result: Cycle,
    pub written: usize,
    /// A settle applied nothing because something arrived that wasn't shown,
    /// not only because the save rules refused a choice.
    pub arrived: bool,
}

impl Outcome {
    fn of(result: Cycle) -> Self {
        Self { result, written: 0, arrived: false }
    }
}

/// What the strip under the header says, most urgent first (042 data-model.md
/// "Status").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StripStatus {
    None,
    NoticeWaiting,
    Conflicts,
    NoFolder,
    FolderUnreachable,
    Problem,
    MoveWaiting,
    Changed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceOption {
    /// `mine` or `theirs`.
    pub value: &'static str,
    pub label: &'static str,
}

/// One row of *Settle conflicts*: a conflict, a save the rules refused, or (for a
/// whole copy) a difference. Names are plain text, written by another copy.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub key: String,
    pub kind: String,
    pub uid: String,
    pub field_group: String,
    /// The words for `field_group` (041's names).
    pub group_label: String,
    pub from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
    pub choices: Vec<ChoiceOption>,
    /// The change keys a choice on this row stands for (a refused save names
    /// every item it was for).
    #[serde(skip)]
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub label: String,
    pub groups: Vec<String>,
    pub from: String,
    /// The other copies that changed the same record.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also_from: Vec<String>,
    /// One line per record, however often changes to it arrive.
    #[serde(skip)]
    pub record: String,
}

/// What the last apply changed, until dismissed (042 FR-010).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Empty for changes not yet applied.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub at: String,
    pub new: Vec<Line>,
    pub changed: Vec<Line>,
    pub deleted: Vec<Line>,
}

/// How many records the applied changes are, and their one sender if there is
/// one (042 FR-019).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub new: usize,
    pub changed: usize,
    pub deleted: usize,
}

impl Applied {
    fn of(summary: &Summary) -> Self {
        let lines = [&summary.new, &summary.changed, &summary.deleted];
        let senders: BTreeSet<&String> = lines
            .iter()
            .flat_map(|list| list.iter())
            .flat_map(|line| std::iter::once(&line.from).chain(&line.also_from))
            .collect();
        Self {
            from: (senders.len() == 1).then(|| senders.into_iter().next().cloned()).flatten(),
            new: summary.new.len(),
            changed: summary.changed.len(),
            deleted: summary.deleted.len(),
        }
    }
}

/// The changes that need no choice and apply along with a settle (042 FR-009):
/// what is listed, and the incoming value of every change, those asked about
/// too, to tell a newer one (042 FR-005).
#[derive(Debug, Clone)]
pub struct Others {
    pub summary: Summary,
    pub seen: BTreeMap<String, Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyView {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
    pub made_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_opened_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard_at: Option<String>,
    pub state: link::CopyState,
    pub is_this_copy: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeView {
    pub id: String,
    pub kind: String,
    pub about: String,
    pub about_id: String,
    pub by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub at: String,
    pub received_at: String,
    pub needs_answer: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemView {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldView {
    pub copy_id: String,
    pub copy_name: String,
    pub number: u64,
    pub reason: link::WaitReason,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefusedView {
    pub file: String,
    pub reason: link::RefusalReason,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkState {
    pub linked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exchange_folder: Option<String>,
    pub status: StripStatus,
    pub conflict_count: usize,
    pub copies: Vec<CopyView>,
    pub notices: Vec<NoticeView>,
    pub problems: Vec<ProblemView>,
    pub held: Vec<HeldView>,
    pub refused: Vec<RefusedView>,
    /// Refused files beyond the first [`REFUSED_SHOWN`] (042 FR-027).
    #[serde(skip_serializing_if = "is_zero")]
    pub refused_more: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_exchange_at: Option<String>,
    pub has_summary: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied: Option<Applied>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_changes: Option<Summary>,
}

/// What the page sends to make a linked copy (042 contracts/tauri-commands.md).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MakeLinkedCopyAsked {
    pub this_name: Option<String>,
    pub new_name: String,
    pub destination_token: String,
}

#[derive(Debug, Clone)]
pub struct MakeLinkedCopy {
    /// This copy's name, asked only the first time.
    pub this_name: Option<String>,
    pub name: String,
    pub destination: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeCopy {
    pub copy_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    /// After an accepted removal: the removed copy may have known the
    /// passphrase, so offer to change it (041 decision 7).
    pub offer_passphrase_change: bool,
}

/// A comparison with another copy's file while its dialog is open (042
/// FR-025): a scratch copy of that file, opened with the passphrase typed for
/// it, and the rows listed from it. The connection is dropped first, then the
/// copy is securely deleted, so every path that drops the open drops both. No
/// passphrase is kept: the connection holds the derived key.
pub struct CompareHeld {
    rows: Vec<Conflict>,
    conn: Option<Connection>,
    /// Last, so the connection is dropped before the file goes.
    _scratch: ScratchCopy,
}

/// The copy being compared until it is held: overwritten off this thread when a
/// lock or a stop ended the comparison, so the close doesn't wait for it (003
/// FR-037). A quit does (`Session::wait_restore_drops`).
struct Unheld<'a>(Option<ScratchCopy>, &'a Session, &'a dyn Fn() -> bool);

impl Drop for Unheld<'_> {
    fn drop(&mut self) {
        let Some(copy) = self.0.take() else { return };
        if (self.2)() {
            self.1.drop_in_background(copy);
        }
    }
}

/// The scratch copy's file, securely deleted with its journal when dropped.
struct ScratchCopy(PathBuf);

impl Drop for ScratchCopy {
    fn drop(&mut self) {
        delete_scratch(&self.0);
    }
}

pub(crate) fn delete_scratch(path: &Path) {
    #[cfg(feature = "upgrade-test-steps")]
    crate::db::upgrade::testing::scratch_delete(path);
    for suffix in ["-wal", "-shm", "-journal", ""] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        if let Err(err) = crate::services::secure_delete::secure_delete_file(Path::new(&name))
            && err.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("a scratch copy couldn't be deleted: {err}");
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherApplied {
    pub applied: usize,
}

fn compare_prefix(database_id: &str) -> String {
    format!(".compare-{database_id}-")
}

/// Securely deletes the comparison copies a stopped process left beside the
/// collection (042 FR-025). Called at an open and before each comparison.
pub fn sweep_compare_scratch(dir: &Path, database_id: &str) {
    let prefix = compare_prefix(database_id);
    let Ok(names) = std::fs::read_dir(dir) else { return };
    for entry in names.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            delete_scratch(&entry.path());
        }
    }
}

/// A collection is whole pages of this length, and never shorter than one.
const ONE_PAGE: u64 = 4096;

/// How an unencrypted database begins.
const PLAINTEXT_HEADER: &[u8] = b"SQLite format 3\0";

fn unreadable_copy(message: &str) -> CommandError {
    CommandError::new("LINK_COPY_UNREADABLE", message)
}

/// Refuses a file that cannot be another copy's, before its passphrase is asked
/// (042 FR-022). Reads its length and first bytes; one that passes and is still
/// no collection is found when it is opened.
pub fn check_other_copy(own: &Path, other: &Path) -> Result<(), CommandError> {
    let same = crate::session::fingerprint::FileId::of(other)
        .ok()
        .zip(crate::session::fingerprint::FileId::of(own).ok())
        .is_some_and(|(a, b)| a == b);
    if same {
        return Err(CommandError::validation(
            "That is this collection's own file.",
            [("file".to_owned(), "Choose another copy's file.".to_owned())].into(),
        ));
    }
    let cannot_read = || unreadable_copy("That file can't be read.");
    // Asked first: opening a pipe would wait for a writer.
    if !std::fs::metadata(other).is_ok_and(|m| m.is_file()) {
        return Err(cannot_read());
    }
    let mut file = std::fs::File::open(other).map_err(|_| cannot_read())?;
    let length = file.metadata().map_err(|_| cannot_read())?.len();
    if length < ONE_PAGE || !length.is_multiple_of(ONE_PAGE) {
        return Err(unreadable_copy(
            "That file isn't a complete HoploDex collection. Check that the copy finished.",
        ));
    }
    let mut header = [0; PLAINTEXT_HEADER.len()];
    std::io::Read::read_exact(&mut file, &mut header).map_err(|_| cannot_read())?;
    if header == PLAINTEXT_HEADER {
        return Err(unreadable_copy("That file isn't a HoploDex collection."));
    }
    Ok(())
}

fn not_linked() -> CommandError {
    CommandError::new("LINK_NOT_LINKED", "This collection has no linked copies.")
}

fn no_folder() -> CommandError {
    CommandError::new("LINK_FOLDER_UNAVAILABLE", "Choose the exchange folder first.")
}

/// Refuses while a record form or a saving dialog is open: an explicit Settle or
/// apply doesn't override that (042 FR-007). Nothing is applied or lost; the
/// person retries once the form is closed.
fn refuse_form(session: &Session, id: SessionId) -> Result<(), CommandError> {
    if session.record_form_open(id) {
        return Err(form_is_open());
    }
    Ok(())
}

fn form_is_open() -> CommandError {
    CommandError::new(
        "OPERATION_IN_PROGRESS",
        "Close the form you are editing first, then try again. Nothing has been changed.",
    )
}

fn files_arrived() -> CommandError {
    CommandError::new(
        "OPERATION_IN_PROGRESS",
        "Another copy's changes just arrived. Try again. Nothing has been changed.",
    )
}

/// A lock, a close or a sleep stopped the exchange (042 research.md §2).
fn stopped() -> CommandError {
    CommandError::new("LINK_CANCELED", "The exchange was stopped.")
}

fn choice_needed() -> CommandError {
    CommandError::new("LINK_CHOICE_NEEDED", "Choose for every difference.")
}

const UNREACHABLE: &str = "LINK_FOLDER_UNAVAILABLE";

fn now_seconds(session: &Session) -> i64 {
    session.clock().now().timestamp().as_second()
}

fn now_text(session: &Session) -> String {
    crate::services::backups::utc_text(&session.clock().now())
}

/// Copy identifiers to the names their owners gave them.
fn copy_names(conn: &Connection) -> Result<BTreeMap<String, String>, CommandError> {
    Ok(link::copies(conn)?.into_iter().map(|c| (c.id, c.name)).collect())
}

fn name_of<'a>(names: &'a BTreeMap<String, String>, id: &'a str) -> &'a str {
    names.get(id).map_or(id, String::as_str)
}

fn choices_for(change: &Change, whole_copy: bool) -> Vec<ChoiceOption> {
    let pair = |mine, theirs| {
        vec![
            ChoiceOption { value: "mine", label: mine },
            ChoiceOption { value: "theirs", label: theirs },
        ]
    };
    match change.field_group.as_str() {
        "added" if whole_copy => pair("Leave it", "Add it"),
        "added" => pair("Stay deleted", "Bring it back"),
        "deleted" => pair("Keep it", "Delete it"),
        _ => pair("Keep mine", "Take theirs"),
    }
}

fn conflict_of(change: &Change, names: &BTreeMap<String, String>, whole_copy: bool) -> Conflict {
    Conflict {
        key: change.key.clone(),
        kind: change.kind.clone(),
        uid: change.uid.clone(),
        field_group: change.field_group.clone(),
        group_label: group_label(&change.kind, &change.field_group),
        from: name_of(names, &change.from).to_owned(),
        label: change.label.clone(),
        mine: change.mine.clone(),
        theirs: change.theirs.clone(),
        refusal: None,
        choices: choices_for(change, whole_copy),
        keys: vec![change.key.clone()],
    }
}

/// Which list a record's line is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Did {
    New,
    Changed,
    Deleted,
}

/// Summary lines by record, so that each is counted once (042 FR-019).
#[derive(Default)]
struct Lines(BTreeMap<String, (Did, Line)>);

impl Lines {
    fn of(summary: Summary) -> Self {
        let mut lines = Self::default();
        for (did, list) in [
            (Did::New, summary.new),
            (Did::Changed, summary.changed),
            (Did::Deleted, summary.deleted),
        ] {
            for line in list {
                lines.add(did, line);
            }
        }
        lines
    }

    /// Adds what came after: a delete stands over everything, a record added
    /// stays new however it changes, and one brought back is new again.
    fn add(&mut self, did: Did, mut line: Line) {
        let mut did = did;
        if let Some((was, earlier)) = self.0.remove(&line.record) {
            if did == Did::Changed {
                did = was;
            }
            let mut senders = vec![earlier.from];
            senders.extend(earlier.also_from);
            senders.push(line.from);
            senders.extend(line.also_from);
            let mut once = BTreeSet::new();
            senders.retain(|name| once.insert(name.clone()));
            line.from = senders.remove(0);
            line.also_from = senders;
            line.groups.extend(earlier.groups);
            line.groups.sort();
            line.groups.dedup();
        }
        if did != Did::Changed {
            line.groups.clear();
        }
        self.0.insert(line.record.clone(), (did, line));
    }

    fn summary(self, at: String) -> Summary {
        let mut summary = Summary { at, new: vec![], changed: vec![], deleted: vec![] };
        for (did, line) in self.0.into_values() {
            match did {
                Did::New => summary.new.push(line),
                Did::Changed => summary.changed.push(line),
                Did::Deleted => summary.deleted.push(line),
            }
        }
        for list in [&mut summary.new, &mut summary.changed, &mut summary.deleted] {
            list.sort_by(|a, b| (&a.label, &a.from).cmp(&(&b.label, &b.from)));
        }
        summary
    }
}

/// What a set of changes does, for the "what changed" list (built after the
/// apply) and the list of what applies with a settle. Photos and documents are
/// listed under their record.
fn summarize(
    conn: &Connection,
    changes: &[&Change],
    names: &BTreeMap<String, String>,
    at: String,
) -> Summary {
    let mut lines = Lines::default();
    let mut labels: BTreeMap<&str, String> = BTreeMap::new();
    let mut ordered = changes.to_vec();
    // A field's change stands over a photo's or document's deletion, whose name
    // was read before the apply.
    ordered.sort_by_key(|c| matches!(c.kind.as_str(), "photo" | "document"));
    for change in ordered {
        // Named as it is now; what was deleted, as it was (042 research.md §8).
        let label = labels.entry(&change.record).or_insert_with(|| {
            link::label(conn, &change.kind, &change.uid)
                .or_else(|| change.label.clone())
                .unwrap_or_default()
        });
        let (did, group) = match (change.kind.as_str(), change.field_group.as_str()) {
            ("photo", _) => (Did::Changed, Some("Photos".to_owned())),
            ("document", _) => (Did::Changed, Some("Documents".to_owned())),
            (_, "added") => (Did::New, None),
            (_, "deleted") => (Did::Deleted, None),
            (kind, group) => (Did::Changed, Some(group_label(kind, group))),
        };
        lines.add(
            did,
            Line {
                label: label.clone(),
                groups: group.into_iter().collect(),
                from: name_of(names, &change.from).to_owned(),
                also_from: Vec::new(),
                record: change.record.clone(),
            },
        );
    }
    lines.summary(at)
}

/// The changes a settle would apply without asking: none of `rows`'.
fn others_of(
    conn: &Connection,
    changes: &[Change],
    rows: &[Conflict],
    names: &BTreeMap<String, String>,
) -> Others {
    let asked: BTreeSet<&String> = rows.iter().flat_map(|row| &row.keys).collect();
    let rest: Vec<&Change> =
        changes.iter().filter(|c| c.status == Status::Change && !asked.contains(&c.key)).collect();
    Others {
        summary: summarize(conn, &rest, names, String::new()),
        seen: changes.iter().map(|c| (c.key.clone(), c.incoming.clone())).collect(),
    }
}

/// The keys a refused save names (042 Clarification 2). A database, file or
/// space failure is not a refusal: declining a change doesn't mend it.
fn refused_keys(err: &CommandError) -> Option<Vec<String>> {
    const FAILURES: [&str; 5] = [
        "INTERNAL_ERROR",
        "DISK_FULL",
        "INSUFFICIENT_SPACE",
        "DATABASE_DAMAGED",
        CommandError::DATABASE_UNAVAILABLE,
    ];
    if FAILURES.contains(&err.code.as_str()) {
        return None;
    }
    let keys = err.details.as_ref()?.get("keys")?.as_array()?;
    let keys: Vec<String> = keys.iter().filter_map(|k| k.as_str().map(str::to_owned)).collect();
    (!keys.is_empty()).then_some(keys)
}

/// Every save the rules would refuse, as rows to ask about: the trial is run
/// again with each refused item declined, until nothing more is refused.
fn refusals(
    conn: &Connection,
    folder: &Path,
    chosen: &BTreeMap<String, Choice>,
    changes: &[Change],
    names: &BTreeMap<String, String>,
) -> Result<Vec<Conflict>, CommandError> {
    let mut declined = chosen.clone();
    let mut rows = Vec::new();
    for _ in 0..200 {
        match link::trial(conn, folder, &declined) {
            Ok(()) => break,
            Err(err) => {
                let Some(keys) = refused_keys(&err) else { return Err(err) };
                // Some of an incoming thing is saved whatever is chosen.
                if keys.iter().all(|key| declined.get(key) == Some(&Choice::Mine)) {
                    return Err(err);
                }
                let first = changes.iter().find(|c| c.key == keys[0]);
                let mut row = match first {
                    Some(change) => conflict_of(change, names, false),
                    None => {
                        let mut parts = keys[0].splitn(3, ':');
                        let kind = parts.next().unwrap_or_default().to_owned();
                        let uid = parts.next().unwrap_or_default().to_owned();
                        let group = parts.next().unwrap_or_default().to_owned();
                        Conflict {
                            key: keys[0].clone(),
                            group_label: group_label(&kind, &group),
                            kind,
                            uid,
                            field_group: group,
                            from: String::new(),
                            label: None,
                            mine: None,
                            theirs: None,
                            refusal: None,
                            choices: Vec::new(),
                            keys: Vec::new(),
                        }
                    }
                };
                row.mine = None;
                row.theirs = None;
                row.refusal = Some(err.message.clone());
                // Only declining what the rules refuse can settle it.
                row.choices = vec![ChoiceOption { value: "mine", label: "Keep mine" }];
                row.keys = keys.clone();
                for key in keys {
                    declined.insert(key, Choice::Mine);
                }
                rows.push(row);
            }
        }
    }
    Ok(rows)
}

/// The rows to ask about after an apply that failed: the rehearsal runs only
/// for a refusal (041 FR-020). Any other failure, a stop, and a rehearsal that
/// finds nothing are the apply's own error.
fn rows_after_refusal(
    conn: &Connection,
    folder: &Path,
    chosen: &BTreeMap<String, Choice>,
    changes: &[Change],
    names: &BTreeMap<String, String>,
    err: CommandError,
    stop_asked: bool,
) -> Result<Vec<Conflict>, CommandError> {
    if stop_asked || refused_keys(&err).is_none() {
        return Err(err);
    }
    let rows = refusals(conn, folder, chosen, changes, names)?;
    if rows.is_empty() {
        return Err(err);
    }
    Ok(rows)
}

fn is_unreachable(err: &CommandError) -> bool {
    err.code == UNREACHABLE
}

/// What a step of a cycle found, kept in memory after it.
struct Step {
    result: Cycle,
    written: usize,
    arrived: bool,
    conflicts: Vec<Conflict>,
    others: Option<Others>,
    summary: Option<Summary>,
    problems: Vec<ProblemView>,
    held: Vec<HeldView>,
    refused: Vec<RefusedView>,
    refused_more: usize,
    notice_waiting: bool,
    applied: bool,
    /// The pages were told of the apply when it committed.
    told: bool,
    /// The apply was left for later.
    deferred: bool,
    /// The folder couldn't be read.
    unread: bool,
}

impl Step {
    fn of(result: Cycle) -> Self {
        Self {
            result,
            written: 0,
            arrived: false,
            conflicts: Vec::new(),
            others: None,
            summary: None,
            problems: Vec::new(),
            held: Vec::new(),
            refused: Vec::new(),
            refused_more: 0,
            notice_waiting: false,
            applied: false,
            told: false,
            deferred: false,
            unread: false,
        }
    }

    /// Whether this step's write carries everything saved so far.
    fn sent(&self) -> bool {
        self.written > 0 || self.result == Cycle::Applied
    }

    /// Says once that the folder was read only in part.
    fn say_too_many(&mut self) {
        if !self.problems.iter().any(|p| p.kind == "tooMany") {
            self.problems.push(ProblemView { kind: "tooMany", copy: None, copy_id: None });
        }
    }

    /// What the comparison found besides changes: problems, held and refused
    /// files.
    fn describe(&mut self, comparison: &link::Comparison, names: &BTreeMap<String, String>) {
        self.problems = problem_views(&comparison.problems, names);
        self.held = held_views(&comparison.held, names);
        self.refused = comparison
            .refused
            .iter()
            .take(REFUSED_SHOWN)
            .map(|(file, reason)| RefusedView { file: file.clone(), reason: *reason })
            .collect();
        self.refused_more = comparison.refused.len().saturating_sub(REFUSED_SHOWN);
    }
}

/// How many refused files are kept and shown: the rest are counted (042
/// FR-027), since anyone who can reach the folder can plant them.
const REFUSED_SHOWN: usize = 100;

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn problem_views(problems: &[Problem], names: &BTreeMap<String, String>) -> Vec<ProblemView> {
    let named = |copy: &String, kind| ProblemView {
        kind,
        copy: Some(name_of(names, copy).to_owned()),
        copy_id: names.contains_key(copy).then(|| copy.clone()),
    };
    problems
        .iter()
        .map(|problem| match problem {
            Problem::Mismatch { copy } => named(copy, "mismatch"),
            Problem::Numbering { copy } => named(copy, "numbering"),
            Problem::Tampering { copy } => named(copy, "tampering"),
            Problem::LeftOut => ProblemView { kind: "leftOut", copy: None, copy_id: None },
            Problem::TooMany => ProblemView { kind: "tooMany", copy: None, copy_id: None },
        })
        .collect()
}

fn held_views(
    held: &[(String, link::WaitReason)],
    names: &BTreeMap<String, String>,
) -> Vec<HeldView> {
    held.iter()
        .filter_map(|(file, reason)| {
            let (copy, number) = link::parse_file_name(file)?;
            Some(HeldView {
                copy_name: name_of(names, &copy).to_owned(),
                copy_id: copy,
                number,
                reason: *reason,
            })
        })
        .collect()
}

/// What bounds this session's scans of the folder: they stop with `canceled`,
/// read no more than the scan limits, and never read a file twice (042 FR-027).
fn watch_of(
    session: &Session,
    id: SessionId,
    canceled: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Result<link::Watch, CommandError> {
    let seen = session.inspect(id, |open| Ok(open.exchange.seen.clone()))?;
    Ok(link::Watch { canceled, seen })
}

/// What reading found, kept while pages are let in.
struct Reading {
    step: Step,
    /// What there is to decide and apply, or `None` when the cycle ends here.
    comparison: Option<Compared>,
    /// The connection's count of changes when it was compared.
    changes: u64,
}

struct Compared {
    comparison: link::Comparison,
    names: BTreeMap<String, String>,
    /// The folder's files, listed before the changes were.
    files: Option<Vec<String>>,
}

/// The first part of a cycle (042 data-model.md "State transitions of the
/// cycle"): reads what other copies wrote.
fn read_step(
    conn: &Connection,
    folder: &Path,
    canceled: &dyn Fn() -> bool,
) -> Result<Reading, CommandError> {
    let names = copy_names(conn)?;
    let files = link::finished_names(folder).ok();
    let done = |step| Ok(Reading { step, comparison: None, changes: conn.total_changes() });
    let comparison = match link::compare(conn, folder) {
        Ok(comparison) => comparison,
        Err(err) if is_unreachable(&err) => {
            return done(Step { unread: true, ..Step::of(Cycle::FolderUnreachable) });
        }
        Err(err) => return Err(err),
    };
    let mut step = Step::of(Cycle::Nothing);
    step.describe(&comparison, &names);
    if link::notices(conn)?.iter().any(|n| n.needs_answer) {
        step.result = Cycle::NoticeWaiting;
        step.notice_waiting = true;
        return done(step);
    }
    if canceled() {
        return Err(stopped());
    }
    let comparison = Some(Compared { comparison, names, files });
    Ok(Reading { step, comparison, changes: conn.total_changes() })
}

/// The second part: applies what needs no decision and asks about what does.
/// `form_open` defers the apply, never the write; it is asked again just before
/// the apply. What it leaves is then written ([`write_out`]).
fn apply_step(
    conn: &Connection,
    folder: &Path,
    form_open: &dyn Fn() -> bool,
    at: String,
    canceled: &dyn Fn() -> bool,
    mut step: Step,
    compared: Compared,
) -> Result<Step, CommandError> {
    let Compared { comparison, names, files: before } = compared;
    let files = || link::finished_names(folder).ok();
    if form_open() {
        return Ok(defer(step));
    }
    let mut conflicts: Vec<Conflict> = comparison
        .changes
        .iter()
        .filter(|c| c.status == Status::Conflict)
        .map(|c| conflict_of(c, &names, false))
        .collect();
    let mut held = BTreeSet::new();
    if conflicts.is_empty() {
        // Asked at the commit, so that a form opened while applying leaves it
        // all waiting (042 FR-007), as does a file that arrived after the
        // changes were listed: what is applied is what gets listed (042 FR-010).
        let veto = || form_open() || files() != before;
        match link::apply_unless(conn, folder, &BTreeMap::new(), &veto) {
            Ok(Some(kept)) => held = kept,
            Ok(None) => return Ok(defer(step)),
            Err(err) => {
                let none = BTreeMap::new();
                let changes = &comparison.changes;
                conflicts =
                    rows_after_refusal(conn, folder, &none, changes, &names, err, canceled())?;
            }
        }
    }
    if !conflicts.is_empty() {
        step.result = Cycle::Conflicts;
        step.others = Some(others_of(conn, &comparison.changes, &conflicts, &names));
        step.conflicts = conflicts;
        return Ok(step);
    }
    let taken: Vec<&Change> =
        comparison.changes.iter().filter(|c| !held.contains(&c.key)).collect();
    if !taken.is_empty() {
        step.summary = Some(summarize(conn, &taken, &names, at));
        step.applied = true;
        step.result = Cycle::Applied;
    }
    Ok(step)
}

/// Leaves the apply for later: only this copy's changes go out.
fn defer(mut step: Step) -> Step {
    step.result = Cycle::Deferred;
    step.deferred = true;
    step
}

/// How many content hashes are saved between commits.
const HASHES_AT_ONCE: usize = 100;

/// Saves the content hashes still missing (042 SC-007), letting in whatever
/// waits for the database after each one. A stop keeps those saved. A hash
/// that can't be saved fails nothing here: the send hashes what it needs.
fn fill_hashes(
    session: &Session,
    id: SessionId,
    guard: &OperationGuard<'_>,
) -> Result<(), CommandError> {
    match save_hashes(session, id, guard) {
        Err(err) if !guard.is_canceled() => {
            log::warn!("content hashes couldn't be saved: {}", err.code);
            Ok(())
        }
        saved => saved,
    }
}

fn save_hashes(
    session: &Session,
    id: SessionId,
    guard: &OperationGuard<'_>,
) -> Result<(), CommandError> {
    loop {
        // Not a save of the collection, so not recorded as one.
        let more = session.trial_open(id, |open| {
            if guard.is_canceled() {
                return Err(stopped());
            }
            let missing = link::unhashed(&open.conn)?;
            if missing.is_empty() {
                return Ok(false);
            }
            let tx = open.conn.unchecked_transaction().map_err(CommandError::from_db)?;
            let mut saved = 0;
            for item in missing.iter().take(HASHES_AT_ONCE) {
                link::save_hash(&tx, item)?;
                saved += 1;
                if guard.is_canceled() || session.anyone_waiting() {
                    break;
                }
            }
            tx.commit().map_err(CommandError::from_db)?;
            Ok(saved < missing.len())
        })?;
        if !more {
            return Ok(());
        }
        session.let_waiters_in();
    }
}

/// Writes what there is to say at the end of a step.
fn write_out(conn: &Connection, folder: &Path, step: &mut Step) -> Result<(), CommandError> {
    match link::write(conn, folder) {
        Ok(files) => step.written = files.len(),
        // Nothing is written from part of a folder; the person is told.
        Err(err) if err.code == "LINK_TOO_MANY_FILES" => step.say_too_many(),
        // What was applied or found is kept and told when the folder can't take
        // the file; after an apply, whatever stopped the write.
        Err(err)
            if step.applied
                || is_unreachable(&err)
                || err.code == "INSUFFICIENT_SPACE"
                || err.code == "DISK_FULL" =>
        {
            log::warn!("changes couldn't be written: {}", err.code);
            step.result = Cycle::FolderUnreachable;
        }
        Err(err) => return Err(err),
    }
    Ok(())
}

/// Whether a collection has changes no file carries yet.
fn has_unsent(conn: &Connection) -> bool {
    conn.query_row("SELECT EXISTS (SELECT 1 FROM link_change WHERE number IS NULL)", [], |r| {
        r.get(0)
    })
    .unwrap_or(false)
}

fn status_of(state: &crate::session::exchange::ExchangeState) -> StripStatus {
    if state.notice_waiting {
        StripStatus::NoticeWaiting
    } else if !state.conflicts.is_empty() {
        StripStatus::Conflicts
    } else if state.folder.is_none() {
        StripStatus::NoFolder
    } else if state.last_cycle == Some(Cycle::FolderUnreachable) {
        StripStatus::FolderUnreachable
    } else if !state.problems.is_empty() {
        StripStatus::Problem
    } else if state.move_unconfirmed || state.held.iter().any(|h| h.reason == link::WaitReason::Key)
    {
        StripStatus::MoveWaiting
    } else if state.summary.is_some() {
        StripStatus::Changed
    } else {
        StripStatus::None
    }
}

pub mod ops {
    use super::*;
    use crate::commands::databases::ops::{quoted_name, reachable_new_database};
    use crate::models::database::{name_problem, validate_create_location};
    use crate::services::backups::{CopyError, copy_chunked};
    use crate::services::passphrase_dialog::{
        self, Asked, Field, PassphraseDialog, Request, Retry, Shape, Step as DialogStep,
    };
    use crate::services::sandbox::{Need, Reach};
    use crate::services::scratch;
    use crate::session::CloseSend;
    use crate::session::exchange::ExchangeState;
    use crate::session::grants::PickKind;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    type R<T> = Result<T, CommandError>;

    /// What a command needs of the open session to start: the collection is
    /// linked (this copy's id), and where it exchanges.
    fn linked(session: &Session, id: SessionId) -> R<(String, Option<PathBuf>)> {
        session.inspect(id, |open| {
            let copy = link::own_copy(&open.conn)?.ok_or_else(not_linked)?;
            Ok((copy, open.exchange.folder.clone()))
        })
    }

    /// `told`: the pages already heard of the apply.
    fn announce(
        session: &Session,
        before: StripStatus,
        state: &ExchangeState,
        applied: bool,
        told: bool,
    ) {
        if applied && !told {
            session.events().emit("collection:changed", json!({}));
        }
        let status = status_of(state);
        if status != before || applied {
            session.events().emit(
                "link:status",
                json!({ "status": status, "conflictCount": state.conflicts.len() }),
            );
        }
    }

    /// Keeps what a step found in the session, if the session is still the one
    /// it ran in.
    fn keep(session: &Session, id: SessionId, found: &Step, listing: Option<BTreeSet<String>>) {
        let now = now_seconds(session);
        let at = now_text(session);
        let _ = session.inspect_mut(id, |open| {
            let move_unconfirmed = link::move_unconfirmed(&open.conn);
            let state = &mut open.exchange;
            let before = status_of(state);
            state.move_unconfirmed = move_unconfirmed.unwrap_or(state.move_unconfirmed);
            state.last_cycle = Some(found.result);
            state.last_cycle_at = Some(at);
            state.notice_waiting = found.notice_waiting;
            let read = !(found.deferred || found.unread);
            if read {
                state.conflicts = found.conflicts.clone();
                state.others = found.others.clone();
                state.problems = found.problems.clone();
                state.held = found.held.clone();
                state.refused = found.refused.clone();
                state.refused_more = found.refused_more;
            }
            if let Some(summary) = &found.summary {
                state.summary = Some(match state.summary.take() {
                    // Until dismissed, what each apply changed is added to it.
                    Some(earlier) => {
                        let mut lines = Lines::of(earlier);
                        for (did, line) in Lines::of(summary.clone()).0.into_values() {
                            lines.add(did, line);
                        }
                        lines.summary(summary.at.clone())
                    }
                    None => summary.clone(),
                });
            }
            if !found.sent() && state.saved_since_write {
                state.last_saved_at = Some(now);
            }
            if let Some(names) = listing {
                state.folder_names = read.then_some(names);
                state.last_listed_at = Some(now);
            }
            announce(session, before, state, found.applied, found.told);
            Ok(())
        });
    }

    /// The names of the finished files in `folder` that another copy wrote.
    fn listing(folder: &Path, own: &str) -> Option<BTreeSet<String>> {
        let names = link::finished_names(folder).ok()?;
        Some(names.into_iter().filter(|n| !n.starts_with(own)).collect())
    }

    /// Registers the session's one tracked exchange (042 research.md §2): a
    /// lock, a close or a sleep stops it, interrupting its statement. With
    /// `wait` it waits for the operation that is running.
    fn begin_exchange(session: &Session, id: SessionId, wait: bool) -> R<OperationGuard<'_>> {
        begin_exchange_as(session, id, OperationKind::Exchange, wait)
    }

    /// [`begin_exchange`], registered as `kind`, which decides whether a stop
    /// is reported.
    fn begin_exchange_as(
        session: &Session,
        id: SessionId,
        kind: OperationKind,
        wait: bool,
    ) -> R<OperationGuard<'_>> {
        let mut tries = 0;
        loop {
            let interrupt = session.inspect(id, |open| Ok(open.conn.get_interrupt_handle()))?;
            match session.operations().begin(kind, Some(interrupt)) {
                Ok(guard) => {
                    guard.set_stops_with_session();
                    return Ok(guard);
                }
                Err(_) if wait && tries < 200 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(err) => return Err(err),
            }
        }
    }

    /// A write the person asked for, run as the tracked exchange with its
    /// folder scans watched (042 FR-027).
    fn exchanging<T>(
        session: &Session,
        id: SessionId,
        work: impl FnOnce(&OpenDatabase, &OperationGuard<'_>) -> R<T>,
    ) -> R<T> {
        exchanging_as(session, id, OperationKind::Exchange, work)
    }

    /// [`exchanging`], registered as `kind`.
    fn exchanging_as<T>(
        session: &Session,
        id: SessionId,
        kind: OperationKind,
        work: impl FnOnce(&OpenDatabase, &OperationGuard<'_>) -> R<T>,
    ) -> R<T> {
        let guard = begin_exchange_as(session, id, kind, true)?;
        // Before the work, which holds the database until it ends and would
        // otherwise hash whatever is missing in that one hold (042 SC-007).
        fill_hashes(session, id, &guard)?;
        let watch = watch_of(session, id, Some(guard.cancel_flag()))?;
        session.write_open(id, |open| {
            if guard.is_canceled() {
                return Err(stopped());
            }
            link::watching(watch, || work(open, &guard))
        })
    }

    /// The work of a cycle and the folder's listing it saw: reading, applying
    /// and writing each hold the database, and pages are let in between
    /// (042 SC-007).
    fn cycle(
        session: &Session,
        id: SessionId,
        folder: &Path,
        copy: &str,
        guard: &OperationGuard<'_>,
    ) -> R<(Step, Option<BTreeSet<String>>)> {
        let at = now_text(session);
        fill_hashes(session, id, guard)?;
        let watch = watch_of(session, id, Some(guard.cancel_flag()))?;
        let names = link::watching(watch.clone(), || listing(folder, copy));
        let canceled = || guard.is_canceled();
        let still = || if canceled() { Err(stopped()) } else { Ok(()) };
        let read = session.write_open(id, |open| {
            still()?;
            link::watching(watch.clone(), || read_step(&open.conn, folder, &canceled))
        })?;
        if read.comparison.is_none() {
            session.write_open(id, |open| {
                open.exchange.apply_waiting.set(false);
                open.exchange.sent.set(read.step.sent());
                Ok(())
            })?;
            return Ok((read.step, names));
        }
        session.let_waiters_in();
        let mut found = session.write_open(id, |open| {
            still()?;
            // A comparison's rows are on the screen, as a form is (042 FR-007).
            let comparing = open.exchange.compare.is_some() || open.exchange.compare_applying;
            let form_open = || comparing || session.record_form_open(id);
            link::watching(watch.clone(), || {
                // Something saved since the reading: compared again, and this
                // time applied without letting go.
                let read = if open.conn.total_changes() == read.changes {
                    read
                } else {
                    read_step(&open.conn, folder, &canceled)?
                };
                let mut found = match read.comparison {
                    Some(compared) => apply_step(
                        &open.conn, folder, &form_open, at, &canceled, read.step, compared,
                    )?,
                    None => read.step,
                };
                open.exchange.apply_waiting.set(found.deferred);
                // Told before anything else is let in, so that no page edits
                // from the values just replaced. The strip waits for the end.
                if found.applied {
                    session.events().emit("collection:changed", json!({}));
                    found.told = true;
                }
                Ok(found)
            })
        })?;
        // A notice or an unreachable folder found by comparing again ends it.
        if found.notice_waiting || found.unread {
            return Ok((found, names));
        }
        session.let_waiters_in();
        fill_hashes(session, id, guard)?;
        session.let_waiters_in();
        session.write_open(id, |open| {
            still()?;
            link::watching(watch, || write_out(&open.conn, folder, &mut found))?;
            open.exchange.sent.set(found.sent());
            Ok(())
        })?;
        Ok((found, names))
    }

    /// One cycle (042 FR-003 to FR-007). Only the session `id` is worked on.
    pub fn run(session: &Session, id: SessionId, why: Why) -> R<Outcome> {
        let (copy, folder) = linked(session, id)?;
        let Some(folder) = folder else {
            keep(session, id, &Step::of(Cycle::NoFolder), None);
            return Ok(Outcome::of(Cycle::NoFolder));
        };
        let guard = match begin_exchange(session, id, why.waits()) {
            Ok(guard) => guard,
            Err(err) if err.code == "OPERATION_IN_PROGRESS" => return Ok(Outcome::of(Cycle::Busy)),
            Err(err) => return Err(err),
        };
        log::debug!("exchanging changes");
        let found = cycle(session, id, &folder, &copy, &guard);
        let (found, names) = match found {
            Ok(found) => found,
            // A stop (a lock, a close, a quit) is not a failure to report.
            Err(_) if guard.is_canceled() => return Ok(Outcome::of(Cycle::Nothing)),
            Err(err) => return Err(err),
        };
        drop(guard);
        keep(session, id, &found, names);
        log::debug!("exchanged changes: {:?}", found.result);
        Ok(Outcome { result: found.result, written: found.written, arrived: found.arrived })
    }

    /// Runs one cycle of the open collection (042 FR-003, FR-004).
    pub fn exchange(session: &Session, _machine: &MachineSettings, why: Why) -> R<Outcome> {
        let id = session.current_id();
        if id == SessionId::NONE {
            return Err(CommandError::database_closed());
        }
        run(session, id, why)
    }

    /// For the open session: the page's view of the link, from memory and the
    /// link tables. Never reads the folder.
    pub fn get_link_state(session: &Session, id: SessionId) -> R<LinkState> {
        session.inspect(id, |open| {
            let conn = &open.conn;
            let Some(own) = link::own_copy(conn)? else {
                return Ok(LinkState {
                    linked: false,
                    name: None,
                    exchange_folder: open
                        .exchange
                        .folder
                        .as_ref()
                        .map(|folder| folder.to_string_lossy().into_owned()),
                    status: StripStatus::None,
                    conflict_count: 0,
                    copies: Vec::new(),
                    notices: Vec::new(),
                    problems: Vec::new(),
                    held: Vec::new(),
                    refused: Vec::new(),
                    refused_more: 0,
                    last_exchange_at: None,
                    has_summary: false,
                    applied: None,
                    other_changes: None,
                });
            };
            let names = copy_names(conn)?;
            let copies: Vec<CopyView> = link::copies(conn)?
                .into_iter()
                .map(|c| CopyView {
                    is_this_copy: c.id == own,
                    made_by: c.made_by.as_deref().map(|by| name_of(&names, by).to_owned()),
                    id: c.id,
                    name: c.name,
                    made_at: c.made_at,
                    first_opened_at: c.first_opened_at,
                    moved_at: c.moved_at,
                    heard_at: c.heard_at,
                    state: c.state,
                })
                .collect();
            let notices: Vec<NoticeView> = link::notices(conn)?
                .into_iter()
                .map(|n| NoticeView {
                    kind: serde_json::to_value(n.kind)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_default(),
                    about: n.name.clone().unwrap_or_else(|| name_of(&names, &n.about).to_owned()),
                    about_id: n.about,
                    by: name_of(&names, &n.by).to_owned(),
                    name: n.name,
                    id: n.id,
                    at: n.at,
                    received_at: n.received_at,
                    needs_answer: n.needs_answer,
                })
                .collect();
            let state = &open.exchange;
            let mut shown = status_of(state);
            if notices.iter().any(|n| n.needs_answer) {
                shown = StripStatus::NoticeWaiting;
            }
            Ok(LinkState {
                linked: true,
                name: names.get(&own).cloned(),
                exchange_folder: state.folder.as_ref().map(|f| f.to_string_lossy().into_owned()),
                status: shown,
                conflict_count: state.conflicts.len(),
                copies,
                notices,
                problems: state.problems.clone(),
                held: state.held.clone(),
                refused: state.refused.clone(),
                refused_more: state.refused_more,
                last_exchange_at: state.last_cycle_at.clone(),
                has_summary: state.summary.is_some(),
                applied: state.summary.as_ref().map(Applied::of),
                other_changes: state.others.as_ref().map(|others| others.summary.clone()),
            })
        })
    }

    /// The last comparison's rows that need a choice (042 FR-005).
    pub fn list_conflicts(session: &Session, id: SessionId) -> R<Vec<Conflict>> {
        session.inspect_mut(id, |open| {
            link::own_copy(&open.conn)?.ok_or_else(not_linked)?;
            open.exchange.listed = open.exchange.conflicts.clone();
            open.exchange.listed_others =
                open.exchange.others.as_ref().map(|o| o.seen.clone()).unwrap_or_default();
            Ok(open.exchange.listed.clone())
        })
    }

    /// What the last apply changed, until it is dismissed.
    pub fn take_changes_summary(session: &Session, id: SessionId) -> R<Option<Summary>> {
        session.inspect(id, |open| Ok(open.exchange.summary.clone()))
    }

    pub fn dismiss_changes_summary(session: &Session, id: SessionId) -> R<()> {
        session.inspect_mut(id, |open| {
            let before = status_of(&open.exchange);
            open.exchange.summary = None;
            announce(session, before, &open.exchange, false, false);
            Ok(())
        })
    }

    /// The row's choices, spread to the changes a refused save was for.
    fn expand(
        rows: &[Conflict],
        choices: &BTreeMap<String, Choice>,
    ) -> R<BTreeMap<String, Choice>> {
        let mut all = BTreeMap::new();
        for row in rows {
            let choice = *choices.get(&row.key).ok_or_else(choice_needed)?;
            for key in &row.keys {
                all.insert(key.clone(), choice);
            }
        }
        Ok(all)
    }

    /// Applies the person's choices, with everything that needs none, and writes
    /// (042 FR-005). A choice the save rules refuse comes back as a row.
    pub fn settle_conflicts(
        session: &Session,
        _machine: &MachineSettings,
        id: SessionId,
        choices: BTreeMap<String, Choice>,
    ) -> R<Outcome> {
        let (copy, folder) = linked(session, id)?;
        let folder = folder.ok_or_else(no_folder)?;
        // What the person was shown, which a cycle may since have replaced.
        let (listed, listed_others) = session.inspect(id, |open| {
            Ok((open.exchange.listed.clone(), open.exchange.listed_others.clone()))
        })?;
        let all = expand(&listed, &choices)?;
        let at = now_text(session);
        let names = listing(&folder, &copy);
        let found = exchanging(session, id, |open, guard| {
            refuse_form(session, id)?;
            let conn = &open.conn;
            let names = copy_names(conn)?;
            let files = || link::finished_names(&folder).ok();
            let before = files();
            let comparison = link::compare(conn, &folder)?;
            // A refused save stays listed until one of its changes has a newer
            // value, which is then tried.
            let newer = |c: &Change| listed_others.get(&c.key) != Some(&c.incoming);
            let (retried, standing): (Vec<&Conflict>, Vec<&Conflict>) =
                listed.iter().filter(|row| row.refusal.is_some()).partition(|row| {
                    comparison.changes.iter().any(|c| row.keys.contains(&c.key) && newer(c))
                });
            let mut declined = all.clone();
            declined.retain(|key, _| !retried.iter().any(|row| row.keys.contains(key)));
            // A conflict that is new, or whose values changed, is asked again.
            let stale =
                comparison.changes.iter().filter(|c| c.status == Status::Conflict).any(|c| {
                    !listed.iter().any(|row| {
                        row.keys.contains(&c.key)
                            && (row.refusal.is_some()
                                || (&row.mine, &row.theirs) == (&c.mine, &c.theirs))
                    })
                });
            // So is any change that wasn't shown, or has a newer value: nothing
            // is applied that the person didn't see.
            let unshown = comparison.changes.iter().any(newer);
            let ask_again = |still: Vec<Conflict>| {
                let mut found = Step::of(Cycle::Conflicts);
                found.arrived = stale || unshown;
                found.describe(&comparison, &names);
                // Refused saves still listed are declined, so `still` lacks them.
                let rows: Vec<Conflict> = standing
                    .iter()
                    .filter(|row| comparison.changes.iter().any(|c| row.keys.contains(&c.key)))
                    .map(|row| (*row).clone())
                    .chain(still)
                    .collect();
                let covered: BTreeSet<&String> = rows.iter().flat_map(|row| &row.keys).collect();
                let ordinary: Vec<Conflict> = comparison
                    .changes
                    .iter()
                    .filter(|c| c.status == Status::Conflict && !covered.contains(&c.key))
                    .map(|c| conflict_of(c, &names, false))
                    .collect();
                found.conflicts = ordinary.into_iter().chain(rows).collect();
                found.others = Some(others_of(conn, &comparison.changes, &found.conflicts, &names));
                Ok(found)
            };
            if stale || unshown {
                let still = refusals(conn, &folder, &declined, &comparison.changes, &names)?;
                return ask_again(still);
            }
            if guard.is_canceled() {
                return Err(stopped());
            }
            // Asked again at the commit, for a form opened or a file arrived
            // meanwhile.
            let veto = || session.record_form_open(id) || files() != before;
            let held = match link::apply_unless(conn, &folder, &all, &veto) {
                Ok(Some(held)) => held,
                Ok(None) if session.record_form_open(id) => return Err(form_is_open()),
                Ok(None) => return Err(files_arrived()),
                Err(err) => {
                    let changes = &comparison.changes;
                    let stop = guard.is_canceled();
                    let still =
                        rows_after_refusal(conn, &folder, &declined, changes, &names, err, stop)?;
                    return ask_again(still);
                }
            };
            let taken = |c: &&Change| match c.status {
                Status::Change => all.get(&c.key) != Some(&Choice::Mine),
                Status::Conflict => all.get(&c.key) == Some(&Choice::Theirs),
            };
            let kept: Vec<&Change> =
                comparison.changes.iter().filter(|c| taken(c) && !held.contains(&c.key)).collect();
            let mut found = Step::of(Cycle::Applied);
            found.summary = (!kept.is_empty()).then(|| summarize(conn, &kept, &names, at));
            found.applied = true;
            found.describe(&comparison, &names);
            write_out(conn, &folder, &mut found)?;
            // Set until here so that a failed write keeps what was found.
            found.applied = !kept.is_empty();
            open.exchange.sent.set(found.sent());
            Ok(found)
        })?;
        keep(session, id, &found, names);
        Ok(Outcome { result: found.result, written: found.written, arrived: found.arrived })
    }

    /// Whether files can be listed and made in `folder`. Tried rather than read
    /// from its attributes: Windows marks writable folders read-only.
    fn usable(folder: &Path) -> bool {
        let Ok(random) = db::random_hex(8) else { return false };
        let probe = folder.join(format!(".hoplodex-probe-{random}"));
        let made = std::fs::read_dir(folder).is_ok() && scratch::create(&probe).is_ok();
        if made && let Err(err) = std::fs::remove_file(&probe) {
            log::warn!("a probe file couldn't be deleted: {err}");
        }
        made
    }

    /// Whether the machine's list and the session agree on `folder`: set only
    /// from a folder the person picked.
    pub fn set_exchange_folder(
        session: &Session,
        machine: &MachineSettings,
        id: SessionId,
        folder: &Path,
    ) -> R<Outcome> {
        if !usable(folder) {
            return Err(CommandError::new(
                UNREACHABLE,
                "HoploDex can't use that folder. Choose a folder it can read and write.",
            ));
        }
        let path = session.inspect(id, |open| Ok(open.path.clone()))?;
        machine.set_exchange_folder(&path, folder);
        let linked = session.inspect_mut(id, |open| {
            open.exchange.folder = Some(folder.to_owned());
            Ok(link::own_copy(&open.conn)?.is_some())
        })?;
        if !linked {
            return Ok(Outcome::of(Cycle::Nothing));
        }
        run(session, id, Why::Now)
    }

    /// The page's report that a record form is open (042 FR-007): incoming
    /// changes wait for it to close, then a cycle runs if one waited.
    pub fn set_record_form_open(
        session: &Session,
        _machine: &MachineSettings,
        id: SessionId,
        open: bool,
    ) -> R<Option<Outcome>> {
        let was = session.set_record_form_open(id, open)?;
        if was && !open {
            return catch_up(session, id);
        }
        Ok(None)
    }

    /// Makes a linked copy at `destination`, turning the link on if it is off
    /// (042 FR-013). `passphrase` is proved against the open file first.
    pub fn make_linked_copy(
        session: &Session,
        machine: &MachineSettings,
        id: SessionId,
        passphrase: &Passphrase,
        input: MakeLinkedCopy,
    ) -> R<MadeCopy> {
        let (own, folder) = session
            .inspect(id, |open| Ok((link::own_copy(&open.conn)?, open.exchange.folder.clone())))?;
        let folder = folder.ok_or_else(no_folder)?;
        let mut problems = std::collections::HashMap::new();
        if let Some(problem) = name_problem(&input.name) {
            problems.insert("newName".to_owned(), problem.to_owned());
        }
        match (&own, &input.this_name) {
            (None, Some(name)) => {
                if let Some(problem) = name_problem(name) {
                    problems.insert("thisName".to_owned(), problem.to_owned());
                }
            }
            (None, None) => {
                problems.insert("thisName".to_owned(), "Enter a name.".to_owned());
            }
            _ => {}
        }
        if !problems.is_empty() {
            return Err(CommandError::validation("Check the names.", problems));
        }
        let copy = exchanging_as(session, id, OperationKind::MakeLinkedCopy, |open, guard| {
            let conn = &open.conn;
            let dir = conn
                .path()
                .and_then(|p| Path::new(p).parent())
                .map(Path::to_owned)
                .unwrap_or_default();
            match db::verify_passphrase(conn, passphrase, &dir) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(CommandError::passphrase_incorrect(None, None)
                        .on_field("passphrase", "That isn't this database's passphrase."));
                }
                Err(err) => {
                    log::error!("could not check the passphrase: {}", err.for_log());
                    return Err(CommandError::new(
                        "INTERNAL_ERROR",
                        "The passphrase couldn't be checked.",
                    ));
                }
            }
            if guard.is_canceled() {
                return Err(stopped());
            }
            // A stopped copy is overwritten after the lock, not before it
            // (003 FR-037); when the app is exiting, here, so the exit can't
            // cut it short.
            let discard = |half_made: &Path| {
                if guard.is_canceled() && !guard.is_app_exiting() {
                    let half_made = half_made.to_owned();
                    session.spawn_tracked(move || super::delete_scratch(&half_made));
                } else {
                    super::delete_scratch(half_made);
                }
            };
            let copy = link::make_copy_discarding(
                conn,
                &machine.identity(),
                passphrase,
                &input.destination,
                &folder,
                input.this_name.as_deref().unwrap_or_default(),
                &input.name,
                &discard,
            )?;
            // The copy passed its check, so a lock from here on doesn't
            // report it stopped.
            guard.set_replacing(true);
            open.exchange.sent.set(true);
            Ok(copy)
        })?;
        announce_all(session, id);
        Ok(MadeCopy { copy_id: copy })
    }

    /// Tells the page the status may have changed.
    fn announce_all(session: &Session, id: SessionId) {
        let _ = session.inspect(id, |open| {
            session.events().emit(
                "link:status",
                json!({ "status": status_of(&open.exchange), "conflictCount": open.exchange.conflicts.len() }),
            );
            Ok(())
        });
    }

    /// Answers what another copy reported, then runs a cycle (042 FR-012).
    pub fn answer_link_notice(
        session: &Session,
        _machine: &MachineSettings,
        id: SessionId,
        notice: &str,
        answer: Answer,
    ) -> R<Answered> {
        let (_, folder) = linked(session, id)?;
        let folder = folder.ok_or_else(no_folder)?;
        let removal = session.inspect(id, |open| {
            Ok(link::notices(&open.conn)?
                .iter()
                .any(|n| n.id == notice && n.kind == NoticeKind::Removed))
        })?;
        exchanging(session, id, |open, _| link::answer(&open.conn, &folder, notice, answer))?;
        Ok(Answered { offer_passphrase_change: removal && answer == Answer::Accept })
    }

    /// Removes another copy (lost, taken), then runs a cycle (042 FR-012).
    pub fn remove_linked_copy(
        session: &Session,
        _machine: &MachineSettings,
        id: SessionId,
        copy: &str,
    ) -> R<()> {
        let (_, folder) = linked(session, id)?;
        let folder = folder.ok_or_else(no_folder)?;
        exchanging(session, id, |open, _| link::remove_copy(&open.conn, &folder, copy))?;
        Ok(())
    }

    /// Gives up on a file that is gone for good (042 FR-001), then runs a cycle.
    pub fn give_up_file(session: &Session, id: SessionId, copy: &str, number: u64) -> R<()> {
        linked(session, id)?;
        exchanging(session, id, |open, _| link::give_up(&open.conn, copy, number))?;
        Ok(())
    }

    /// Unlinks this copy (042 FR-015). With `send_first` its unsent changes go
    /// first; an unreachable folder refuses and changes nothing.
    pub fn unlink_collection(
        session: &Session,
        machine: &MachineSettings,
        id: SessionId,
        send_first: bool,
    ) -> R<()> {
        let (_, folder) = linked(session, id)?;
        let folder = folder.ok_or_else(no_folder)?;
        exchanging(session, id, |open, _| {
            if send_first {
                link::write_before_unlink(&open.conn, &folder)?;
            }
            link::unlink(&open.conn, &folder)
        })?;
        let path = session.inspect_mut(id, |open| {
            open.exchange = ExchangeState::default();
            Ok(open.path.clone())
        })?;
        machine.clear_exchange_folder(&path);
        announce_all(session, id);
        Ok(())
    }

    /// Opens a linked copy of another computer here (042 FR-014). Needs no
    /// session: the collection isn't open.
    pub fn move_linked_copy_here(
        session: &Session,
        machine: &MachineSettings,
        path: &Path,
        passphrase: &Passphrase,
    ) -> R<()> {
        // A sleep or a screen lock stops it before the copy's keys change
        // (042 FR-014, 003 FR-037).
        let operation = session.operations().begin(OperationKind::MoveLinkedCopy, None)?;
        operation.set_stops_with_session();
        link::move_here_unless(path, passphrase, &machine.identity(), &|| operation.is_canceled())
    }

    /// Sends this copy's unsent changes before the connection closes (042
    /// FR-011), once the close is announced. A folder that can't be written
    /// doesn't fail the close: the chooser says the changes were not sent. It
    /// runs on the closing thread and holds the session while it writes; a
    /// folder that hangs is given up on (`link/folder.rs`).
    pub fn send_at_close(session: &Session, id: SessionId) {
        // Held, not inspected: an immediate close that came first still says
        // that nothing was sent.
        let (path, folder, unsent, seen) = {
            let held = session.hold_for_close();
            let Some(open) = held.as_ref().filter(|open| open.session_id == id) else {
                return;
            };
            let ready = link::own_copy(&open.conn).ok().flatten().is_some()
                && !open.storage_lost
                && open.fingerprint.check(&open.path)
                    == crate::session::fingerprint::FingerprintCheck::Same;
            if !ready {
                return;
            }
            (
                open.path.clone(),
                open.exchange.folder.clone(),
                has_unsent(&open.conn),
                open.exchange.seen.clone(),
            )
        };
        let sent = match folder.as_deref() {
            Some(folder) => {
                log::debug!("sending changes at a close");
                write_at_close(session, id, folder, seen).is_ok()
            }
            _ => false,
        };
        if !sent && unsent {
            log::warn!("changes could not be sent at a close");
            session.events().notice(ChooserNotice::ChangesNotSent {
                database_path: path.to_string_lossy().into_owned(),
            });
        }
    }

    /// A sleep or shutdown stops it (003 FR-037, 042 FR-011); a quit, which
    /// waits for the close under way, doesn't.
    fn write_at_close(
        session: &Session,
        id: SessionId,
        folder: &Path,
        seen: Arc<Mutex<link::Seen>>,
    ) -> R<()> {
        let canceled = Arc::new(AtomicBool::new(false));
        let watch = link::Watch { canceled: Some(Arc::clone(&canceled)), seen };
        session.write_housekeeping(id, |conn| {
            {
                let mut closing = session.closing();
                if closing.immediate.is_some() {
                    return Err(stopped());
                }
                let interrupt = conn.get_interrupt_handle();
                closing.send = Some(CloseSend { canceled, interrupt });
            }
            let written = link::watching(watch, || link::write(conn, folder));
            session.closing().send = None;
            written.map(|_| ())
        })
    }

    /// Lists what another copy's file holds that this collection doesn't or holds
    /// differently (042 FR-022 to FR-025). The file is copied beside the
    /// collection and opened with `passphrase`; the copy and its connection are
    /// kept, in memory, until [`discard_other_copy`], a lock, a close or a quit.
    pub fn compare_other_copy(
        session: &Session,
        id: SessionId,
        other: &Path,
        passphrase: &Passphrase,
    ) -> R<Vec<Conflict>> {
        let unreadable =
            || CommandError::new("LINK_COPY_UNREADABLE", "That copy couldn't be opened.");
        let locks = session.lock_generation();
        let (own, database_id) =
            session.inspect(id, |open| Ok((open.path.clone(), open.database_id.clone())))?;
        check_other_copy(&own, other)?;
        // The other file is copied and checked outside the session's lock, so
        // a lock or a sleep doesn't wait for it.
        let guard = begin_exchange(session, id, true)?;
        // Only one comparison at a time.
        session.inspect_mut(id, |open| {
            open.exchange.compare = None;
            Ok(())
        })?;
        let dir = own.parent().map(Path::to_owned).unwrap_or_default();
        sweep_compare_scratch(&dir, &database_id);
        let random = db::random_hex(8).map_err(|_| unreadable())?;
        let path = dir.join(format!("{}{random}.hoplodex", compare_prefix(&database_id)));
        let out = scratch::create(&path).map_err(|_| unreadable())?;
        // A lock or a stop interrupts the check and the upgrade, and is seen
        // before each, so nothing keyed is made after it (042 FR-025, 003
        // FR-037).
        let stopped_meanwhile = || guard.is_canceled() || session.lock_generation() != locks;
        // Declared before the connection, so it is closed before this goes.
        let mut scratch = Unheld(Some(ScratchCopy(path.clone())), session, &stopped_meanwhile);
        let not_copied = |err: std::io::Error| {
            log::warn!("a copy to compare couldn't be made: {err}");
            unreadable()
        };
        // Only the contents: a read-only file's permissions would keep the copy
        // from being brought up to date and wiped.
        let source = std::fs::File::open(other).map_err(not_copied)?;
        // Once per block: the first report comes before any is copied.
        let mut block_copied = |done: u64, _: u64| {
            if done > 0 {
                let _ = link::testing::check(link::testing::Step::ComparisonBlockCopied);
            }
        };
        match copy_chunked(&source, out, &stopped_meanwhile, &mut block_copied) {
            Ok(()) => {}
            Err(CopyError::Stopped) => return Err(stopped()),
            Err(CopyError::Io(err)) => return Err(not_copied(err)),
        }
        drop(source);
        link::testing::check(link::testing::Step::ComparisonCopied)?;
        if stopped_meanwhile() {
            return Err(stopped());
        }
        let checked = db::check_read_copy(&path, passphrase, &stopped_meanwhile);
        if stopped_meanwhile() {
            return Err(stopped());
        }
        let conn = checked.map_err(|err| match err {
            db::OpenError::PassphraseIncorrect => CommandError::passphrase_incorrect(None, None)
                .on_field("passphrase", "That isn't this copy's passphrase."),
            _ => unreadable(),
        })?;
        link::testing::check(link::testing::Step::ComparisonChecked)?;
        if stopped_meanwhile() {
            return Err(stopped());
        }
        let (conn, upgraded) =
            db::stoppable(conn, &stopped_meanwhile, |conn| link::upgrade_copy(conn, &path));
        if stopped_meanwhile() {
            return Err(stopped());
        }
        upgraded?.map_err(|_| unreadable())?;
        link::testing::check(link::testing::Step::ComparisonUpgraded)?;
        // Listing looks for a stop between records, as applying does.
        let watch = watch_of(session, id, Some(guard.cancel_flag()))?;
        session.inspect_mut(id, |open| {
            // Nothing is held past a lock that came meanwhile (042 FR-025).
            if guard.is_canceled() || session.lock_generation() != locks {
                return Err(stopped());
            }
            let rows = link::watching(watch, || compared_rows(&open.conn, &conn))
                .map_err(|err| if guard.is_canceled() { stopped() } else { err })?;
            let shown = rows.clone();
            let _scratch = scratch.0.take().expect("not held yet");
            open.exchange.compare = Some(CompareHeld { rows, conn: Some(conn), _scratch });
            Ok(shown)
        })
    }

    /// Takes what was chosen from the compared copy, all or nothing, and deletes
    /// nothing that wasn't chosen (042 FR-024).
    pub fn apply_other_copy(
        session: &Session,
        _machine: &MachineSettings,
        id: SessionId,
        choices: BTreeMap<String, Choice>,
    ) -> R<OtherApplied> {
        // Before the comparison is looked at, and again where it is applied.
        refuse_form(session, id)?;
        let locks = session.lock_generation();
        let mut held = session.inspect_mut(id, |open| {
            let held = open.exchange.compare.as_mut().ok_or_else(|| {
                CommandError::new("LINK_COPY_UNREADABLE", "There is no copy being compared.")
            })?;
            if held.rows.iter().any(|row| !choices.contains_key(&row.key)) {
                return Err(choice_needed());
            }
            // Out of the session while it is applied, and put back after.
            open.exchange.compare_applying = true;
            Ok(open.exchange.compare.take().expect("checked above"))
        })?;
        let conn =
            std::rc::Rc::new(held.conn.take().expect("a held comparison has its connection"));
        let applied = exchanging(session, id, |open, _| {
            // A row that is new, or whose values changed, is listed again.
            let now = compared_rows(&open.conn, &conn)?;
            let stale = now.iter().any(|row| {
                !held.rows.iter().any(|listed| {
                    (&listed.key, &listed.mine, &listed.theirs)
                        == (&row.key, &row.mine, &row.theirs)
                })
            });
            if stale {
                let err = rows_changed(&now);
                held.rows = now;
                return Err(err);
            }
            refuse_form(session, id)?;
            let kept = link::apply_open_keeping(&open.conn, &conn, &choices)?;
            // What still differs isn't counted. A listing stopped after the
            // take is saved leaves what apply held back (041 FR-019).
            let left = compared_rows(&open.conn, &conn)
                .map_or(kept, |rows| rows.into_iter().map(|row| row.key).collect());
            Ok(choices
                .iter()
                .filter(|(key, choice)| **choice == Choice::Theirs && !left.contains(*key))
                .count())
        });
        held.conn = std::rc::Rc::try_unwrap(conn).ok();
        match applied {
            Ok(applied) => {
                // Taken: the scratch copy has nothing more to say.
                drop(held);
                let _ = session.inspect_mut(id, |open| {
                    open.exchange.compare_applying = false;
                    Ok(())
                });
                session.events().emit("collection:changed", json!({}));
                // The apply stands whatever the cycle after it finds.
                let _ = catch_up(session, id);
                Ok(OtherApplied { applied })
            }
            Err(err) => {
                // A lock that came meanwhile found nothing held to drop, so a
                // comparison is not put back after one (042 FR-025).
                if session.lock_generation() == locks {
                    let _ = session.inspect_mut(id, |open| {
                        open.exchange.compare = Some(held);
                        open.exchange.compare_applying = false;
                        Ok(())
                    });
                } else {
                    drop(held);
                    let _ = session.inspect_mut(id, |open| {
                        open.exchange.folder_names = None;
                        open.exchange.compare_applying = false;
                        Ok(())
                    });
                    session.events().emit("compare:ended", json!({ "reason": "locked" }));
                }
                Err(err)
            }
        }
    }

    /// Ends the comparison: the scratch copy is securely deleted, and what
    /// waited on it is applied.
    pub fn discard_other_copy(session: &Session, id: SessionId) -> R<()> {
        let held = session.inspect_mut(id, |open| Ok(open.exchange.compare.take()))?;
        if held.is_some() {
            drop(held);
            let _ = catch_up(session, id);
        }
        Ok(())
    }

    /// The cycle that runs once what held incoming changes back has gone (042
    /// FR-007). None if no apply waited: other writes keep to their times (042
    /// FR-004).
    fn catch_up(session: &Session, id: SessionId) -> R<Option<Outcome>> {
        let waiting = session.inspect(id, |open| Ok(open.exchange.apply_waiting.get()))?;
        waiting.then(|| run(session, id, Why::Now)).transpose()
    }

    /// What `other` holds that differs from `conn`, as rows to choose on.
    fn compared_rows(conn: &Connection, other: &Connection) -> R<Vec<Conflict>> {
        Ok(link::compare_open(conn, other)?
            .changes
            .iter()
            .map(|change| conflict_of(change, &BTreeMap::new(), true))
            .collect())
    }

    /// The refusal of choices made on rows that are out of date, with the rows
    /// as they are now.
    fn rows_changed(rows: &[Conflict]) -> CommandError {
        CommandError {
            details: Some(Box::new(json!({ "rows": rows }))),
            ..CommandError::new(
                "LINK_ROWS_CHANGED",
                "These differences have changed. Choose again. Nothing has been taken.",
            )
        }
    }

    /// `set_exchange_folder` for the folder `choose_exchange_folder` held under
    /// `token`: taken once, checked against what the sandbox lets the app write,
    /// and put back if refused, so the dialog can try again (042 FR-002).
    pub fn set_exchange_folder_chosen(
        session: &Session,
        machine: &MachineSettings,
        reach: &Reach,
        id: SessionId,
        token: &str,
    ) -> R<Outcome> {
        let folder = session.take_pick(id, PickKind::ExchangeFolder, token)?;
        let result = reach
            .check(&folder, Need::WriteFolder)
            .and_then(|_| set_exchange_folder(session, machine, id, &folder));
        if result.is_err() {
            session.put_back_pick(id, PickKind::ExchangeFolder, token.to_owned(), folder);
        }
        result
    }

    /// `make_linked_copy` for the folder `choose_link_destination_folder` held:
    /// the file is `<folder>/<new name>.hoplodex`, and the passphrase of this
    /// collection, which the new copy opens with, is typed in the native
    /// dialog (042 FR-013, 003 FR-007).
    pub fn make_linked_copy_asked(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        reach: &Reach,
        id: SessionId,
        input: MakeLinkedCopyAsked,
    ) -> R<MadeCopy> {
        let folder = session.take_pick(id, PickKind::CopyFolder, &input.destination_token)?;
        let result = copy_into(session, machine, dialog, reach, id, &folder, &input);
        if result.is_err() {
            session.put_back_pick(
                id,
                PickKind::CopyFolder,
                input.destination_token.clone(),
                folder,
            );
        }
        result
    }

    /// A new database's refusals, on the fields *Make a linked copy* has.
    fn on_copy_fields(mut err: CommandError) -> CommandError {
        if let Some(fields) = err.field_errors.as_mut() {
            for (theirs, ours) in [("name", "newName"), ("folder", "destination")] {
                if let Some(problem) = fields.remove(theirs) {
                    fields.insert(ours.to_owned(), problem);
                }
            }
        }
        err
    }

    fn copy_into(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        reach: &Reach,
        id: SessionId,
        folder: &Path,
        input: &MakeLinkedCopyAsked,
    ) -> R<MadeCopy> {
        let destination = validate_create_location(&folder.to_string_lossy(), &input.new_name)
            .and_then(|path| reachable_new_database(&path, reach))
            .map_err(on_copy_fields)?;
        // Names and folders first, so a refusal costs no typing.
        let own = session.inspect(id, |open| Ok(link::own_copy(&open.conn)?.is_some()))?;
        if !own && input.this_name.as_deref().is_none_or(|n| n.trim().is_empty()) {
            return Err(CommandError::validation(
                "Check the names.",
                [("thisName".to_owned(), "Enter a name.".to_owned())].into(),
            ));
        }
        let request = Request {
            shape: Shape::Enter,
            title: "Make a linked copy".to_owned(),
            message: "Enter this collection's passphrase. The new copy opens with the same one."
                .to_owned(),
            primary: "Make copy".to_owned(),
            busy: "Making the copy\u{2026}".to_owned(),
        };
        let mut made = None;
        let mut refused = None;
        let asked = passphrase_dialog::ask(session, dialog, Some(id), &request, |answer| {
            let attempt = make_linked_copy(
                session,
                machine,
                id,
                &answer.passphrase,
                MakeLinkedCopy {
                    this_name: input.this_name.clone(),
                    name: input.new_name.clone(),
                    destination: destination.clone(),
                },
            );
            match attempt {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => {
                    refused = Some(err);
                    DialogStep::Retry(Retry {
                        field: Field::Passphrase,
                        message: "That isn't this collection's passphrase.".to_owned(),
                    })
                }
                result => {
                    made = Some(result);
                    DialogStep::Done
                }
            }
        });
        match (asked, made) {
            (Asked::Done, Some(result)) => result,
            _ => Err(refused.unwrap_or_else(CommandError::passphrase_canceled)),
        }
    }

    /// Opens a linked copy of another computer here (042 FR-014): the file is
    /// one on the recent list or one `choose_database_file` held, and its
    /// passphrase is typed in the native dialog.
    pub fn move_linked_copy_here_asked(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        path: &str,
    ) -> R<()> {
        let chosen = Path::new(path);
        let picked = if machine.listed_entry(chosen).is_some() {
            None
        } else {
            Some(session.take_pick_at(SessionId::NONE, PickKind::DatabaseFile, chosen).map_err(
                |_| CommandError::not_found("That database is not one that was listed or chosen."),
            )?)
        };
        let quoted = quoted_name(chosen);
        let request = Request {
            shape: Shape::Enter,
            title: format!("Move {quoted} here"),
            message: format!(
                "Enter the passphrase for {quoted}. From now on this copy belongs to this \
                 installation."
            ),
            primary: "Move here".to_owned(),
            busy: "Moving\u{2026}".to_owned(),
        };
        let mut moved = None;
        let mut refused = None;
        let asked = passphrase_dialog::ask(session, dialog, None, &request, |answer| {
            match move_linked_copy_here(session, machine, chosen, &answer.passphrase) {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => {
                    refused = Some(err);
                    DialogStep::Retry(Retry {
                        field: Field::Passphrase,
                        message: format!("That passphrase didn't open {quoted}."),
                    })
                }
                result => {
                    moved = Some(result);
                    DialogStep::Done
                }
            }
        });
        let result = match (asked, moved) {
            (Asked::Done, Some(result)) => result,
            _ => Err(refused.unwrap_or_else(CommandError::passphrase_canceled)),
        };
        // Put back after a success too: the open that follows takes it.
        if let Some(token) = picked {
            session.put_back_pick(SessionId::NONE, PickKind::DatabaseFile, token, chosen.into());
        }
        result
    }

    /// `compare_other_copy` for the file `choose_other_copy_file` held, with
    /// the other copy's passphrase typed in the native dialog (042 FR-023).
    pub fn compare_other_copy_asked(
        session: &Session,
        dialog: &dyn PassphraseDialog,
        reach: &Reach,
        id: SessionId,
        token: &str,
    ) -> R<Vec<Conflict>> {
        let file = session.take_pick(id, PickKind::OtherCopy, token)?;
        let result = compare_asked(session, dialog, reach, id, &file);
        if result.is_err() {
            session.put_back_pick(id, PickKind::OtherCopy, token.to_owned(), file);
        }
        result
    }

    fn compare_asked(
        session: &Session,
        dialog: &dyn PassphraseDialog,
        reach: &Reach,
        id: SessionId,
        file: &Path,
    ) -> R<Vec<Conflict>> {
        reach.check(file, Need::ReadFile)?;
        let own = session.inspect(id, |open| Ok(open.path.clone()))?;
        check_other_copy(&own, file)?;
        let quoted = quoted_name(file);
        let request = Request {
            shape: Shape::Enter,
            title: "Compare with another copy".to_owned(),
            message: format!("Enter the passphrase for {quoted}."),
            primary: "Compare".to_owned(),
            busy: "Comparing\u{2026}".to_owned(),
        };
        let mut listed = None;
        let mut refused = None;
        let asked = passphrase_dialog::ask(session, dialog, Some(id), &request, |answer| {
            match compare_other_copy(session, id, file, &answer.passphrase) {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => {
                    refused = Some(err);
                    DialogStep::Retry(Retry {
                        field: Field::Passphrase,
                        message: format!("That passphrase didn't open {quoted}."),
                    })
                }
                result => {
                    listed = Some(result);
                    DialogStep::Done
                }
            }
        });
        match (asked, listed) {
            (Asked::Done, Some(result)) => result,
            _ => Err(refused.unwrap_or_else(CommandError::passphrase_canceled)),
        }
    }

    /// The backend's tick for linked copies (042 research.md §3): the quiet
    /// stretch after a save, and a new file in the exchange folder's listing,
    /// every minute. Returns the cycle it ran, if any.
    pub fn tick(session: &Session) -> Option<Outcome> {
        let id = session.current_id();
        if id == SessionId::NONE {
            return None;
        }
        let now = now_seconds(session);
        let (own, folder, quiet, listing_due, known) = session
            .inspect(id, |open| {
                let state = &open.exchange;
                let own = link::own_copy(&open.conn).ok().flatten();
                Ok((
                    own,
                    state.folder.clone(),
                    state.quiet_due(now),
                    state.listing_due(now),
                    // Only a due listing compares it, so only that copies it.
                    state.listing_due(now).then(|| state.folder_names.clone()).flatten(),
                ))
            })
            .ok()?;
        let (own, folder) = (own?, folder?);
        if quiet {
            return run(session, id, Why::Quiet).ok().or_else(|| {
                let _ = session.inspect_mut(id, |open| {
                    open.exchange.last_saved_at = Some(now);
                    Ok(())
                });
                None
            });
        }
        if !listing_due {
            return None;
        }
        let _ = session.inspect_mut(id, |open| {
            open.exchange.last_listed_at = Some(now);
            Ok(())
        });
        // An unreadable folder is the next cycle's to report.
        let seen = listing(&folder, &own)?;
        // With no listing recorded, no cycle has read the folder (the read at
        // the open was lost), so one runs.
        if known.as_ref() == Some(&seen) {
            return None;
        }
        run(session, id, Why::NewFile).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A stop after the compare ends the reading with an error, so nothing it found
    // (which is nothing) replaces what the last cycle listed (042 research.md §2).
    #[test]
    fn a_reading_stopped_after_the_compare_is_an_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let passphrase = Passphrase::from_input("a long enough test passphrase".to_owned());
        let machine = crate::services::machine_settings::MachineIdentity {
            id: "11111111111111111111111111111111".into(),
            display_name: "Desk A".into(),
        };
        let path = dir.path().join("Mine.hoplodex");
        let conn = db::create_database(&path, &passphrase, &machine).unwrap();
        let folder = dir.path().join("exchange");
        std::fs::create_dir(&folder).unwrap();
        let other = dir.path().join("Theirs.hoplodex");
        link::make_copy(&conn, &machine, &passphrase, &other, &folder, "A", "B").unwrap();

        assert!(read_step(&conn, &folder, &|| true).is_err());
    }
}

#[cfg(test)]
mod summary_budget_test;
