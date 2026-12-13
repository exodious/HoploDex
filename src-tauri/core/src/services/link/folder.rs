//! The folder copies exchange changes files through (041 FR-012): which names
//! are finished files, and reading a file's header and database.

use std::fs::{self, File};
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

fn read_header(path: &Path) -> std::result::Result<Found, RefusalReason> {
    let damaged = RefusalReason::Damaged;
    let meta = fs::symlink_metadata(path).map_err(|_| damaged)?;
    if !meta.is_file() {
        return Err(damaged);
    }
    let mut file = File::open(path).map_err(|_| damaged)?;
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
    if length > format::HEADER_MAX || length > meta.len().saturating_sub(fixed) {
        return Err(damaged);
    }
    signed.extend(read_exact(&mut file, length as usize).ok_or(damaged)?);
    let signature = read_exact(&mut file, SIGNATURE).ok_or(damaged)?;
    let header = Header::parse(&signed).ok_or(damaged)?;
    let database = match &header.body {
        Body::Changes { database_len, .. } => *database_len,
        Body::Supplement { .. } => 0,
    };
    if meta.len() - fixed - length != database {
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
        modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    })
}

/// Every finished file's header, or why it can't be read.
pub fn scan(folder: &Path) -> Result<Vec<std::result::Result<Found, (String, RefusalReason)>>> {
    Ok(names(folder)?
        .into_iter()
        .filter_map(|name| {
            let (copy, number) = parse_name(&name)?;
            Some(match read_header(&folder.join(&name)) {
                Ok(found) => {
                    let named_truly = found.writer == copy && found.header.number == number;
                    Ok(Found { name, named_truly, ..found })
                }
                Err(why) => Err((name, why)),
            })
        })
        .collect())
}

/// Writes a changes file's database to the new file `to`, checking its hash.
pub fn extract_database(
    found: &Found,
    to: &Path,
) -> Result<std::result::Result<(), RefusalReason>> {
    let Body::Changes { database_hash, .. } = &found.header.body else {
        return Ok(Err(RefusalReason::Damaged));
    };
    let mut from = File::open(&found.path).map_err(|e| io_error(&e))?;
    from.seek(SeekFrom::Start((found.signed.len() + SIGNATURE) as u64))
        .map_err(|e| io_error(&e))?;
    let mut out = crate::services::scratch::create(to).map_err(|e| io_error(&e))?;
    let (_, hash) = copy_hashing(&mut from, &mut out).map_err(|e| io_error(&e))?;
    Ok((hash == *database_hash).then_some(()).ok_or(RefusalReason::Damaged))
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
fn copy_hashing(from: &mut File, to: &mut dyn Write) -> io::Result<(u64, [u8; 32])> {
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
}
