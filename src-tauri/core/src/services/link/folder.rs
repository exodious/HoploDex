//! The folder copies exchange changes files through (041 FR-012): which names
//! are finished files, and reading a file's header and database.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};

use super::format::{self, Body, Header, PREAMBLE, SIGNATURE};
use super::{RefusalReason, Result};
use crate::commands::CommandError;
use crate::services::backups::{CopyError, copy_chunked};
use crate::services::secure_delete;

const EXTENSION: &str = ".hoplodex-changes";
const TEMPORARY: &str = ".tmp";

pub fn name(copy: &str, number: u64) -> String {
    format!("{copy}-{number}{EXTENSION}")
}

/// The writer and number a finished name says; anything else is not a file to
/// read.
pub fn parse_name(name: &str) -> Option<(&str, u64)> {
    let (copy, number) = name.strip_suffix(EXTENSION)?.split_once('-')?;
    let plain = !number.starts_with('0') && number.bytes().all(|b| b.is_ascii_digit());
    format::id_bytes(copy)?;
    Some((copy, number.parse().ok().filter(|_| plain)?))
}

/// The writer of a leftover temporary file.
pub fn temporary_writer(name: &str) -> Option<&str> {
    parse_name(name.strip_suffix(TEMPORARY)?).map(|(copy, _)| copy)
}

/// How long the exchange folder may take to answer at all, and how long a
/// read or write of it may go without progress, before it is given up on (042
/// FR-011).
const PROBE: Duration = Duration::from_secs(3);
const STALL: Duration = Duration::from_secs(20);
/// And how many threads may still be waiting on one folder.
const STUCK_MAX: usize = 32;
/// How many names one thread of the folder's looks at.
const STAT_BATCH: usize = 256;
/// The threads not yet back, by folder, so one that hangs blocks no other.
static RUNNING: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

fn running() -> MutexGuard<'static, BTreeMap<PathBuf, usize>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a thread working in the folder is told, and tells.
#[derive(Default)]
struct Going {
    /// Nobody is waiting for it any more.
    left: AtomicBool,
    done: AtomicU64,
}

impl Going {
    fn left(&self) -> bool {
        self.left.load(Ordering::SeqCst)
    }

    fn progress(&self) {
        self.done.fetch_add(1, Ordering::SeqCst);
    }
}

thread_local! {
    /// The folder stopped answering inside this watch.
    static STALLED: Cell<bool> = const { Cell::new(false) };
}

/// Runs folder I/O on a thread of its own, so that the caller, which may hold
/// the session mutex, stops waiting for a folder that doesn't answer once it
/// is asked to stop or `limit` passes without progress (003 FR-037, 042
/// FR-011). A thread left behind holds only paths and what the files hold,
/// which is encrypted.
fn apart<T: Send + 'static>(
    folder: &Path,
    limit: Duration,
    work: impl FnOnce(&Going) -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    if stop_asked() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let watched = watch().is_some();
    if (watched && STALLED.get()) || running().get(folder).is_some_and(|n| *n >= STUCK_MAX) {
        return Err(io::ErrorKind::TimedOut.into());
    }
    super::testing::counted();
    let going = Arc::new(Going::default());
    let theirs = Arc::clone(&going);
    let path = folder.to_owned();
    let (send, receive) = mpsc::sync_channel(1);
    let back = |folder: &Path| {
        if let Some(n) = running().get_mut(folder) {
            *n -= 1;
        }
    };
    *running().entry(path.clone()).or_default() += 1;
    std::thread::Builder::new()
        .name("link-folder".into())
        .spawn(move || {
            super::testing::hold(&path);
            let _ = send.send(work(&theirs));
            back(&path);
        })
        .inspect_err(|_| back(folder))?;
    let (mut done, mut since) = (0, Instant::now());
    let gave_up = loop {
        match receive.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("the folder's thread ended"));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if stop_asked() {
            break io::ErrorKind::Interrupted;
        }
        let now = going.done.load(Ordering::SeqCst);
        if now != done {
            (done, since) = (now, Instant::now());
        } else if since.elapsed() >= limit {
            STALLED.set(watched);
            break io::ErrorKind::TimedOut;
        }
    };
    going.left.store(true, Ordering::SeqCst);
    Err(gave_up.into())
}

/// Whether [`apart`] stopped waiting, or could have: nothing is known about the
/// file it was on.
fn gave_up(err: &io::Error) -> bool {
    matches!(err.kind(), io::ErrorKind::Interrupted | io::ErrorKind::TimedOut)
}

pub fn io_error(err: &io::Error) -> CommandError {
    if err.kind() == io::ErrorKind::Interrupted && stop_asked() {
        return canceled();
    }
    log::error!("a changes file or its folder: {err}");
    CommandError::from_io(err, || {
        CommandError::new("LINK_FOLDER_UNAVAILABLE", "The changes folder couldn't be used.")
    })
}

/// Every name in the folder, in order: no more than [`NAMES_MAX`] of them.
pub fn names(folder: &Path) -> Result<Vec<String>> {
    names_counted(folder).map(|(names, _)| names)
}

/// More entries than this in the exchange folder are not listed, so a folder
/// full of planted names can't use up memory (042 FR-027).
pub const NAMES_MAX: usize = 100_000;

/// [`names`], and whether the folder held more than it lists.
fn names_counted(folder: &Path) -> Result<(Vec<String>, bool)> {
    let path = folder.to_owned();
    apart(folder, PROBE, move |_| fs::metadata(&path).map(drop)).map_err(|e| io_error(&e))?;
    let path = folder.to_owned();
    apart(folder, STALL, move |going| list(&path, going)).map_err(|e| io_error(&e))
}

fn list(folder: &Path, going: &Going) -> io::Result<(Vec<String>, bool)> {
    let mut names = Vec::new();
    let mut more = false;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        going.progress();
        if going.left() || names.len() >= NAMES_MAX {
            more = true;
            break;
        }
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    Ok((names, more))
}

/// What a scan says when it stopped short: the folder holds more than it reads,
/// so nothing may be done on the strength of having read all of it.
pub fn too_many() -> CommandError {
    CommandError::new(
        "LINK_TOO_MANY_FILES",
        "There are too many files in the exchange folder to read them all. Remove the ones that \
         don't belong there, or remove a copy that is no longer used.",
    )
}

/// A finished file whose header parsed. Nothing in it is trusted until its
/// writer's signature is checked.
#[derive(Clone)]
pub struct Found {
    pub name: String,
    pub path: PathBuf,
    pub writer: String,
    pub header: Header,
    /// Whether the header says what the name does: who wrote it, and as which
    /// number.
    pub named_truly: bool,
    /// The preamble and header: what `signature` covers.
    pub signed: Vec<u8>,
    pub signature: [u8; SIGNATURE],
    pub modified: SystemTime,
}

impl Found {
    pub fn signed_by(&self, public: &[u8]) -> bool {
        format::verify(public, &self.signed, &self.signature)
    }

    pub fn is_supplement(&self) -> bool {
        matches!(self.header.body, Body::Supplement { .. })
    }

    /// Its place in its writer's sequence.
    pub fn position(&self) -> u64 {
        if self.header.reissues == 0 { self.header.number } else { self.header.reissues }
    }

    pub fn number(&self) -> u64 {
        self.header.number
    }

    pub fn file_id(&self) -> String {
        format::id_text(&self.header.file_id)
    }
}

fn read_exact(file: &mut File, len: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    bytes.resize(len, 0);
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Opens a folder file once, following no link: what it is and how long comes
/// from the handle, so nothing swapped in at its name afterwards is read. None
/// when it is not a regular file.
fn open_regular(path: &Path) -> io::Result<Option<(File, u64)>> {
    let file = match crate::services::scratch::open_no_follow(OpenOptions::new().read(true), path) {
        Ok(file) => file,
        #[cfg(unix)]
        Err(err) if err.raw_os_error() == Some(libc::ELOOP) => return Ok(None),
        Err(err) => return Err(err),
    };
    let meta = file.metadata()?;
    Ok(meta.is_file().then_some((file, meta.len())))
}

#[cfg(test)]
fn read_header(path: &Path) -> std::result::Result<Found, RefusalReason> {
    read_header_counting(path, &mut 0).unwrap_or(Err(RefusalReason::Damaged))
}

/// [`read_header`], adding the bytes it asked of the file to `read`. An I/O
/// error opening or reading the file is the outer `Err`: it says nothing about
/// the file's content, so it is not a verdict to remember.
fn read_header_counting(
    path: &Path,
    read: &mut u64,
) -> io::Result<std::result::Result<Found, RefusalReason>> {
    let damaged = Ok(Err(RefusalReason::Damaged));
    let Some((mut file, len)) = open_regular(path)? else { return damaged };
    let modified = file.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    *read += PREAMBLE as u64;
    let fixed = (PREAMBLE + SIGNATURE) as u64;
    if len < PREAMBLE as u64 {
        return damaged;
    }
    let mut signed = read_exact(&mut file, PREAMBLE)?;
    if !signed.starts_with(format::MAGIC) {
        return damaged;
    }
    match u16::from_be_bytes([signed[8], signed[9]]) {
        format::VERSION => {}
        0 => return damaged,
        _ => return Ok(Err(RefusalReason::Newer)),
    }
    if len < fixed {
        return damaged;
    }
    let length = u32::from_be_bytes([signed[10], signed[11], signed[12], signed[13]]) as u64;
    if length > format::HEADER_MAX || length > len - fixed {
        return damaged;
    }
    *read += length + SIGNATURE as u64;
    signed.extend(read_exact(&mut file, length as usize)?);
    let signature = read_exact(&mut file, SIGNATURE)?;
    let Some(header) = Header::parse(&signed) else { return damaged };
    let database = match &header.body {
        Body::Changes { database_len, .. } => *database_len,
        Body::Supplement { .. } => 0,
    };
    if len - fixed - length != database {
        return damaged;
    }
    let Ok(signature) = signature.try_into() else { return damaged };
    Ok(Ok(Found {
        name: String::new(),
        named_truly: false,
        path: path.to_owned(),
        writer: format::id_text(&header.writer),
        header,
        signed,
        signature,
        modified,
    }))
}

/// What the caller does with a header it was shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Kept: the caller reads the file on.
    Yes,
    /// Dropped, and what a watched scan remembers of it: whether it leaves
    /// something out of what other copies read (041 FR-039).
    Remembered { left_out: bool },
}

/// What a scan found.
#[derive(Default)]
pub struct Scanned {
    pub files: Vec<std::result::Result<Found, (String, RefusalReason)>>,
    /// Some file said something was left out of what other copies read.
    pub left_out: bool,
    /// A watched scan stopped at its budget: more files than it reads (042
    /// FR-027).
    pub over: bool,
}

/// What a watched scan may know about the folder's writers (042 FR-027).
pub struct Rules<'a> {
    /// Whether a writer is this copy or one it knows: a file named for another
    /// is not opened.
    pub known: &'a dyn Fn(&str) -> bool,
    /// How far each writer's files are applied: files below it are not read.
    pub applied: Option<&'a BTreeMap<String, u64>>,
    /// Grows when what a signature is checked against does (a copy or a key
    /// notice is learned): a remembered refusal for a signature only stands
    /// until it does.
    pub knowledge: usize,
    /// What the scan is for: a verdict is only reused by the kind of scan that
    /// made it, since each keeps different files.
    pub purpose: Purpose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Purpose {
    Reading,
    Headers,
}

/// A file a scan has already read, never read again while it is as it was:
/// finished files are written once (042 FR-027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Refused(RefusalReason),
    Remembered { left_out: bool },
}

#[derive(Debug, Clone, Copy)]
struct Seen1 {
    len: u64,
    modified: SystemTime,
    verdict: Verdict,
    /// The knowledge it was judged with, for a verdict that depends on it.
    knowledge: Option<usize>,
}

/// The files read so far, in memory only: nothing about it is kept on disk and
/// a new launch starts empty (042 FR-027).
#[derive(Debug, Default)]
pub struct Seen(HashMap<(PathBuf, Purpose), Seen1>);

/// Remembering more than this many files stops, so a folder full of planted
/// names can't grow it without end; reading them is still bounded by `Watch`.
const SEEN_MAX: usize = 100_000;

/// What a scan reads at most: files, and bytes of headers.
pub const SCAN_FILES: usize = 1_000;
pub const SCAN_BYTES: u64 = 64 * 1024 * 1024;
/// And how many of one writer's files a scan reads, the next ones to apply
/// first: the rest are read once these are applied.
pub const PER_WRITER: usize = 64;

/// A desktop cycle's hold on the scans it runs (042 FR-027): they stop when
/// `canceled` is set, read no more than the limits above, and never read a
/// file twice.
#[derive(Clone)]
pub struct Watch {
    pub canceled: Option<Arc<AtomicBool>>,
    pub seen: Arc<Mutex<Seen>>,
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Runs `then` with its scans watched.
pub fn watching<T>(watch: Watch, then: impl FnOnce() -> T) -> T {
    struct Restore(Option<Watch>, bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            WATCH.with(|w| *w.borrow_mut() = self.0.take());
            STALLED.set(self.1);
        }
    }
    let _restore = Restore(WATCH.with(|w| w.borrow_mut().replace(watch)), STALLED.replace(false));
    then()
}

fn watch() -> Option<Watch> {
    WATCH.with(|w| w.borrow().clone())
}

fn canceled() -> CommandError {
    CommandError::new("LINK_CANCELED", "The exchange was stopped.")
}

pub(super) fn stop_asked() -> bool {
    watch().and_then(|watch| watch.canceled).is_some_and(|canceled| canceled.load(Ordering::SeqCst))
}

/// Fails once a stop is asked for, so what is being saved is rolled back.
pub(super) fn go_on() -> Result<()> {
    if stop_asked() {
        return Err(canceled());
    }
    Ok(())
}

/// Every finished file's header, or why it can't be read. `keep` says whether a
/// header is kept (`Ok(true)`), dropped (`Ok(false)`) or refused: what it
/// doesn't keep is freed at once, since a planted header can be 16 MiB.
#[cfg(test)]
pub fn scan(
    folder: &Path,
    mut keep: impl FnMut(&Found) -> std::result::Result<bool, RefusalReason>,
) -> Result<Vec<std::result::Result<Found, (String, RefusalReason)>>> {
    let rules = Rules { known: &|_| true, applied: None, knowledge: 0, purpose: Purpose::Reading };
    let kept = |found: &Found| {
        keep(found).map(|yes| if yes { Kept::Yes } else { Kept::Remembered { left_out: false } })
    };
    Ok(scan_with(folder, &rules, kept)?.files)
}

/// [`scan`], and inside [`watching`] a scan that can be stopped, reads a bounded
/// number of files and never reads one twice: it opens no file named for a
/// writer `rules` doesn't know, none below what is applied, and no more than
/// [`PER_WRITER`] of a writer's, the lowest numbers first (042 FR-027). Outside
/// a watch `rules` don't apply and every file is read.
pub fn scan_with(
    folder: &Path,
    rules: &Rules,
    mut keep: impl FnMut(&Found) -> std::result::Result<Kept, RefusalReason>,
) -> Result<Scanned> {
    let watch = watch();
    let mut scanned = Scanned::default();
    let (mut reads, mut bytes) = (0usize, 0u64);
    let mut per_writer: HashMap<String, usize> = HashMap::new();
    let (listed, more) = names_counted(folder)?;
    scanned.over = more;
    let mut found: Vec<(String, String, u64)> = listed
        .into_iter()
        .filter_map(|n| {
            parse_name(&n).map(|(copy, number)| (copy.to_owned(), number)).map(|(c, i)| (n, c, i))
        })
        .collect();
    if watch.is_some() {
        // By number, not by name: a writer's next files come first.
        found.sort_by(|a, b| (&a.1, a.2).cmp(&(&b.1, b.2)));
    }
    // One thread for a batch of names, not one per name, so that a folder full
    // of planted names can't make a scan cost a thread each (042 FR-027).
    let mut stats: HashMap<String, Option<(u64, SystemTime)>> = HashMap::new();
    if watch.is_some() {
        let wanted: Vec<&str> = found
            .iter()
            .filter(|(_, copy, number)| {
                (rules.known)(copy)
                    && !rules
                        .applied
                        .is_some_and(|a| a.get(copy.as_str()).is_some_and(|n| *number < *n))
            })
            .map(|(name, ..)| name.as_str())
            .collect();
        for batch in wanted.chunks(STAT_BATCH) {
            let paths: Vec<(String, PathBuf)> =
                batch.iter().map(|n| ((*n).to_owned(), folder.join(n))).collect();
            let got = apart(folder, STALL, move |going| {
                Ok(paths
                    .into_iter()
                    .map(|(name, path)| {
                        let at = fs::symlink_metadata(&path)
                            .ok()
                            .and_then(|m| Some((m.len(), m.modified().ok()?)));
                        going.progress();
                        (name, at)
                    })
                    .collect::<Vec<_>>())
            });
            match got {
                Err(err) if gave_up(&err) => return Err(io_error(&err)),
                Ok(done) => stats.extend(done),
                Err(_) => {}
            }
        }
    }
    for (name, copy, number) in found {
        let copy = copy.as_str();
        let path = folder.join(&name);
        let mut at = None;
        if let Some(watch) = &watch {
            if watch.canceled.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                return Err(canceled());
            }
            if !(rules.known)(copy) {
                continue;
            }
            if rules.applied.is_some_and(|applied| applied.get(copy).is_some_and(|n| number < *n)) {
                continue;
            }
            at = stats.get(&name).copied().flatten();
            if let Some((len, modified)) = at {
                let seen = watch.seen.lock().unwrap_or_else(|e| e.into_inner());
                let current = |s: &&Seen1| {
                    s.len == len
                        && s.modified == modified
                        && s.knowledge.is_none_or(|k| k == rules.knowledge)
                };
                if let Some(before) = seen.0.get(&(path.clone(), rules.purpose)).filter(current) {
                    match before.verdict {
                        Verdict::Refused(why) => scanned.files.push(Err((name, why))),
                        Verdict::Remembered { left_out } => scanned.left_out |= left_out,
                    }
                    continue;
                }
            }
            let used = per_writer.entry(copy.to_owned()).or_default();
            if rules.applied.is_some() && *used >= PER_WRITER {
                continue;
            }
            *used += 1;
        }
        // The limits hold for every scan, watched or not.
        if reads >= SCAN_FILES || bytes >= SCAN_BYTES {
            scanned.over = true;
            break;
        }
        reads += 1;
        let header = {
            let path = path.clone();
            apart(folder, STALL, move |_| {
                let mut read = 0;
                let header = read_header_counting(&path, &mut read);
                Ok((header, read))
            })
        };
        let (header, read) = header.map_err(|e| io_error(&e))?;
        if let Err(err) = &header
            && gave_up(err)
        {
            return Err(io_error(err));
        }
        bytes += read;
        let (header, remember) = match header {
            Ok(header) => (header, true),
            Err(_) => (Err(RefusalReason::Damaged), false),
        };
        let (outcome, verdict) = match header {
            Ok(found) => {
                let named_truly = found.writer == copy && found.header.number == number;
                let found = Found { name: name.clone(), named_truly, ..found };
                match keep(&found) {
                    Ok(Kept::Yes) => (Some(Ok(found)), None),
                    Ok(Kept::Remembered { left_out }) => {
                        scanned.left_out |= left_out;
                        (None, Some((Verdict::Remembered { left_out }, true)))
                    }
                    Err(why) => (
                        Some(Err((name, why))),
                        Some((Verdict::Refused(why), why == RefusalReason::Signature)),
                    ),
                }
            }
            Err(why) => (Some(Err((name, why))), Some((Verdict::Refused(why), false))),
        };
        let verdict = verdict.filter(|_| remember);
        if let (Some(watch), Some((len, modified)), Some((verdict, tied))) = (&watch, at, verdict) {
            let mut seen = watch.seen.lock().unwrap_or_else(|e| e.into_inner());
            if seen.0.len() < SEEN_MAX || seen.0.contains_key(&(path.clone(), rules.purpose)) {
                let knowledge = tied.then_some(rules.knowledge);
                seen.0.insert((path, rules.purpose), Seen1 { len, modified, verdict, knowledge });
            }
        }
        scanned.files.extend(outcome);
    }
    Ok(scanned)
}

/// Writes a changes file's database to the new file `to`, checking its hash.
/// The file is opened once: it must be as long as its signed header says, and
/// no more than the signed database length is copied.
pub fn extract_database(
    found: &Found,
    to: &Path,
) -> Result<std::result::Result<(), RefusalReason>> {
    let Body::Changes { database_hash, database_len, .. } = &found.header.body else {
        return Ok(Err(RefusalReason::Damaged));
    };
    let folder = found.path.parent().ok_or_else(super::damaged)?;
    let start = (found.signed.len() + SIGNATURE) as u64;
    let (database_len, database_hash) = (*database_len, *database_hash);
    let from = {
        let path = found.path.clone();
        apart(folder, STALL, move |_| open_regular(&path)).map_err(|e| io_error(&e))?
    };
    let Some((mut from, len)) = from else {
        return Ok(Err(RefusalReason::Damaged));
    };
    if len != start + database_len {
        return Ok(Err(RefusalReason::Damaged));
    }
    check_room(database_len, to.parent().ok_or_else(super::damaged)?)?;
    let to = to.to_owned();
    let copied = apart(folder, STALL, move |going| {
        from.seek(SeekFrom::Start(start))?;
        let mut out = crate::services::scratch::create(&to)?;
        let copied = copy_hashing(&mut from.take(database_len), &mut out, going);
        drop(out);
        // Its `Scratch` may be gone already.
        if going.left() {
            delete(&to);
        }
        copied
    });
    let (copied, hash) = copied.map_err(|e| io_error(&e))?;
    Ok((copied == database_len && hash == database_hash)
        .then_some(())
        .ok_or(RefusalReason::Damaged))
}

/// Refuses to start a file of `len` bytes `dir` has no room for.
pub fn check_room(len: u64, dir: &Path) -> Result<()> {
    crate::services::disk_space::check_room_for_copy(len, dir).map_err(|short| {
        CommandError::insufficient_space(short.bytes_needed, short.bytes_available, &short.path)
    })
}

/// [`check_room`] for the exchange folder, which may not answer.
pub fn check_folder_room(len: u64, folder: &Path) -> Result<()> {
    if crate::services::disk_space::testing::faked(folder).is_some() {
        return check_room(len, folder);
    }
    let path = folder.to_owned();
    apart(folder, STALL, move |_| Ok(check_room(len, &path))).map_err(|e| io_error(&e))?
}

/// Whether the folder already has a file of this name.
pub fn has(folder: &Path, name: &str) -> Result<bool> {
    let path = folder.join(name);
    apart(folder, STALL, move |_| Ok(path.exists())).map_err(|e| io_error(&e))
}

/// [`delete`] for a file in the exchange folder. An error when it was given up
/// on, so that nothing is forgotten about a file that may still be there.
pub fn remove(path: &Path) -> Result<()> {
    let folder = path.parent().ok_or_else(super::damaged)?;
    let target = path.to_owned();
    let removed = apart(folder, STALL, move |going| {
        delete_telling(&target, &mut |_, _| going.progress());
        Ok(())
    });
    removed.map_err(|e| io_error(&e))
}

/// A working file beside the collection, securely deleted when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    /// A new name in the folder of the database open on `conn`.
    pub fn beside(conn: &rusqlite::Connection) -> Result<Scratch> {
        let (dir, prefix) = scratch_names(conn)?;
        let random = crate::db::random_hex(8).map_err(|_| super::internal())?;
        Ok(Scratch(dir.join(format!("{prefix}{random}.hoplodex"))))
    }
}

/// Where this collection's working files go, and how their names begin, which
/// tells them from those of another collection in the same folder.
fn scratch_names(conn: &rusqlite::Connection) -> Result<(&Path, String)> {
    let dir = conn.path().and_then(|p| Path::new(p).parent()).ok_or_else(super::damaged)?;
    let id = crate::db::read_database_id(conn)?;
    Ok((dir, format!(".link-{id}-")))
}

/// Securely deletes the working files a stopped process left. They hold record
/// text. Best effort: what can't be listed is left.
pub fn sweep_scratch(conn: &rusqlite::Connection) {
    let Ok((dir, prefix)) = scratch_names(conn) else { return };
    let Ok((found, _)) = list(dir, &Going::default()) else { return };
    // A journal sorts after its database, and goes first, overwritten.
    for name in found.iter().rev().filter(|name| name.starts_with(&prefix)) {
        delete(&dir.join(name));
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        delete(&self.0);
    }
}

/// Securely deletes a file, and the journal opening it may have left. A file
/// already gone is nothing to report.
pub fn delete(path: &Path) {
    delete_telling(path, &mut |_, _| {});
}

fn delete_telling(path: &Path, progress: &mut dyn FnMut(u64, u64)) {
    if let Err(err) = secure_delete::secure_delete_file_telling(path, progress)
        && err.kind() != io::ErrorKind::NotFound
    {
        log::warn!("could not remove {}: {err}", crate::logging::place(path));
    }
    let mut journal = path.as_os_str().to_owned();
    journal.push("-journal");
    let _ = fs::remove_file(journal);
}

/// Writes a finished file's bytes under its temporary name, flushed to disk. A
/// stop leaves what was written for the next write's sweep, so that nothing
/// more goes to the folder.
pub fn write_temporary(
    folder: &Path,
    name: &str,
    signed: &[u8],
    signature: &[u8; SIGNATURE],
    database: Option<&Path>,
) -> Result<PathBuf> {
    let path = folder.join(format!("{name}{TEMPORARY}"));
    let (signed, signature) = (signed.to_vec(), *signature);
    let database = database.map(Path::to_owned);
    let target = path.clone();
    let written = apart(folder, STALL, move |going| {
        let written: std::result::Result<(), CopyError> = (|| {
            let mut out = crate::services::scratch::create(&target)?;
            going.progress();
            out.write_all(&signed)?;
            out.write_all(&signature)?;
            match database {
                Some(database) => {
                    // Flushed as it goes, so that a slow folder shows progress.
                    let flush = out.try_clone()?;
                    copy_chunked(&File::open(database)?, out, &|| going.left(), &mut |_, _| {
                        let _ = flush.sync_data();
                        going.progress();
                    })
                }
                None => Ok(out.sync_all()?),
            }
        })();
        match written {
            Ok(()) => Ok(true),
            Err(CopyError::Stopped) => Ok(false),
            Err(CopyError::Io(err)) => {
                delete(&target);
                Err(err)
            }
        }
    });
    match written {
        Ok(true) => Ok(path),
        Ok(false) => Err(canceled()),
        Err(err) => Err(io_error(&err)),
    }
}

/// Gives a written file its finished name: readers see the whole file or none.
pub fn publish(temporary: &Path, finished: &Path) -> Result<()> {
    let folder = finished.parent().ok_or_else(super::damaged)?;
    let (temporary, finished) = (temporary.to_owned(), finished.to_owned());
    apart(folder, STALL, move |_| {
        fs::rename(&temporary, &finished).inspect_err(|_| delete(&temporary))
    })
    .map_err(|err| io_error(&err))
}

/// The length and SHA-256 of a file's content, writing it to `to`.
fn copy_hashing(
    from: &mut dyn Read,
    to: &mut dyn Write,
    going: &Going,
) -> io::Result<(u64, [u8; 32])> {
    let mut hash = Sha256::new();
    let mut length = 0;
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if going.left() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let read = from.read(&mut chunk)?;
        if read == 0 {
            return Ok((length, hash.finalize().into()));
        }
        hash.update(&chunk[..read]);
        to.write_all(&chunk[..read])?;
        length += read as u64;
        going.progress();
    }
}

pub fn measure(path: &Path) -> Result<(u64, [u8; 32])> {
    File::open(path)
        .and_then(|mut file| copy_hashing(&mut file, &mut io::sink(), &Going::default()))
        .map_err(|e| io_error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::link::format::Entry;

    // A file too short to hold a header and signature is a stable content
    // verdict, not an I/O error: the same file is never worth reading again.
    #[test]
    fn a_file_too_short_for_its_header_and_signature_is_damaged_not_an_io_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join(name(&format::id_text(&[7; 16]), 1));
        let mut preamble = format::MAGIC.to_vec();
        preamble.extend(format::VERSION.to_be_bytes());
        preamble.extend(0u32.to_be_bytes());
        assert_eq!(preamble.len(), PREAMBLE);
        for bytes in [&b"short"[..], &preamble[..]] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(
                read_header_counting(&path, &mut 0).unwrap().err(),
                Some(RefusalReason::Damaged)
            );
        }
        fs::remove_file(&path).unwrap();
        assert!(read_header_counting(&path, &mut 0).is_err(), "a path nothing opens is an error");
    }

    // Makes `path` unopenable until the returned closure runs; None when this
    // account can open it regardless.
    fn unopenable(path: &Path) -> Option<Box<dyn FnOnce()>> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o0)).unwrap();
            if File::open(path).is_ok() {
                fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
                return None;
            }
            let path = path.to_owned();
            Some(Box::new(move || {
                fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap()
            }))
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = OpenOptions::new().read(true).share_mode(0).open(path).unwrap();
            Some(Box::new(move || drop(held)))
        }
    }

    // 042 FR-027 remembers a file already read, not one whose read failed: a
    // file a sync client holds for a moment is read again once it lets go.
    #[test]
    fn a_watched_scan_reads_again_a_file_it_could_not_open() {
        let dir = tempfile::TempDir::new().unwrap();
        supplement(dir.path(), 7, 1);
        let path = dir.path().join(name(&format::id_text(&[7; 16]), 1));
        let Some(release) = unopenable(&path) else { return };
        let (watch, _) = watch(None);
        let rules_now = rules(&|_| true, None, 0);
        let first = watching(watch.clone(), || {
            scan_with(dir.path(), &rules_now, |_| Ok(Kept::Yes)).unwrap()
        });
        assert_eq!(first.files.len(), 1);
        assert!(first.files[0].is_err(), "reported while it could not be opened");
        release();
        let second = watching(watch.clone(), || {
            scan_with(dir.path(), &rules_now, |_| Ok(Kept::Yes)).unwrap()
        });
        assert!(second.files[0].is_ok(), "read again, not remembered as refused");
    }

    // The other branch: a content verdict is remembered, so the file is not
    // opened again while it is as it was.
    #[test]
    fn a_watched_scan_does_not_read_again_a_file_whose_content_it_refused() {
        let dir = tempfile::TempDir::new().unwrap();
        supplement(dir.path(), 7, 1);
        let path = dir.path().join(name(&format::id_text(&[7; 16]), 1));
        let good = fs::read(&path).unwrap();
        fs::write(&path, vec![b'x'; good.len()]).unwrap();
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        let (watch, _) = watch(None);
        let rules_now = rules(&|_| true, None, 0);
        let scan_now = || {
            watching(watch.clone(), || {
                scan_with(dir.path(), &rules_now, |_| Ok(Kept::Yes)).unwrap().files
            })
        };
        assert_eq!(scan_now()[0].as_ref().err().map(|e| e.1), Some(RefusalReason::Damaged));
        fs::write(&path, &good).unwrap();
        fs::File::options().write(true).open(&path).unwrap().set_modified(before).unwrap();
        let again = scan_now();
        assert!(again[0].is_err(), "the first verdict stands: it was not opened again");
    }

    #[test]
    fn a_header_over_the_cap_is_refused_as_damaged() {
        let dir = tempfile::TempDir::new().unwrap();
        // A well-formed supplement: only its header's length can refuse it.
        let read = |entries: usize| {
            let entry = Entry {
                writer: [1; 16],
                number: 1,
                file_id: [2; 16],
                encapsulated: [3; 32],
                locked: [4; 48],
            };
            let header = Header {
                link: [5; 16],
                writer: [6; 16],
                file_id: [7; 16],
                number: 1,
                previous_number: 0,
                previous_id: [0; 16],
                reissues: 0,
                replacements: Vec::new(),
                body: Body::Supplement {
                    recipient: [8; 16],
                    recipient_key: [9; 32],
                    entries: vec![entry; entries],
                },
            };
            let path = dir.path().join("supplement");
            let mut bytes = header.encode();
            bytes.extend([0; SIGNATURE]);
            fs::write(&path, bytes).unwrap();
            read_header(&path).map(|_| ())
        };
        let fits = (format::HEADER_MAX as usize - 1024) / 120;
        assert_eq!(read(fits), Ok(()));
        assert_eq!(read(fits + 1024), Err(RefusalReason::Damaged));
    }

    // 041 FR-038: a header carries at most 64 key replacements; one more is
    // refused as damaged before any signature is looked at. The oracle is the
    // owner's cap of 64.
    #[test]
    fn a_header_with_too_many_key_replacements_is_refused_as_damaged() {
        let dir = tempfile::TempDir::new().unwrap();
        let read = |count: usize| {
            let replacement = format::Replacement {
                reason: format::MOVE,
                time: 1,
                old_sign: [1; 32],
                old_receive: [2; 32],
                new_sign: [3; 32],
                new_receive: [4; 32],
                old_signature: [5; 64],
                new_signature: [6; 64],
            };
            let header = Header {
                link: [5; 16],
                writer: [6; 16],
                file_id: [7; 16],
                number: 1,
                previous_number: 0,
                previous_id: [0; 16],
                reissues: 0,
                replacements: vec![replacement; count],
                body: Body::Supplement {
                    recipient: [8; 16],
                    recipient_key: [9; 32],
                    entries: vec![],
                },
            };
            let path = dir.path().join("supplement");
            let mut bytes = header.encode();
            bytes.extend([0; SIGNATURE]);
            fs::write(&path, bytes).unwrap();
            read_header(&path).map(|_| ())
        };
        assert_eq!(read(format::REPLACEMENTS_MAX), Ok(()));
        assert_eq!(read(format::REPLACEMENTS_MAX + 1), Err(RefusalReason::Damaged));
    }

    /// A finished changes file, signed with `signer`, holding `database`.
    fn changes_file(dir: &Path, database: &[u8]) -> Found {
        let header = Header {
            link: [5; 16],
            writer: [6; 16],
            file_id: [7; 16],
            number: 1,
            previous_number: 0,
            previous_id: [0; 16],
            reissues: 0,
            replacements: Vec::new(),
            body: Body::Changes {
                database_len: database.len() as u64,
                database_hash: format::sha256(database),
                recipients: Vec::new(),
            },
        };
        let mut bytes = header.encode();
        bytes.extend([0; SIGNATURE]);
        bytes.extend(database);
        fs::write(dir.join(name(&format::id_text(&[6; 16]), 1)), bytes).unwrap();
        scan(dir, |_| Ok(true)).unwrap().pop().unwrap().expect("the file is read")
    }

    // 041 FR-013: the file is opened once, and what it holds is what the
    // signed header says. The oracle is the header's database length and hash.
    #[test]
    fn extracting_copies_the_database_a_header_names() {
        let dir = tempfile::TempDir::new().unwrap();
        let found = changes_file(dir.path(), b"database bytes");
        let to = dir.path().join("out");
        assert_eq!(extract_database(&found, &to).unwrap(), Ok(()));
        assert_eq!(fs::read(&to).unwrap(), b"database bytes");
    }

    #[test]
    fn a_file_that_grew_after_its_header_was_read_is_refused_before_copying() {
        let dir = tempfile::TempDir::new().unwrap();
        let found = changes_file(dir.path(), b"database bytes");
        fs::OpenOptions::new().append(true).open(&found.path).unwrap().write_all(b"more").unwrap();
        let to = dir.path().join("out");
        assert_eq!(extract_database(&found, &to).unwrap(), Err(RefusalReason::Damaged));
        assert!(!to.exists(), "nothing is copied from a file that is not as signed");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_put_in_a_files_place_after_its_header_was_read_is_not_followed() {
        let dir = tempfile::TempDir::new().unwrap();
        let found = changes_file(dir.path(), b"database bytes");
        let elsewhere = dir.path().join("elsewhere");
        fs::rename(&found.path, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &found.path).unwrap();
        let to = dir.path().join("out");
        assert_eq!(extract_database(&found, &to).unwrap(), Err(RefusalReason::Damaged));
        assert!(!to.exists());
    }

    // 041 FR-013: a header the caller does not vouch for is refused by name and
    // kept nowhere, however many are planted. The oracle is the files planted.
    #[test]
    fn scanning_keeps_only_the_headers_it_is_told_to() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 0..30u8 {
            let header = Header {
                link: [5; 16],
                writer: [n + 10; 16],
                file_id: [n; 16],
                number: 1,
                previous_number: 0,
                previous_id: [0; 16],
                reissues: 0,
                replacements: Vec::new(),
                body: Body::Supplement {
                    recipient: [8; 16],
                    recipient_key: [9; 32],
                    entries: vec![],
                },
            };
            let mut bytes = header.encode();
            bytes.extend([0; SIGNATURE]);
            fs::write(dir.path().join(name(&format::id_text(&[n + 10; 16]), 1)), bytes).unwrap();
        }
        let vouched = format::id_text(&[12; 16]);
        let scanned = scan(dir.path(), |found| {
            if found.writer == vouched { Ok(true) } else { Err(RefusalReason::Signature) }
        })
        .unwrap();
        assert_eq!(scanned.len(), 30);
        let kept: Vec<_> = scanned.iter().filter_map(|s| s.as_ref().ok()).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].writer, vouched);
        let refused: Vec<_> = scanned.iter().filter_map(|s| s.as_ref().err()).collect();
        assert_eq!(refused.len(), 29);
        assert!(refused.iter().all(|(_, why)| *why == RefusalReason::Signature));
        assert!(scan(dir.path(), |_| Ok(false)).unwrap().is_empty());
    }

    // 041 FR-013: a FIFO put under a finished file's name is refused as damaged;
    // opening it must not wait for a writer. The oracle is that the scan returns.
    #[cfg(unix)]
    #[test]
    fn a_fifo_under_a_finished_name_is_refused_without_waiting() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join(name(&format::id_text(&[6; 16]), 1));
        let c_path =
            std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()))
                .unwrap();
        // SAFETY: `c_path` is a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        let (done, scanned) = std::sync::mpsc::channel();
        let folder = dir.path().to_owned();
        std::thread::spawn(move || {
            let _ = done.send(scan(&folder, |_| Ok(true)).map(|s| s.len()));
        });
        let scanned = scanned.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(scanned.expect("the scan returned").unwrap(), 1);
        assert_eq!(read_header(&path).err(), Some(RefusalReason::Damaged));
    }

    #[test]
    fn extracting_checks_room_for_the_signed_length_first() {
        let dir = tempfile::TempDir::new().unwrap();
        let found = changes_file(dir.path(), b"database bytes");
        let to = dir.path().join("out");
        let here = dir.path().to_owned();
        let _space = crate::services::disk_space::testing::fake_available_space(move |d| {
            (d == here).then_some(0)
        });
        let err = extract_database(&found, &to).unwrap_err();
        assert_eq!(err.code, "INSUFFICIENT_SPACE");
        assert!(!to.exists());
    }

    // 042 FR-027: what a watched scan bounds. The oracle is the owner's
    // decisions: at most 1,000 files or 64 MiB of headers a scan, a writer's
    // next 64 files, nothing for a writer the copy doesn't know or below what
    // is applied, a file never read twice, and a stop at every file.
    fn watch(canceled: Option<Arc<AtomicBool>>) -> (Watch, Arc<Mutex<Seen>>) {
        let seen = Arc::new(Mutex::new(Seen::default()));
        (Watch { canceled, seen: Arc::clone(&seen) }, seen)
    }

    fn rules<'a>(
        known: &'a dyn Fn(&str) -> bool,
        applied: Option<&'a BTreeMap<String, u64>>,
        knowledge: usize,
    ) -> Rules<'a> {
        Rules { known, applied, knowledge, purpose: Purpose::Reading }
    }

    fn planted(dir: &Path, writer: u8, number: u64, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name(&format::id_text(&[writer; 16]), number));
        fs::write(&path, bytes).unwrap();
        path
    }

    /// A well-formed supplement, written as `writer`'s file `number`.
    fn supplement(dir: &Path, writer: u8, number: u64) {
        let header = Header {
            link: [5; 16],
            writer: [writer; 16],
            file_id: [writer; 16],
            number,
            previous_number: 0,
            previous_id: [0; 16],
            reissues: 0,
            replacements: Vec::new(),
            body: Body::Supplement { recipient: [8; 16], recipient_key: [9; 32], entries: vec![] },
        };
        let mut bytes = header.encode();
        bytes.extend([0; SIGNATURE]);
        planted(dir, writer, number, &bytes);
    }

    /// A file that declares a 16 MiB header, which a reader reads in full
    /// before it finds the header isn't one.
    fn heavy(dir: &Path, writer: u8, number: u64) {
        let path = planted(dir, writer, number, b"");
        let mut preamble = format::MAGIC.to_vec();
        preamble.extend(format::VERSION.to_be_bytes());
        preamble.extend((format::HEADER_MAX as u32).to_be_bytes());
        let mut file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.write_all(&preamble).unwrap();
        file.set_len((PREAMBLE + SIGNATURE) as u64 + format::HEADER_MAX).unwrap();
    }

    fn scanned(dir: &Path, rules: &Rules, seen: &Watch) -> Scanned {
        watching(seen.clone(), || scan_with(dir, rules, |_| Err(RefusalReason::Signature)).unwrap())
    }

    #[test]
    fn a_watched_scan_stops_at_the_files_it_may_read() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 0..SCAN_FILES as u64 + 100 {
            planted(dir.path(), (n % 40) as u8, n / 40 + 1, b"x");
        }
        let (watch, _) = watch(None);
        let found = scanned(dir.path(), &rules(&|_| true, None, 0), &watch);
        assert_eq!(found.files.len(), SCAN_FILES);
        assert!(found.over, "more files than a scan reads is said, not hidden");
    }

    #[test]
    fn a_watched_scan_stops_at_the_bytes_it_may_read() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 1..=10 {
            heavy(dir.path(), 7, n);
        }
        let (watch, _) = watch(None);
        let found = scanned(dir.path(), &rules(&|_| true, None, 0), &watch);
        assert_eq!(found.files.len(), 4, "4 headers of 16 MiB are 64 MiB");
        assert!(found.over);
    }

    #[test]
    fn a_watched_scan_reads_a_writers_next_files_and_none_below_whats_applied() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 1..=200 {
            planted(dir.path(), 7, n, b"x");
        }
        let writer = format::id_text(&[7; 16]);
        let applied = BTreeMap::from([(writer, 50)]);
        let (watch, _) = watch(None);
        let found = scanned(dir.path(), &rules(&|_| true, Some(&applied), 0), &watch);
        let numbers: Vec<u64> = found
            .files
            .iter()
            .map(|f| parse_name(&f.as_ref().err().unwrap().0).unwrap().1)
            .collect();
        // The file at the applied number is read (its numbering is checked);
        // the next PER_WRITER - 1 follow; nothing below.
        assert_eq!(numbers, (50..50 + PER_WRITER as u64).collect::<Vec<_>>());
        assert!(!found.over, "waiting for the next scan is not too many files");
    }

    #[test]
    fn a_watched_scan_opens_no_file_of_a_writer_it_doesnt_know() {
        let dir = tempfile::TempDir::new().unwrap();
        heavy(dir.path(), 7, 1);
        planted(dir.path(), 8, 1, b"x");
        let known = format::id_text(&[8; 16]);
        let (watch, _) = watch(None);
        let found = scanned(dir.path(), &rules(&|w| w == known, None, 0), &watch);
        assert_eq!(found.files.len(), 1);
        assert!(found.files[0].as_ref().err().unwrap().0.starts_with(&known));
        // Unwatched, the same scan reads both.
        let all = scan_with(dir.path(), &rules(&|w| w == known, None, 0), |_| {
            Err(RefusalReason::Signature)
        })
        .unwrap();
        assert_eq!(all.files.len(), 2);
    }

    #[test]
    fn a_file_already_read_is_not_read_again_while_it_is_as_it_was() {
        let dir = tempfile::TempDir::new().unwrap();
        // A well-formed supplement, and a file of the same length that isn't
        // one, at its name.
        let header = Header {
            link: [5; 16],
            writer: [7; 16],
            file_id: [7; 16],
            number: 1,
            previous_number: 0,
            previous_id: [0; 16],
            reissues: 0,
            replacements: Vec::new(),
            body: Body::Supplement { recipient: [8; 16], recipient_key: [9; 32], entries: vec![] },
        };
        let mut good = header.encode();
        good.extend([0; SIGNATURE]);
        let path = planted(dir.path(), 7, 1, &vec![b'x'; good.len()]);
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        let (watch, _) = watch(None);
        let rules_now = rules(&|_| true, None, 0);
        let read_as = |reason| {
            watching(watch.clone(), || {
                scan_with(dir.path(), &rules_now, |_| Err(reason)).unwrap().files.len()
            })
        };
        assert_eq!(read_as(RefusalReason::Signature), 1, "read once: not a changes file");

        fs::write(&path, &good).unwrap();
        fs::File::options().write(true).open(&path).unwrap().set_modified(before).unwrap();
        let again = watching(watch.clone(), || {
            scan_with(dir.path(), &rules_now, |_| Ok(Kept::Yes)).unwrap()
        });
        assert!(
            again.files.iter().all(|f| f.is_err()),
            "the file as first read stands: it was not read again"
        );
        let fresh = Arc::new(Mutex::new(Seen::default()));
        let new_launch = watching(Watch { canceled: None, seen: fresh }, || {
            scan_with(dir.path(), &rules_now, |_| Ok(Kept::Yes)).unwrap()
        });
        assert!(new_launch.files[0].is_ok(), "a new launch remembers nothing");
    }

    #[test]
    fn a_refusal_for_a_signature_stands_only_while_what_it_was_checked_against_does() {
        let dir = tempfile::TempDir::new().unwrap();
        let header = Header {
            link: [5; 16],
            writer: [8; 16],
            file_id: [8; 16],
            number: 1,
            previous_number: 0,
            previous_id: [0; 16],
            reissues: 0,
            replacements: Vec::new(),
            body: Body::Supplement { recipient: [8; 16], recipient_key: [9; 32], entries: vec![] },
        };
        let mut bytes = header.encode();
        bytes.extend([0; SIGNATURE]);
        planted(dir.path(), 8, 1, &bytes);
        let (watch, _) = watch(None);
        let asked = std::cell::Cell::new(0);
        let scan_at = |knowledge| {
            watching(watch.clone(), || {
                let rules = rules(&|_| true, None, knowledge);
                scan_with(dir.path(), &rules, |_| {
                    asked.set(asked.get() + 1);
                    Err(RefusalReason::Signature)
                })
                .unwrap()
            })
        };
        assert_eq!(scan_at(1).files.len(), 1);
        assert_eq!(scan_at(1).files.len(), 1, "still listed as refused");
        assert_eq!(asked.get(), 1, "the same knowledge asks once");
        scan_at(2);
        assert_eq!(asked.get(), 2, "a key or copy learned asks again");
    }

    #[test]
    fn a_verdict_is_reused_only_by_the_kind_of_scan_that_made_it() {
        let dir = tempfile::TempDir::new().unwrap();
        supplement(dir.path(), 7, 1);
        let (watch, _) = watch(None);
        let scan_for = |purpose, kept| {
            watching(watch.clone(), || {
                let rules = Rules { known: &|_| true, applied: None, knowledge: 1, purpose };
                scan_with(dir.path(), &rules, |_| Ok(kept)).unwrap()
            })
        };
        let reading = scan_for(Purpose::Reading, Kept::Remembered { left_out: false });
        assert!(reading.files.is_empty(), "a read drops the file it remembers");
        let headers = scan_for(Purpose::Headers, Kept::Yes);
        assert_eq!(headers.files.len(), 1, "a header scan still keeps it");
        let again = scan_for(Purpose::Reading, Kept::Yes);
        assert!(again.files.is_empty(), "the read's own verdict stands for the read");
    }

    #[test]
    fn a_watched_scan_stops_between_files_when_asked() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 1..=5 {
            supplement(dir.path(), 7, n);
        }
        let flag = Arc::new(AtomicBool::new(false));
        let (watch, _) = watch(Some(Arc::clone(&flag)));
        let asked = std::cell::Cell::new(0);
        let result = watching(watch, || {
            scan_with(dir.path(), &rules(&|_| true, None, 0), |_| {
                asked.set(asked.get() + 1);
                flag.store(true, Ordering::SeqCst);
                Ok(Kept::Remembered { left_out: false })
            })
        });
        assert_eq!(result.err().map(|e| e.code), Some("LINK_CANCELED".into()));
        assert_eq!(asked.get(), 1, "the next file is not opened once it is asked to stop");
    }

    // 042 FR-011, 003 FR-037: however quickly the folder answers.
    #[test]
    fn no_folder_call_starts_once_a_stop_is_asked() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = planted(dir.path(), 7, 1, b"x");
        let (watch, _) = watch(Some(Arc::new(AtomicBool::new(true))));
        watching(watch, || {
            assert_eq!(remove(&path).unwrap_err().code, "LINK_CANCELED");
            assert_eq!(has(dir.path(), "x").unwrap_err().code, "LINK_CANCELED");
        });
        assert!(path.exists(), "nothing is deleted after the stop");
    }

    #[test]
    fn a_scan_that_isnt_watched_stops_at_the_same_limits() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 1..=10 {
            heavy(dir.path(), 7, n);
        }
        let found =
            scan_with(dir.path(), &rules(&|_| true, None, 0), |_| Err(RefusalReason::Signature))
                .unwrap();
        assert_eq!(found.files.len(), 4, "4 headers of 16 MiB are 64 MiB");
        assert!(found.over);
    }

    #[test]
    fn a_folder_with_more_entries_than_are_listed_says_so_and_lists_no_more() {
        let dir = tempfile::TempDir::new().unwrap();
        for n in 0..=NAMES_MAX as u64 {
            fs::File::create(dir.path().join(name(&format::id_text(&[7; 16]), n + 1))).unwrap();
        }
        let (listed, more) = names_counted(dir.path()).unwrap();
        assert_eq!(listed.len(), NAMES_MAX);
        assert!(more);
        let found =
            scan_with(dir.path(), &rules(&|_| true, None, 0), |_| Err(RefusalReason::Signature))
                .unwrap();
        assert!(found.over, "what the folder holds past the cap is said, not hidden");
        assert!(found.files.len() <= SCAN_FILES);
    }
}
