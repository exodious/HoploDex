//! The folder copies exchange changes files through (041 FR-012): which names
//! are finished files, and reading a file's header and database.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use super::format::{self, Body, Header, PREAMBLE, SIGNATURE};
use super::{RefusalReason, Result};
use crate::commands::CommandError;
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

pub fn io_error(err: &io::Error) -> CommandError {
    log::error!("a changes file or its folder: {err}");
    CommandError::from_io(err, || {
        CommandError::new("LINK_FOLDER_UNAVAILABLE", "The changes folder couldn't be used.")
    })
}

/// Every name in the folder, in order.
pub fn names(folder: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| io_error(&e))? {
        let entry = entry.map_err(|e| io_error(&e))?;
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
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

fn read_exact(file: &mut File, len: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).ok()?;
    bytes.resize(len, 0);
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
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

fn read_header(path: &Path) -> std::result::Result<Found, RefusalReason> {
    let damaged = RefusalReason::Damaged;
    let (mut file, len) = open_regular(path).ok().flatten().ok_or(damaged)?;
    let modified = file.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let mut signed = read_exact(&mut file, PREAMBLE).ok_or(damaged)?;
    if !signed.starts_with(format::MAGIC) {
        return Err(damaged);
    }
    match u16::from_be_bytes([signed[8], signed[9]]) {
        format::VERSION => {}
        0 => return Err(damaged),
        _ => return Err(RefusalReason::Newer),
    }
    let length = u32::from_be_bytes([signed[10], signed[11], signed[12], signed[13]]) as u64;
    let fixed = (PREAMBLE + SIGNATURE) as u64;
    if length > format::HEADER_MAX || length > len.saturating_sub(fixed) {
        return Err(damaged);
    }
    signed.extend(read_exact(&mut file, length as usize).ok_or(damaged)?);
    let signature = read_exact(&mut file, SIGNATURE).ok_or(damaged)?;
    let header = Header::parse(&signed).ok_or(damaged)?;
    let database = match &header.body {
        Body::Changes { database_len, .. } => *database_len,
        Body::Supplement { .. } => 0,
    };
    if len - fixed - length != database {
        return Err(damaged);
    }
    Ok(Found {
        name: String::new(),
        named_truly: false,
        path: path.to_owned(),
        writer: format::id_text(&header.writer),
        header,
        signed,
        signature: signature.try_into().map_err(|_| damaged)?,
        modified,
    })
}

/// Every finished file's header, or why it can't be read. `keep` says whether a
/// header is kept (`Ok(true)`), dropped (`Ok(false)`) or refused: what it
/// doesn't keep is freed at once, since a planted header can be 16 MiB.
pub fn scan(
    folder: &Path,
    mut keep: impl FnMut(&Found) -> std::result::Result<bool, RefusalReason>,
) -> Result<Vec<std::result::Result<Found, (String, RefusalReason)>>> {
    let mut scanned = Vec::new();
    for name in names(folder)? {
        let Some((copy, number)) = parse_name(&name) else { continue };
        let found = match read_header(&folder.join(&name)) {
            Ok(found) => {
                let named_truly = found.writer == copy && found.header.number == number;
                let found = Found { name: name.clone(), named_truly, ..found };
                match keep(&found) {
                    Ok(true) => Ok(found),
                    Ok(false) => continue,
                    Err(why) => Err((name, why)),
                }
            }
            Err(why) => Err((name, why)),
        };
        scanned.push(found);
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
    let Some((mut from, len)) = open_regular(&found.path).map_err(|e| io_error(&e))? else {
        return Ok(Err(RefusalReason::Damaged));
    };
    let start = (found.signed.len() + SIGNATURE) as u64;
    if len != start + database_len {
        return Ok(Err(RefusalReason::Damaged));
    }
    check_room(*database_len, to.parent().ok_or_else(super::damaged)?)?;
    from.seek(SeekFrom::Start(start)).map_err(|e| io_error(&e))?;
    let mut out = crate::services::scratch::create(to).map_err(|e| io_error(&e))?;
    let (copied, hash) =
        copy_hashing(&mut from.take(*database_len), &mut out).map_err(|e| io_error(&e))?;
    Ok((copied == *database_len && hash == *database_hash)
        .then_some(())
        .ok_or(RefusalReason::Damaged))
}

/// Refuses to start a file of `len` bytes `dir` has no room for.
pub fn check_room(len: u64, dir: &Path) -> Result<()> {
    crate::services::disk_space::check_room_for_copy(len, dir).map_err(|short| {
        CommandError::insufficient_space(short.bytes_needed, short.bytes_available, &short.path)
    })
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
    let Ok(found) = names(dir) else { return };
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
    if let Err(err) = secure_delete::secure_delete_file(path)
        && err.kind() != io::ErrorKind::NotFound
    {
        log::warn!("could not remove {}: {err}", crate::logging::place(path));
    }
    let mut journal = path.as_os_str().to_owned();
    journal.push("-journal");
    let _ = fs::remove_file(journal);
}

/// Writes a finished file's bytes under its temporary name, flushed to disk.
pub fn write_temporary(
    folder: &Path,
    name: &str,
    signed: &[u8],
    signature: &[u8; SIGNATURE],
    database: Option<&Path>,
) -> Result<PathBuf> {
    let path = folder.join(format!("{name}{TEMPORARY}"));
    let written = (|| {
        let mut out = crate::services::scratch::create(&path)?;
        out.write_all(signed)?;
        out.write_all(signature)?;
        if let Some(database) = database {
            io::copy(&mut File::open(database)?, &mut out)?;
        }
        out.sync_all()
    })();
    match written {
        Ok(()) => Ok(path),
        Err(err) => {
            delete(&path);
            Err(io_error(&err))
        }
    }
}

/// Gives a written file its finished name: readers see the whole file or none.
pub fn publish(temporary: &Path, finished: &Path) -> Result<()> {
    fs::rename(temporary, finished).map_err(|err| {
        delete(temporary);
        io_error(&err)
    })
}

/// The length and SHA-256 of a file's content, writing it to `to`.
fn copy_hashing(from: &mut dyn Read, to: &mut dyn Write) -> io::Result<(u64, [u8; 32])> {
    let mut hash = Sha256::new();
    let mut length = 0;
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let read = from.read(&mut chunk)?;
        if read == 0 {
            return Ok((length, hash.finalize().into()));
        }
        hash.update(&chunk[..read]);
        to.write_all(&chunk[..read])?;
        length += read as u64;
    }
}

pub fn measure(path: &Path) -> Result<(u64, [u8; 32])> {
    File::open(path)
        .and_then(|mut file| copy_hashing(&mut file, &mut io::sink()))
        .map_err(|e| io_error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::link::format::Entry;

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
}
