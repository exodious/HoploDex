//! Linked copies of a collection (041): two or more databases kept in step
//! through encrypted changes files in a folder they share.
//!
//! Turning the link on is the consent to record: from then on every save is
//! noted in `link_change` (`record.rs`), written to a changes file when asked
//! (`write.rs`), read and compared on another copy (`read.rs`, `compare.rs`)
//! and taken through the app's own save rules (`apply.rs`).

mod apply;
mod compare;
mod display;
pub(crate) use display::{group_label, label};
mod folder;
pub use folder::{Seen, Watch, watching};
mod format;
mod read;
pub use read::upgrade_copy;
mod record;
mod state;
mod values;
pub use values::{Unhashed, save_hash, unhashed};
mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::commands::CommandError;
use crate::db::{self, OpenError};
use crate::models::database::OperationKind;
use crate::services::machine_settings::MachineIdentity;
use crate::services::passphrase::Passphrase;
pub use testing::Step;

use self::compare::{Act, Item};
use self::folder::Scratch;
use self::state::{CopyRow, Me, NoticeRow, sql};

type Result<T> = std::result::Result<T, CommandError>;

/// How a listed item stands against this copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Change,
    Conflict,
}

/// What the user chose for a listed item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    Theirs,
    Mine,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// What [`apply`]'s choices name.
    pub key: String,
    pub kind: String,
    pub uid: String,
    pub field_group: String,
    /// The copy that says so.
    pub from: String,
    pub status: Status,
    /// The record's name, read here for what is here and from the file for what
    /// is added (042 Clarification 1).
    pub label: Option<String>,
    /// The identifier of that record: a photo's or document's is its owner's.
    #[serde(skip)]
    pub record: String,
    /// What each copy holds in the field group, or did about a delete, as text,
    /// for a conflict (and for every difference of a whole-copy comparison).
    pub mine: Option<String>,
    pub theirs: Option<String>,
    /// The value an exchange would take, to tell a newer one from the one
    /// that was shown (042 FR-005). Never sent to the page.
    #[serde(skip)]
    pub incoming: Option<String>,
}

/// Why a file waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitReason {
    Predecessor,
    Key,
}

/// Why a file is not read at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RefusalReason {
    Damaged,
    Signature,
    OtherLink,
    Newer,
}

/// Something wrong between the copies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// Everything is exchanged and the two don't hold the same.
    Mismatch { copy: String },
    /// A file number went backwards or repeated.
    Numbering { copy: String },
    /// A copy's keys were replaced twice.
    Tampering { copy: String },
    /// Another copy is using this one's name or keys.
    LeftOut,
    /// The folder holds more files than one read looks at (042 FR-027).
    TooMany,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub changes: Vec<Change>,
    pub held: Vec<(String, WaitReason)>,
    pub refused: Vec<(String, RefusalReason)>,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeKind {
    Made,
    Opened,
    Moved,
    Removed,
    Left,
    Tampering,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: String,
    pub kind: NoticeKind,
    pub about: String,
    pub by: String,
    pub name: Option<String>,
    pub at: String,
    pub received_at: String,
    pub needs_answer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Accept,
    /// Removes the copy; for a removal, the sender.
    Remove,
    RemoveWithMaker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CopyState {
    Linked,
    Left,
    Removed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedCopy {
    pub id: String,
    pub name: String,
    pub made_by: Option<String>,
    pub made_at: String,
    pub first_opened_at: Option<String>,
    pub moved_at: Option<String>,
    pub heard_at: Option<String>,
    pub state: CopyState,
}

/// Places for tests to stop a write or an apply.
#[doc(hidden)]
pub mod testing {
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::sync::{Condvar, Mutex, PoisonError};

    use super::Result;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Step {
        NumberTaken,
        TempWritten,
        Renamed,
        BeforeApplyCommit,
        FirstOpening,
        /// A block of the file to compare was copied.
        ComparisonBlockCopied,
        ComparisonCopied,
        ComparisonChecked,
        ComparisonUpgraded,
        /// A record of another copy is about to be compared for a listing.
        ListingRecord,
        /// A record an incoming file names is about to be compared.
        IncomingRecord,
    }

    type Hook = (Step, Box<dyn Fn()>);

    thread_local! {
        static FAIL: Cell<Option<Step>> = const { Cell::new(None) };
        static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    pub struct Stop(());

    impl Drop for Stop {
        fn drop(&mut self) {
            FAIL.set(None);
            HOOK.take();
        }
    }

    pub fn fail_at(step: Step) -> Stop {
        FAIL.set(Some(step));
        Stop(())
    }

    /// Until the guard is dropped, `hook` runs each time this thread gets to
    /// `step`.
    pub fn run_at(step: Step, hook: impl Fn() + 'static) -> Stop {
        HOOK.set(Some((step, Box::new(hook))));
        Stop(())
    }

    static THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// How many times folder I/O has been handed to a thread of its own.
    pub fn folder_threads() -> usize {
        THREADS.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(super) fn counted() {
        THREADS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    static HUNG: (Mutex<Vec<PathBuf>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

    /// The folder answers again once this is dropped.
    pub struct Hung(PathBuf);

    impl Drop for Hung {
        fn drop(&mut self) {
            HUNG.0.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| *p != self.0);
            HUNG.1.notify_all();
        }
    }

    /// Until the guard is dropped, nothing done in `folder` comes back, as with
    /// a share that hangs.
    pub fn never_answers(folder: &Path) -> Hung {
        HUNG.0.lock().unwrap_or_else(PoisonError::into_inner).push(folder.to_owned());
        Hung(folder.to_owned())
    }

    pub(super) fn hold(path: &Path) {
        let hung = HUNG.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _hung = HUNG.1.wait_while(hung, |all| all.iter().any(|p| path.starts_with(p)));
    }

    pub(crate) fn check(step: Step) -> Result<()> {
        HOOK.with_borrow(|hook| {
            if let Some((at, hook)) = hook
                && *at == step
            {
                hook();
            }
        });
        if FAIL.get() == Some(step) {
            return Err(super::internal());
        }
        Ok(())
    }
}

fn internal() -> CommandError {
    CommandError::new("INTERNAL_ERROR", "The linked copies couldn't be worked on.")
}

fn damaged() -> CommandError {
    CommandError::new("LINK_DAMAGED", "Something a linked copy holds couldn't be read.")
}

fn too_many_key_changes() -> CommandError {
    CommandError::new(
        "LINK_TOO_MANY_KEY_CHANGES",
        "Other copies need to apply this copy's waiting files before it can write more.",
    )
}

fn not_linked() -> CommandError {
    CommandError::new("LINK_NOT_LINKED", "This collection has no linked copies.")
}

fn unanswered() -> CommandError {
    CommandError::new(
        "LINK_NOTICE_UNANSWERED",
        "Answer what the linked copies report before anything else.",
    )
}

fn linked(conn: &Connection) -> Result<Me> {
    state::me(conn)?.ok_or_else(not_linked)
}

fn require_answered(conn: &Connection, me: &Me) -> Result<()> {
    if state::unanswered(conn, &me.copy)? {
        return Err(unanswered());
    }
    Ok(())
}

/// A new copy starts from what is here, so no other copy's changes may wait to
/// be applied (041 FR-003). A file the reader refuses doesn't wait, since anyone
/// can put one in the folder, except one whose signature verified and whose
/// database is laid out by a newer HoploDex: it waits until this app is updated.
fn require_applied(conn: &Connection, me: &Me, folder: &Path) -> Result<()> {
    let (waits, too_new) = within(conn, false, || {
        let reading = read::read(conn, me, folder)?;
        let applied = state::applied(conn)?;
        let past = |f: &folder::Found| {
            f.position() > applied.get(&f.writer).map_or(0, |(number, _)| *number)
        };
        let held: BTreeSet<&str> = reading.held.iter().map(|(name, _)| name.as_str()).collect();
        let waits = reading.ready.iter().any(|&i| !reading.files[i].payload.changes.is_empty())
            || write::headers(conn, folder, me)?
                .iter()
                .any(|f| !f.is_supplement() && held.contains(f.name.as_str()) && past(f));
        Ok((waits, reading.too_new.iter().any(past)))
    })?;
    if too_new {
        return Err(CommandError::new(
            "LINK_CHANGES_WAITING",
            "A waiting changes file is from a newer HoploDex. Update HoploDex, apply it, then make the copy.",
        ));
    }
    if waits {
        return Err(CommandError::new(
            "LINK_CHANGES_WAITING",
            "Apply the waiting changes first, then make the copy.",
        ));
    }
    Ok(())
}

/// Runs `body` in a savepoint, keeping what it did only when `keep` and it
/// succeeded.
fn within<T>(conn: &Connection, keep: bool, body: impl FnOnce() -> Result<T>) -> Result<T> {
    sql(conn.execute_batch("SAVEPOINT hd_link"))?;
    let result = body();
    let end = if keep && result.is_ok() {
        "RELEASE hd_link"
    } else {
        "ROLLBACK TO hd_link; RELEASE hd_link"
    };
    let ended = sql(conn.execute_batch(end));
    result.and_then(|value| ended.map(|()| value))
}

// -- Opening ------------------------------------------------------------------

fn has_link_tables(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'link_self')",
        [],
        |r| r.get(0),
    )
}

fn is_backup(conn: &Connection) -> rusqlite::Result<bool> {
    let stamp: Option<Option<String>> =
        conn.query_row("SELECT backup_made_at FROM app_state", [], |r| r.get(0)).optional()?;
    Ok(stamp.flatten().is_some())
}

/// Whether the collection has linked copies, a backup of one included (041
/// FR-041).
pub(crate) fn is_linked(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(has_link_tables(conn)?
        && conn.query_row("SELECT EXISTS (SELECT 1 FROM link_self)", [], |r| r.get(0))?)
}

/// Whether this is a linked copy that belongs to another installation (041
/// FR-006). Reads only, before anything is written.
pub(crate) fn is_elsewhere(conn: &Connection, machine: &MachineIdentity) -> rusqlite::Result<bool> {
    if !has_link_tables(conn)? || is_backup(conn)? {
        return Ok(false);
    }
    let own: Option<Option<String>> = conn
        .query_row(
            "SELECT c.installation_id FROM link_self s JOIN link_copy c ON c.copy_id = s.copy_id",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match own {
        None => false,
        Some(Some(installation)) => installation != machine.id,
        // A new copy goes to the first installation that has none of the link.
        Some(None) => conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM link_copy
                            WHERE installation_id = ?1 AND state = 'linked')",
            [&machine.id],
            |r| r.get(0),
        )?,
    })
}

pub(crate) const CLEAR: &str =
    "DELETE FROM link_change; DELETE FROM link_applied; DELETE FROM link_copy;
     DELETE FROM link_notice; DELETE FROM link_fingerprint; DELETE FROM link_self;
     DELETE FROM link_file;";

/// Replaces this copy's keys and says so, signed by the old and the new ones
/// (041 FR-038). The receiving key replaced is kept until every copy has applied a
/// file that carried the new one.
fn replace_keys(conn: &Connection, me: &Me, reason: u8) -> Result<()> {
    let (sign, sign_public) = format::new_sign_keys().map_err(|_| internal())?;
    let (receive, receive_public) = format::new_receive_keys().map_err(|_| internal())?;
    let mut replacement = format::Replacement {
        reason,
        time: state::seconds(&state::now()),
        old_sign: me.sign_public(),
        old_receive: format::receive_public(&me.receive).ok_or_else(damaged)?,
        new_sign: sign_public,
        new_receive: receive_public,
        old_signature: [0; 64],
        new_signature: [0; 64],
    };
    let message = replacement.message(&me.link, &me.id);
    replacement.old_signature = format::sign(&me.sign, &message);
    replacement.new_signature = format::sign(&sign, &message);
    let mut notice = NoticeRow::of_replacement(&me.copy, &replacement);
    notice.answer = Some("own".into());
    state::add_notice(conn, &notice)?;
    sql(
        conn.execute("UPDATE link_self SET sign_secret = ?1, receive_secret = ?2", [sign, receive])
    )?;
    sql(conn.execute(
        "UPDATE link_copy SET sign_public = ?1, receive_public = ?2 WHERE copy_id = ?3",
        params![sign_public, receive_public, me.copy],
    ))?;
    state::keep_file(
        conn,
        &me.copy,
        &state::OwnFile {
            number: 0,
            file_id: state::NO_FILE_ID.into(),
            key: me.receive,
            reissues: 0,
        },
    )
}

/// What opening a database does for linked copies: a backup opened as a
/// collection of its own is unlinked (041 FR-008), a new copy replaces its keys at
/// its first opening (041 FR-027), and a linked copy starts recording (041 FR-009).
pub(crate) fn opened(conn: &Connection, machine: &MachineIdentity) -> Result<()> {
    if !sql(has_link_tables(conn))? {
        return Ok(());
    }
    if sql(is_backup(conn))? {
        return within(conn, true, || sql(conn.execute_batch(CLEAR)));
    }
    let Some(me) = state::me(conn)? else { return Ok(()) };
    let first = state::copies(conn)?.get(&me.copy).is_some_and(|c| c.installation_id.is_none());
    if first {
        within(conn, true, || {
            replace_keys(conn, &me, format::FIRST_OPENING)?;
            testing::check(Step::FirstOpening)?;
            sql(conn.execute(
                "UPDATE link_copy SET installation_id = ?1, first_opened_at = ?2
                 WHERE copy_id = ?3",
                params![machine.id, state::now(), me.copy],
            ))?;
            Ok(())
        })?;
    }
    sql(record::install(conn))
}

/// Takes a linked copy to this installation, with its unsent changes (041 FR-007).
pub fn move_here(path: &Path, passphrase: &Passphrase, machine: &MachineIdentity) -> Result<()> {
    move_here_unless(path, passphrase, machine, &|| false)
}

/// [`move_here`], which `stop` ends before the copy's keys change.
pub(crate) fn move_here_unless(
    path: &Path,
    passphrase: &Passphrase,
    machine: &MachineIdentity,
    stop: &dyn Fn() -> bool,
) -> Result<()> {
    let opened = open_to_move(path, passphrase, stop);
    // The last point a stop is heeded: from here the move finishes.
    if stop() {
        return Err(CommandError {
            message: "The move was stopped. Nothing was changed.".to_owned(),
            ..CommandError::operation_stopped(OperationKind::MoveLinkedCopy, None, None)
        });
    }
    let conn = opened.map_err(CommandError::from)?;
    let me = linked(&conn)?;
    within(&conn, true, || {
        replace_keys(&conn, &me, format::MOVE)?;
        sql(conn.execute(
            "UPDATE link_copy SET installation_id = ?1, moved_at = ?2 WHERE copy_id = ?3",
            params![machine.id, state::now(), me.copy],
        ))?;
        Ok(())
    })?;
    sql(db::clear_open_marker(&conn))
}

fn open_to_move(
    path: &Path,
    passphrase: &Passphrase,
    stop: &dyn Fn() -> bool,
) -> std::result::Result<Connection, OpenError> {
    if !path.is_file() {
        return Err(OpenError::NotFound { path: path.to_owned() });
    }
    db::check_copy_unless(path, passphrase, stop)
}

// -- Linking ------------------------------------------------------------------

/// A new identity and its keys, as a row of the list of copies.
fn new_copy(name: &str, made_by: Option<&str>) -> Result<(CopyRow, format::Key, format::Key)> {
    let id = format::random::<16>().map_err(|_| internal())?;
    let (sign, sign_public) = format::new_sign_keys().map_err(|_| internal())?;
    let (receive, receive_public) = format::new_receive_keys().map_err(|_| internal())?;
    let row = CopyRow {
        id: format::id_text(&id),
        name: name.to_owned(),
        made_by: made_by.map(str::to_owned),
        made_at: state::now(),
        first_opened_at: None,
        moved_at: None,
        sign_public: sign_public.to_vec(),
        receive_public: receive_public.to_vec(),
        installation_id: None,
        state: CopyState::Linked,
        confirmed: 0,
        heard_at: None,
    };
    Ok((row, sign, receive))
}

/// Turns the link on for an unlinked collection, this copy being its first.
fn link_up(conn: &Connection, machine: &MachineIdentity, name: &str) -> Result<Me> {
    let (mut row, sign, receive) = new_copy(name, None)?;
    row.installation_id = Some(machine.id.clone());
    row.first_opened_at = Some(row.made_at.clone());
    let link = format::random::<16>().map_err(|_| internal())?;
    within(conn, true, || {
        state::add_copy(conn, &row)?;
        sql(conn.execute(
            "INSERT INTO link_self (link_id, copy_id, sign_secret, receive_secret, next_number,
                 last_number)
             VALUES (?1, ?2, ?3, ?4, 1, 0)",
            params![format::id_text(&link), row.id, sign, receive],
        ))?;
        Ok(())
    })?;
    linked(conn)
}

/// Reads the folder and writes what there is to say.
/// Whether `err` is a scan that stopped short of the whole folder.
fn over(err: &CommandError) -> bool {
    err.code == "LINK_TOO_MANY_FILES"
}

/// With `anyway`, a folder that holds more than a scan reads gets the changes
/// file alone: nothing is tidied, re-keyed or pruned from part of it (042
/// FR-027).
fn write_changes(conn: &Connection, me: &Me, folder: &Path, anyway: bool) -> Result<Vec<PathBuf>> {
    let reading = within(conn, true, || read::read(conn, me, folder))?;
    require_answered(conn, me)?;
    pass_applied_numbers(conn, me, &reading)?;
    write::sweep(folder, me)?;
    let found = match write::headers(conn, folder, me) {
        Err(err) if anyway && over(&err) => {
            let written = write::changes(conn, me, folder, &reading, true)?;
            return Ok(written.into_iter().collect());
        }
        found => found?,
    };
    write::adopt(conn, me, &found)?;
    write::tidy(conn, me, &reading, &found)?;
    write::reissue(conn, me, folder)?;
    let found = write::headers(conn, folder, me)?;
    let mut written = write::supplements(conn, me, folder, &reading, &found)?;
    written.extend(write::changes(conn, me, folder, &reading, true)?);
    Ok(written)
}

/// A copy put back from an old backup moves past the numbers the others have
/// already had from it, or they would take its next file for one applied
/// before (041 FR-023). Their confirmations say how far they got.
fn pass_applied_numbers(conn: &Connection, me: &Me, reading: &read::Reading) -> Result<()> {
    let had = reading.files.iter().filter_map(|f| f.payload.applied.get(&me.copy).copied()).max();
    let had = had.unwrap_or(0) as i64;
    sql(conn.execute("UPDATE link_self SET next_number = max(next_number, ?1 + 1)", [had]))?;
    Ok(())
}

/// Writes a changes file when there is something to say: changes, notices, new
/// keys or applied changes not yet confirmed (041 FR-014), and the key supplements
/// due (041 FR-040). Also deletes what every copy has had. Returns the new files.
pub fn write(conn: &Connection, folder: &Path) -> Result<Vec<PathBuf>> {
    write_with(conn, folder, false)
}

/// The send before an unlink, which goes ahead however many files the folder
/// holds (042 FR-015, FR-027).
pub fn write_before_unlink(conn: &Connection, folder: &Path) -> Result<Vec<PathBuf>> {
    write_with(conn, folder, true)
}

fn write_with(conn: &Connection, folder: &Path, anyway: bool) -> Result<Vec<PathBuf>> {
    folder::sweep_scratch(conn);
    let Some(me) = state::me(conn)? else { return Ok(Vec::new()) };
    require_answered(conn, &me)?;
    write_changes(conn, &me, folder, anyway)
}

/// Makes a linked copy of the collection at `destination`, turning the link on
/// if it is off (041 FR-002, FR-003). Returns the new copy's id.
pub fn make_copy(
    conn: &Connection,
    machine: &MachineIdentity,
    passphrase: &Passphrase,
    destination: &Path,
    folder: &Path,
    this_name: &str,
    new_name: &str,
) -> Result<String> {
    make_copy_discarding(
        conn,
        machine,
        passphrase,
        destination,
        folder,
        this_name,
        new_name,
        &folder::delete,
    )
}

/// [`make_copy`], with `discard` deleting a destination that didn't become a
/// copy.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_copy_discarding(
    conn: &Connection,
    machine: &MachineIdentity,
    passphrase: &Passphrase,
    destination: &Path,
    folder: &Path,
    this_name: &str,
    new_name: &str,
    discard: &dyn Fn(&Path),
) -> Result<String> {
    let exists = || CommandError::new("LINK_COPY_EXISTS", "A file is already there.");
    if destination.exists() {
        return Err(exists());
    }
    if let Some(me) = state::me(conn)? {
        require_answered(conn, &me)?;
        require_applied(conn, &me, folder)?;
    }
    let size = conn.path().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
    let parent = destination.parent().unwrap_or(Path::new("."));
    folder::check_room(size, parent)?;
    // Claimed first: this connection doesn't create files, an existing one is
    // never written, and a place that can't be written leaves nothing behind.
    crate::services::scratch::create(destination).map_err(|e| folder::io_error(&e))?;
    let made = (|| {
        let linking = state::me(conn)?.is_none();
        let me = match state::me(conn)? {
            Some(me) => me,
            None => link_up(conn, machine, this_name)?,
        };
        let made = add_copy(conn, &me, passphrase, destination, folder, new_name);
        if linking && made.is_err() {
            forget_link(conn).ok();
        }
        made
    })();
    if made.is_err() {
        discard(destination);
    }
    made
}

/// Lists a new copy, tells the others and writes it to the claimed
/// `destination`, taking it back if any of that fails.
fn add_copy(
    conn: &Connection,
    me: &Me,
    passphrase: &Passphrase,
    destination: &Path,
    folder: &Path,
    new_name: &str,
) -> Result<String> {
    sql(record::install(conn))?;

    let (row, sign, receive) = new_copy(new_name, Some(&me.copy))?;
    let mut notice = NoticeRow {
        kind: "made".into(),
        about: row.id.clone(),
        by: me.copy.clone(),
        at: row.made_at.clone(),
        name: Some(row.name.clone()),
        sign_public: Some(row.sign_public.clone()),
        receive_public: Some(row.receive_public.clone()),
        answer: Some("own".into()),
        ..NoticeRow::default()
    };
    notice.signature = format::sign(&me.sign, &notice.message(&me.link)).to_vec();
    notice.set_id();
    let others =
        state::copies(conn)?.into_values().any(|c| c.id != me.copy && c.state == CopyState::Linked);
    within(conn, true, || {
        if !others {
            sql(conn.execute(
                "DELETE FROM link_change WHERE copy_id = ?1 AND number IS NULL",
                [&me.copy],
            ))?;
        }
        state::add_copy(conn, &row)?;
        state::add_notice(conn, &notice)
    })?;
    let written = (|| {
        // The others are told first, so the new copy starts with all that was
        // sent.
        if others {
            write_changes(conn, me, folder, false)?;
        }
        sql(conn.execute(
            "UPDATE link_copy SET confirmed_number = (SELECT last_number FROM link_self)
             WHERE copy_id = ?1",
            [&row.id],
        ))?;
        // A stop is heeded from here until the copy has passed its check.
        folder::go_on()?;
        sql(crate::services::rebuild::write_copy(conn, destination))?;
        prepare_copy(destination, passphrase, me, &row.id, &sign, &receive)
    })();
    if written.is_err() {
        take_back(conn, me, folder, &row.id, &notice.id).ok();
    }
    written.map(|()| row.id)
}

/// Undoes listing a new copy that couldn't be made: forgotten when the others
/// haven't been told of it, removed when they have.
fn take_back(conn: &Connection, me: &Me, folder: &Path, copy: &str, notice: &str) -> Result<()> {
    if state::notices(conn)?.iter().any(|n| n.id == notice && n.sent_in().is_some()) {
        return remove(conn, me, folder, copy);
    }
    within(conn, true, || {
        sql(conn.execute("DELETE FROM link_notice WHERE id = ?1", [notice]))?;
        sql(conn.execute("DELETE FROM link_copy WHERE copy_id = ?1", [copy]))?;
        Ok(())
    })
}

/// Forgets the link: its tables, and the recording.
fn forget_link(conn: &Connection) -> Result<()> {
    within(conn, true, || sql(conn.execute_batch(CLEAR)))?;
    sql(record::remove(conn))
}

/// Makes the collection just copied to `path` the new copy.
fn prepare_copy(
    path: &Path,
    passphrase: &Passphrase,
    maker: &Me,
    copy: &str,
    sign: &format::Key,
    receive: &format::Key,
) -> Result<()> {
    let checked = db::check_new_copy(path, passphrase, &folder::stop_asked);
    // The last point a stop is heeded: from here the copy is made.
    folder::go_on()?;
    let conn = checked.map_err(CommandError::from)?;
    let (last, last_id): (i64, Option<String>) =
        sql(conn.query_row("SELECT last_number, last_file_id FROM link_self", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        }))?;
    within(&conn, true, || {
        // content_digest: the new copy hashes its own bytes (042 SC-007).
        sql(conn.execute_batch(
            "DELETE FROM content_digest;
             DELETE FROM link_change; DELETE FROM link_file; DELETE FROM link_fingerprint;
             DELETE FROM link_notice WHERE kind <> 'moved'
                 OR coalesce(answer, '') NOT LIKE 'accept%' AND coalesce(answer, '') NOT LIKE 'own%';
             UPDATE link_notice SET answer = 'accept sent:0', received_at = NULL;
             UPDATE link_copy SET confirmed_number = NULL, heard_at = NULL;
             DELETE FROM pending_changes;",
        ))?;
        sql(conn.execute(
            "UPDATE link_self SET copy_id = ?1, sign_secret = ?2, receive_secret = ?3,
                 next_number = 1, last_number = 0, last_file_id = NULL",
            params![copy, sign, receive],
        ))?;
        if last > 0 {
            let id = last_id.as_deref().unwrap_or(state::NO_FILE_ID);
            state::set_applied(&conn, &maker.copy, last as u64, id)?;
        }
        let database_id = db::random_hex(16).map_err(|_| internal())?;
        sql(conn.execute(
            "UPDATE app_state SET database_id = ?1, open_machine_id = NULL,
                 open_machine_name = NULL, open_since = NULL, backup_made_at = NULL,
                 changes_waiting = 0",
            [database_id],
        ))?;
        Ok(())
    })
}

// -- Reading ------------------------------------------------------------------

/// `item` as a change, with the record's name and, for a conflict (or, with
/// `every`, any difference), what each of the two collections holds. The other
/// collection is opened only when the name isn't here or a choice is shown.
fn change_with_words(
    conn: &Connection,
    other: &dyn Fn() -> Option<Rc<Connection>>,
    item: &Item,
    from: &str,
    every: bool,
) -> Option<Change> {
    let mut change = item.change(from)?;
    change.label = display::label(conn, &item.kind, &item.uid);
    if let Some(record) = display::owner(conn, &item.kind, &item.uid) {
        change.record = record;
    }
    if change.label.is_none() || every || change.status == Status::Conflict {
        let other = other();
        fill_words(&mut change, conn, other.as_deref(), item, every);
    }
    Some(change)
}

fn fill_words(
    change: &mut Change,
    conn: &Connection,
    other: Option<&Connection>,
    item: &Item,
    every: bool,
) {
    if change.label.is_none() {
        change.label = other.and_then(|o| display::label(o, &item.kind, &item.uid));
        if let Some(record) = other.and_then(|o| display::owner(o, &item.kind, &item.uid)) {
            change.record = record;
        }
    }
    if every || change.status == Status::Conflict {
        (change.mine, change.theirs) = display::values(conn, other, item);
    }
}

/// Lists what the waiting files say against what is here, and keeps what they
/// tell of the copies.
pub fn compare(conn: &Connection, folder: &Path) -> Result<Comparison> {
    let Some(me) = state::me(conn)? else { return Ok(Comparison::default()) };
    within(conn, true, || {
        let reading = read::read(conn, &me, folder)?;
        let items = compare::items(conn, &me, &reading.files, &reading.ready)?;
        let sources = read::sources(&reading.files);
        // What an added record brings with it, unlisted: part of its value, so
        // that a later edit, photo or document of it counts as newer.
        let mut along: BTreeMap<(String, String), String> = BTreeMap::new();
        for item in items.iter().filter(|i| i.status.is_none()) {
            folder::go_on()?;
            let Ok(source) = sources(item.source) else { continue };
            let owner = if compare::is_attachment(&item.kind) {
                compare::owner_of(&source, &item.kind, &item.uid)?
            } else {
                Some((item.kind.clone(), item.uid.clone()))
            };
            let Some(owner) = owner else { continue };
            let value = compare::incoming(&source, item)?.unwrap_or_default();
            *along.entry(owner).or_default() += &format!("{}={value};", item.key());
        }
        let changes = items
            .iter()
            .filter_map(|item| {
                let other = || sources(item.newest).ok();
                let mut change = change_with_words(
                    conn,
                    &other,
                    item,
                    &reading.files[item.source].found.writer,
                    false,
                )?;
                Some(folder::go_on().map(|()| {
                    change.incoming =
                        other().and_then(|o| compare::incoming(&o, item).ok().flatten());
                    if item.act == compare::Act::Add
                        && let Some(more) = along.get(&(item.kind.clone(), item.uid.clone()))
                    {
                        change.incoming.get_or_insert_default().push_str(more);
                    }
                    change
                }))
            })
            .collect::<Result<_>>()?;
        let mut problems = compare::mismatches(conn, &me, &reading)?;
        problems.extend(reading.problems);
        let notices = state::notices(conn)?;
        let tampered: BTreeSet<&str> = notices
            .iter()
            .filter(|n| state::needs_answer(n, &notices, &me.copy))
            .filter(|n| state::is_tampering(n, &notices))
            .map(|n| n.about.as_str())
            .collect();
        problems
            .extend(tampered.into_iter().map(|copy| Problem::Tampering { copy: copy.to_owned() }));
        Ok(Comparison { changes, held: reading.held, refused: reading.refused, problems })
    })
}

/// Whether an item is taken, given the choices: every conflict needs one.
fn taken(item: &Item, choices: &BTreeMap<String, Choice>) -> bool {
    match item.status {
        None => true,
        Some(Status::Change) => choices.get(&item.key()) != Some(&Choice::Mine),
        Some(Status::Conflict) => choices.get(&item.key()) == Some(&Choice::Theirs),
    }
}

fn require_choices(items: &[Item], choices: &BTreeMap<String, Choice>) -> Result<()> {
    let open =
        items.iter().any(|i| i.status == Some(Status::Conflict) && !choices.contains_key(&i.key()));
    if open {
        return Err(CommandError::new("LINK_CHOICE_NEEDED", "Choose for every conflict."));
    }
    Ok(())
}

/// Notes that every ready file is applied, and what its writer has applied of
/// this copy's.
fn note_applied(conn: &Connection, me: &Me, reading: &read::Reading) -> Result<()> {
    for &i in &reading.ready {
        let file = &reading.files[i];
        let found = &file.found;
        let id =
            if found.header.reissues == 0 { found.file_id() } else { state::NO_FILE_ID.into() };
        state::set_applied(conn, &found.writer, found.position(), &id)?;
        if file.payload.carries_something(found) {
            state::keep_file(
                conn,
                &found.writer,
                &state::OwnFile {
                    number: found.number(),
                    file_id: String::new(),
                    key: [0; 32],
                    reissues: 0,
                },
            )?;
        }
    }
    for file in &reading.files {
        let seen = file.payload.applied.get(&me.copy).copied().unwrap_or(0);
        sql(conn.execute(
            "UPDATE link_copy SET confirmed_number = max(coalesce(confirmed_number, 0), ?2)
             WHERE copy_id = ?1",
            params![file.found.writer, seen as i64],
        ))?;
    }
    // The key replaced is needed until every copy has had the new one.
    let carried = state::notices(conn)?
        .iter()
        .filter(|n| n.about == me.copy && n.by == me.copy)
        .filter_map(NoticeRow::sent_in)
        .max();
    if let Some(number) = carried {
        let confirmed = state::copies(conn)?
            .values()
            .filter(|c| c.id != me.copy && c.state == CopyState::Linked)
            .all(|c| c.confirmed >= number);
        if confirmed {
            sql(conn.execute("DELETE FROM link_file WHERE writer = ?1 AND number = 0", [&me.copy]))?;
        }
    }
    Ok(())
}

/// Drops the statements an apply kept prepared, however it ends.
struct Kept<'a>(&'a Connection);

impl Drop for Kept<'_> {
    fn drop(&mut self) {
        self.0.flush_prepared_statement_cache();
    }
}

fn apply_waiting(
    conn: &Connection,
    folder: &Path,
    choices: &BTreeMap<String, Choice>,
    keep: bool,
    veto: &dyn Fn() -> bool,
) -> Result<BTreeSet<String>> {
    let _kept = Kept(conn);
    let me = linked(conn)?;
    require_answered(conn, &me)?;
    let (deleted, held) = within(conn, keep, || {
        let reading = read::read(conn, &me, folder)?;
        require_answered(conn, &me)?;
        let items = compare::items(conn, &me, &reading.files, &reading.ready)?;
        require_choices(&items, choices)?;
        let sources = read::sources(&reading.files);
        let kept = apply::pointing_at_declined(conn, &sources, &items, &|i| taken(i, choices))?;
        let take = |i: &Item| taken(i, choices) && !kept.contains(&i.key());
        let chosen: Vec<&Item> = items.iter().filter(|i| take(i)).collect();
        let deleted = apply::perform(conn, &sources, &chosen)?;
        apply::mark(conn, &me, &reading.files, &sources, &items, &take)?;
        note_applied(conn, &me, &reading)?;
        if keep {
            testing::check(Step::BeforeApplyCommit)?;
            if veto() {
                return Err(CommandError::new(VETOED, "The changes were left waiting."));
            }
        }
        Ok((deleted, kept))
    })?;
    if keep && deleted {
        db::reclaim_deleted_record(conn);
    }
    Ok(held)
}

/// Applies every ready file in one transaction, through the app's save rules
/// (041 FR-021). A refusal saves nothing and leaves the files. Returns the keys
/// of the changes held back because they point at one that was declined.
pub fn apply(
    conn: &Connection,
    folder: &Path,
    choices: &BTreeMap<String, Choice>,
) -> Result<BTreeSet<String>> {
    apply_unless(conn, folder, choices, &|| false).map(Option::unwrap_or_default)
}

const VETOED: &str = "LINK_APPLY_VETOED";

/// [`apply`], asking `veto` just before the commit. None when it said no:
/// nothing is applied and the files wait (042 FR-007).
pub fn apply_unless(
    conn: &Connection,
    folder: &Path,
    choices: &BTreeMap<String, Choice>,
    veto: &dyn Fn() -> bool,
) -> Result<Option<BTreeSet<String>>> {
    match apply_waiting(conn, folder, choices, true, veto) {
        Err(err) if err.code == VETOED => Ok(None),
        held => held.map(Some),
    }
}

/// Applies the choices and rolls everything back, to report what the save rules
/// would refuse (041 FR-020). A conflict with no choice keeps what is here.
pub fn trial(conn: &Connection, folder: &Path, choices: &BTreeMap<String, Choice>) -> Result<()> {
    let _kept = Kept(conn);
    let me = linked(conn)?;
    let mut all = choices.clone();
    within(conn, false, || {
        let reading = read::read(conn, &me, folder)?;
        for item in compare::items(conn, &me, &reading.files, &reading.ready)? {
            if item.status == Some(Status::Conflict) {
                all.entry(item.key()).or_insert(Choice::Mine);
            }
        }
        Ok(())
    })?;
    apply_waiting(conn, folder, &all, false, &|| false).map(drop)
}

/// Gives up on a file that is gone for good, so what follows it can apply
/// (041 FR-023).
pub fn give_up(conn: &Connection, copy_id: &str, number: u64) -> Result<()> {
    linked(conn)?;
    state::set_applied(conn, copy_id, number, state::NO_FILE_ID)
}

// -- Copies and notices ---------------------------------------------------------

/// This copy's identifier, or `None` when the collection isn't linked.
pub fn own_copy(conn: &Connection) -> Result<Option<String>> {
    Ok(state::me(conn)?.map(|me| me.copy))
}

/// Whether some linked copy has yet to confirm a file that carried this copy's
/// move (042 US5-3).
pub fn move_unconfirmed(conn: &Connection) -> Result<bool> {
    let Some(me) = state::me(conn)? else { return Ok(false) };
    Ok(write::replacements(conn, &me)?.iter().any(|r| r.reason == format::MOVE))
}

/// The names in `folder` that are finished changes files, in order. What
/// else is there is not listed (042 research.md §3).
pub fn finished_names(folder: &Path) -> Result<Vec<String>> {
    Ok(folder::names(folder)?.into_iter().filter(|n| folder::parse_name(n).is_some()).collect())
}

/// The copy and number a finished name says.
pub fn parse_file_name(name: &str) -> Option<(String, u64)> {
    folder::parse_name(name).map(|(copy, number)| (copy.to_owned(), number))
}

pub fn copies(conn: &Connection) -> Result<Vec<LinkedCopy>> {
    let mut copies: Vec<LinkedCopy> = state::copies(conn)?
        .into_values()
        .map(|c| LinkedCopy {
            id: c.id,
            name: c.name,
            made_by: c.made_by,
            made_at: c.made_at,
            first_opened_at: c.first_opened_at,
            moved_at: c.moved_at,
            heard_at: c.heard_at,
            state: c.state,
        })
        .collect();
    copies.sort_by(|a, b| (&a.made_at, &a.id).cmp(&(&b.made_at, &b.id)));
    Ok(copies)
}

/// What other copies did, with whether each waits for an answer (041 FR-035,
/// 041 FR-036).
pub fn notices(conn: &Connection) -> Result<Vec<Notice>> {
    let Some(me) = state::me(conn)? else { return Ok(Vec::new()) };
    let all = state::notices(conn)?;
    let copies = state::copies(conn)?;
    Ok(all
        .iter()
        .filter(|n| n.received_at.is_some())
        .map(|n| Notice {
            id: n.id.clone(),
            kind: if state::is_tampering(n, &all) {
                NoticeKind::Tampering
            } else {
                match n.kind.as_str() {
                    "made" => NoticeKind::Made,
                    "opened" => NoticeKind::Opened,
                    "moved" => NoticeKind::Moved,
                    "removed" => NoticeKind::Removed,
                    _ => NoticeKind::Left,
                }
            },
            about: n.about.clone(),
            by: n.by.clone(),
            name: n.name.clone().or_else(|| copies.get(&n.about).map(|c| c.name.clone())),
            at: n.at.clone(),
            received_at: n.received_at.clone().unwrap_or_default(),
            needs_answer: state::needs_answer(n, &all, &me.copy),
        })
        .collect())
}

/// `copy`, and the copies it made that were never opened, which are removed
/// with it (041 FR-030).
fn removed_with(conn: &Connection, me: &Me, copy: &str) -> Result<Vec<String>> {
    let mut gone = vec![copy.to_owned()];
    gone.extend(
        state::copies(conn)?
            .into_values()
            .filter(|c| c.made_by.as_deref() == Some(copy) && c.first_opened_at.is_none())
            .filter(|c| c.id != me.copy)
            .map(|c| c.id),
    );
    Ok(gone)
}

/// Removes `copy` from the link, with the copies it made that were never
/// opened, and writes again what it could read (041 FR-029, FR-031).
fn remove(conn: &Connection, me: &Me, folder: &Path, copy: &str) -> Result<()> {
    if copy == me.copy || !state::copies(conn)?.contains_key(copy) {
        return Err(CommandError::not_found("That copy isn't another linked copy."));
    }
    let gone = removed_with(conn, me, copy)?;
    within(conn, true, || {
        for copy in &gone {
            state::set_state(conn, copy, CopyState::Removed)?;
            let mut notice = NoticeRow {
                kind: "removed".into(),
                about: copy.clone(),
                by: me.copy.clone(),
                at: state::now(),
                answer: Some("own".into()),
                ..NoticeRow::default()
            };
            notice.signature = format::sign(&me.sign, &notice.message(&me.link)).to_vec();
            notice.set_id();
            state::add_notice(conn, &notice)?;
        }
        Ok(())
    })?;
    reissue_after_removal(conn, me, folder, &gone)
}

/// A removal goes ahead in a folder that holds more than a scan reads: the
/// removed copies' files go by name, and the re-keying waits for a write that
/// can read the folder (042 FR-027).
fn reissue_after_removal(conn: &Connection, me: &Me, folder: &Path, gone: &[String]) -> Result<()> {
    match write::reissue(conn, me, folder) {
        Err(err) if over(&err) => write::delete_named(folder, gone),
        done => done,
    }
}

/// Writes now what a removal or an unlinking has to tell, unless a question
/// still waits.
fn tell(conn: &Connection, me: &Me, folder: &Path) -> Result<()> {
    if state::unanswered(conn, &me.copy)? {
        return Ok(());
    }
    write_changes(conn, me, folder, true).map(drop)
}

pub fn remove_copy(conn: &Connection, folder: &Path, copy_id: &str) -> Result<()> {
    let me = linked(conn)?;
    remove(conn, &me, folder, copy_id)?;
    tell(conn, &me, folder)
}

/// Answers a notice (041 FR-030, FR-036, 041 FR-039).
pub fn answer(conn: &Connection, folder: &Path, notice_id: &str, answer: Answer) -> Result<()> {
    let me = linked(conn)?;
    let all = state::notices(conn)?;
    let Some(notice) = all.iter().find(|n| n.id == notice_id) else {
        return Err(CommandError::not_found("That report isn't there."));
    };
    if !state::needs_answer(notice, &all, &me.copy) {
        return Ok(());
    }
    let tampering = state::is_tampering(notice, &all);
    let removal = notice.kind == "removed" && !tampering;
    // A removal not trusted turns against who sent it.
    let target = if removal { &notice.by } else { &notice.about };
    let answered: Vec<&NoticeRow> = if tampering {
        all.iter().filter(|n| n.about == notice.about && state::is_tampering(n, &all)).collect()
    } else {
        vec![notice]
    };
    let mark = if answer == Answer::Accept { "accept" } else { "remove" };
    match answer {
        // Neither set of keys can be kept (041 FR-039).
        Answer::Accept if tampering => {
            return Err(CommandError::new(
                "LINK_TAMPERING",
                "Which keys are real can't be told. Remove the copy.",
            ));
        }
        Answer::Accept => {
            within(conn, true, || {
                match notice.kind.as_str() {
                    "moved" => advance_keys(conn, &all, notice)?,
                    "removed" => {
                        for copy in removed_with(conn, &me, &notice.about)? {
                            state::set_state(conn, &copy, CopyState::Removed)?;
                        }
                    }
                    _ => {}
                }
                state::set_answer(conn, &notice.id, Some(mark))
            })?;
            if removal {
                let gone = removed_with(conn, &me, &notice.about)?;
                reissue_after_removal(conn, &me, folder, &gone)?;
            }
        }
        Answer::Remove | Answer::RemoveWithMaker => {
            let maker = state::copies(conn)?.get(target).and_then(|c| c.made_by.clone());
            within(conn, true, || {
                for notice in &answered {
                    state::set_answer(conn, &notice.id, Some(mark))?;
                }
                Ok(())
            })?;
            remove(conn, &me, folder, target)?;
            if answer == Answer::RemoveWithMaker
                && let Some(maker) = maker.filter(|maker| *maker != me.copy)
            {
                remove(conn, &me, folder, &maker)?;
            }
            tell(conn, &me, folder)?;
        }
    }
    Ok(())
}

/// Takes the keys listed for a copy along the moves accepted of it, `accepted`
/// now among them: never back to older ones, whatever order they are answered in.
fn advance_keys(conn: &Connection, all: &[NoticeRow], accepted: &NoticeRow) -> Result<()> {
    let copy = &accepted.about;
    let Some(mut listed) = state::copies(conn)?.remove(copy).map(|c| c.sign_public) else {
        return Ok(());
    };
    let moves: Vec<&NoticeRow> = all
        .iter()
        .filter(|n| n.about == *copy && n.kind == "moved")
        .filter(|n| n.id == accepted.id || n.answered() == Some("accept"))
        .collect();
    // Each is followed once at most.
    for _ in &moves {
        let Some(next) = moves.iter().find(|n| n.old_sign.as_ref() == Some(&listed)) else { break };
        let Some(sign) = next.sign_public.clone() else { break };
        sql(conn.execute(
            "UPDATE link_copy SET sign_public = ?2, receive_public = ?3, moved_at = ?4
             WHERE copy_id = ?1",
            params![copy, sign, next.receive_public, next.at],
        ))?;
        listed = sign;
    }
    Ok(())
}

/// Stops this copy's linking (041 FR-025): its waiting files stay for the others,
/// with a last one saying it has left; the last linked copy deletes them all.
pub fn unlink(conn: &Connection, folder: &Path) -> Result<()> {
    let Some(me) = state::me(conn)? else { return Ok(()) };
    let others =
        state::copies(conn)?.into_values().any(|c| c.id != me.copy && c.state == CopyState::Linked);
    if others {
        let mut notice = NoticeRow {
            kind: "left".into(),
            about: me.copy.clone(),
            by: me.copy.clone(),
            at: state::now(),
            answer: Some("own".into()),
            ..NoticeRow::default()
        };
        notice.signature = format::sign(&me.sign, &notice.message(&me.link)).to_vec();
        notice.set_id();
        state::add_notice(conn, &notice)?;
        let left = write_changes_leaving(conn, &me, folder);
        if left.is_err() {
            sql(conn.execute("DELETE FROM link_notice WHERE id = ?1", [&notice.id]))?;
        }
        left?;
    } else {
        write::delete_all(conn, &me, folder)?;
    }
    folder::sweep_scratch(conn);
    forget_link(conn)?;
    db::reclaim_deleted_record(conn);
    Ok(())
}

/// The last file of a copy that leaves: written whatever waits for an answer,
/// since nothing here will answer it.
fn write_changes_leaving(conn: &Connection, me: &Me, folder: &Path) -> Result<()> {
    let reading = within(conn, true, || read::read(conn, me, folder))?;
    write::sweep(folder, me)?;
    let found = match write::headers(conn, folder, me) {
        Err(err) if over(&err) => {
            return write::changes(conn, me, folder, &reading, false).map(drop);
        }
        found => found?,
    };
    write::adopt(conn, me, &found)?;
    write::tidy(conn, me, &reading, &found)?;
    write::reissue(conn, me, folder)?;
    let found = write::headers(conn, folder, me)?;
    write::supplements(conn, me, folder, &reading, &found)?;
    write::changes(conn, me, folder, &reading, false)?;
    Ok(())
}

// -- Whole copies -------------------------------------------------------------

fn open_other(
    conn: &Connection,
    path: &Path,
    passphrase: &Passphrase,
) -> Result<(Scratch, Connection)> {
    let copy = Scratch::beside(conn)?;
    std::fs::copy(path, &copy.0).map_err(|e| folder::io_error(&e))?;
    let other = read::open_database(&copy.0, passphrase)?
        .map_err(|_| CommandError::new("LINK_COPY_UNREADABLE", "That copy couldn't be opened."))?;
    Ok((copy, other))
}

fn item(kind: &str, uid: &str, group: &str, act: Act) -> Item {
    Item {
        kind: kind.into(),
        uid: uid.into(),
        group: group.into(),
        source: 0,
        newest: 0,
        act,
        status: Some(Status::Change),
        unseen: Vec::new(),
        photo: None,
    }
}

/// What the other collection holds that differs from, or is missing in, this
/// one. Nothing is listed for what only this one holds (041 FR-024).
fn differences(conn: &Connection, other: &Connection) -> Result<Vec<Item>> {
    let uids = |conn: &Connection, table: &str| -> Result<Vec<String>> {
        sql(conn
            .prepare(&format!("SELECT uid FROM {table} ORDER BY uid"))
            .and_then(|mut stmt| stmt.query_map([], |r| r.get(0))?.collect()))
    };
    let mut items = Vec::new();
    for (table, kind) in record::RECORD_TABLES {
        for uid in uids(other, table)? {
            testing::check(Step::ListingRecord)?;
            folder::go_on()?;
            if !apply::exists(conn, kind, &uid)? {
                items.push(item(kind, &uid, "added", Act::Add));
                continue;
            }
            let mut groups: Vec<&str> =
                record::columns(table).into_iter().map(|(group, _)| group).collect();
            if matches!(kind, "firearm" | "accessory") {
                groups.extend(["mount", "dispositionHistory"]);
            }
            for group in groups {
                if values::group(other, kind, &uid, group)?
                    != values::group(conn, kind, &uid, group)?
                {
                    items.push(item(kind, &uid, group, Act::Group));
                }
            }
        }
    }
    for kind in ["photo", "document"] {
        for uid in uids(other, values::table(kind))? {
            folder::go_on()?;
            if !apply::exists(conn, kind, &uid)? {
                items.push(item(kind, &uid, "added", Act::Add));
            }
        }
    }
    Ok(items)
}

/// Compares another copy's collection file with this one, as restore compares a
/// backup (041 FR-024).
pub fn compare_copy(
    conn: &Connection,
    other_path: &Path,
    passphrase: &Passphrase,
) -> Result<Comparison> {
    let (_file, other) = open_other(conn, other_path, passphrase)?;
    compare_open(conn, &other)
}

/// [`compare_copy`] over a collection already open on `other`, which a caller
/// may keep between listing the differences and applying the choices (042
/// FR-025).
pub fn compare_open(conn: &Connection, other: &Connection) -> Result<Comparison> {
    let changes = differences(conn, other)?
        .iter()
        .filter_map(|item| {
            let mut change = item.change("")?;
            Some(folder::go_on().map(|()| {
                change.label = display::label(conn, &item.kind, &item.uid);
                if let Some(record) = display::owner(conn, &item.kind, &item.uid) {
                    change.record = record;
                }
                fill_words(&mut change, conn, Some(other), item, true);
                change
            }))
        })
        .collect::<Result<_>>()?;
    Ok(Comparison { changes, ..Comparison::default() })
}

/// Takes what was chosen from another copy's collection file, as changes of
/// this copy's own.
pub fn apply_copy(
    conn: &Connection,
    other_path: &Path,
    passphrase: &Passphrase,
    choices: &BTreeMap<String, Choice>,
) -> Result<()> {
    let (_file, other) = open_other(conn, other_path, passphrase)?;
    apply_open(conn, &Rc::new(other), choices)
}

/// [`apply_copy`] over a collection already open on `other`.
pub fn apply_open(
    conn: &Connection,
    other: &Rc<Connection>,
    choices: &BTreeMap<String, Choice>,
) -> Result<()> {
    apply_open_keeping(conn, other, choices).map(drop)
}

/// [`apply_open`], returning the keys of the chosen differences it held back
/// (041 FR-019).
pub(crate) fn apply_open_keeping(
    conn: &Connection,
    other: &Rc<Connection>,
    choices: &BTreeMap<String, Choice>,
) -> Result<BTreeSet<String>> {
    let me = state::me(conn)?;
    if let Some(me) = &me {
        require_answered(conn, me)?;
    }
    let source = |_| Ok(other.clone());
    within(conn, true, || {
        let items = differences(conn, other)?;
        let theirs = |i: &Item| choices.get(&i.key()) == Some(&Choice::Theirs);
        let kept = apply::pointing_at_declined(conn, &source, &items, &theirs)?;
        let chosen: Vec<&Item> =
            items.iter().filter(|i| theirs(i) && !kept.contains(&i.key())).collect();
        apply::perform(conn, &source, &chosen)?;
        if let Some(me) = &me {
            for item in items.iter().filter(|i| theirs(i) && kept.contains(&i.key())) {
                apply::mark_own(conn, me, &item.kind, &item.uid, &item.group)?;
            }
        }
        Ok(kept)
    })
}
