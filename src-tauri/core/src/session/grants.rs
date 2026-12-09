//! What the user handed the app outside the page: the files dropped onto the
//! main window, and the files and folder picked in a chooser Rust opened
//! (code scanning alerts `paths/cwe-73` on `add_document_from_path` and
//! `export_collection`, amended 2026-11-19 to 001 FR-010, FR-018 and FR-019).
//!
//! A command that reads or writes a file the user chose takes it from here,
//! never from a path the page names: a compromised page can then reach only
//! what the user dropped or picked, not any file it can spell. Everything is
//! bound to the [`SessionId`] it arrived in and used once. A drop is
//! short-lived as well, since the page attaches it as it arrives. A lock,
//! close or switch forgets all of it (`Session::forget_open`).

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

use jiff::{SignedDuration, Timestamp};

use super::SessionId;
use crate::commands::CommandError;

/// How long a dropped file stays attachable. The page attaches each drop as
/// it arrives, one file after another, so this only has to outlast a drop of
/// many large files.
pub const DROP_LIFETIME: SignedDuration = SignedDuration::from_mins(2);

/// The most dropped files held at once; the oldest go first. A drop of more
/// is far beyond any record's limits (`MAX_PHOTOS_PER_RECORD`,
/// `MAX_DOCUMENTS_PER_RECORD`).
pub const MAX_DROPS: usize = 256;

/// The most chooser answers held at once; the oldest go first.
pub const MAX_PICKS: usize = 16;

/// What a chooser answer may be used for, so an answer to one question can't
/// answer another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    /// A spreadsheet to import (`choose_import_files`).
    ImportFile,
    /// The folder to export to (`choose_export_folder`).
    ExportFolder,
    /// The folder a new database goes in (`choose_database_folder`).
    DatabaseFolder,
    /// The open database's new backup location (`choose_backup_folder`).
    BackupFolder,
    /// The folder for the one backup before an upgrade
    /// (`choose_upgrade_backup_folder`), held under the waiting database's id.
    UpgradeBackupFolder,
    /// A database file to open (`choose_database_file`), taken by its path,
    /// since the chooser's list shows and opens it by path.
    DatabaseFile,
    /// A backup file to restore records from (`choose_restore_backup_file`,
    /// 031 FR-002), taken by its path as `DatabaseFile` is.
    BackupFile,
    /// A database file to import records from (`choose_import_database_file`,
    /// 032 FR-001), taken by its path as `BackupFile` is.
    ImportDatabase,
}

struct Dropped {
    session: SessionId,
    path: PathBuf,
    at: Timestamp,
}

struct Picked {
    session: SessionId,
    kind: PickKind,
    token: String,
    path: PathBuf,
}

/// The drops and chooser answers not yet used, behind a mutex of their own,
/// so a drop is recorded on the main thread without waiting for the open
/// database's.
#[derive(Default)]
pub struct Grants {
    drops: Vec<Dropped>,
    picks: Vec<Picked>,
}

/// The fixed refusal of a file that didn't arrive as a drop: the same for a
/// file that exists and one that doesn't, so it tells the page nothing.
pub fn not_dropped() -> CommandError {
    CommandError::new(
        "VALIDATION_ERROR",
        "That file wasn't dropped onto HoploDex. Drop it again, or choose it with the button.",
    )
}

/// The fixed refusal of a token that isn't a held chooser answer.
pub fn not_picked() -> CommandError {
    CommandError::new("VALIDATION_ERROR", "Choose it again: that choice is no longer available.")
}

/// Whether `path` names a server or a device rather than a place on this
/// computer's own drives: `\\server\share`, `\\?\`, `\\.\`, the NT
/// namespace's `\??\` and their forward-slash spellings, checked by spelling
/// on every OS, and a path under an automount map's folder ([`AUTOMOUNT`],
/// and the maps that mount by name, [`mounts_by_name`]).
/// Only a location Rust holds (a chooser answer, the recent list, a folder it
/// derived) may take that form; one the page names is refused before anything
/// but this check looks at it, since even a look reaches the server.
pub fn is_server_or_device(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    let mut start = text.chars();
    matches!(
        (start.next(), start.next(), start.next(), start.next()),
        (Some('\\' | '/'), Some('\\' | '/'), ..)
            | (Some('\\' | '/'), Some('?'), Some('?'), Some('\\' | '/'))
    ) || under_automount(path)
}

/// The top-level folders whose entries the system's automounter mounts from
/// the server they name, so looking up `/net/<server>/…` contacts `<server>`:
/// macOS's default map serves `/net` and `/Network`, and Linux's autofs is
/// commonly set up with `/net`.
#[cfg(target_os = "macos")]
const AUTOMOUNT: &[&str] = &["net", "network"];
#[cfg(target_os = "linux")]
const AUTOMOUNT: &[&str] = &["net"];
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const AUTOMOUNT: &[&str] = &[];

/// Whether `path` is an [`AUTOMOUNT`] folder or a map that mounts by name
/// ([`mounts_by_name`]), or below one, either as written once `.` and `..`
/// are taken out, or as the system looks it up, following its links
/// (`/proc/self/root`, `/Volumes/Macintosh HD`) without ever looking inside
/// such a folder. macOS's default volume ignores case, so
/// there a name is compared as it would be.
fn under_automount(path: &Path) -> bool {
    if AUTOMOUNT.is_empty() {
        return false;
    }
    // The system can't look up a path this long (`ENAMETOOLONG`), so no file
    // is there to take, but a name made from it (`Path::parent` drops padding
    // such as `./`) could be: refused without the walk, whose cost stays
    // bounded.
    if path.as_os_str().len() >= PATH_MAX {
        return true;
    }
    let by_name = mounts_by_name(read_mounts_by_name());
    let written = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    [written, crate::services::sandbox::absolute(path)]
        .iter()
        .any(|path| looks_up_automount(path, &by_name))
}

/// An automount map that mounts by name, or a file system that does the same
/// (AFS, a FUSE automounter): where the table says it is, and the device its
/// own folder is on, which tells it whatever spelling reaches it.
#[derive(Debug, PartialEq)]
#[cfg_attr(not(unix), allow(dead_code))]
struct MapByName {
    point: PathBuf,
    dev: u64,
}

/// The automount maps that mount by name, where the name looked up decides
/// what gets mounted or which server is asked, read from the mount table at
/// each check: autofs maps ([`by_name_on_macos`], [`by_name_in_mountinfo`]),
/// AFS (a dynamic root looks a cell up through DNS by its name) and the FUSE
/// automounters in [`FUSE_BY_NAME`]. A fixed mount
/// and a share already mounted stay allowed. Without the table, only
/// [`AUTOMOUNT`] is refused.
fn mounts_by_name(read: std::io::Result<Vec<MapByName>>) -> Vec<MapByName> {
    read.unwrap_or_else(|err| {
        log::warn!(
            "Couldn't read the mount table, so only the usual automount folders are refused: {err}"
        );
        Vec::new()
    })
}

/// Linux: this process's mount table, which reading looks at no mounted folder.
/// Read as bytes, since a mount point needn't be UTF-8.
#[cfg(target_os = "linux")]
fn read_mounts_by_name() -> std::io::Result<Vec<MapByName>> {
    Ok(by_name_in_mountinfo(&std::fs::read("/proc/self/mountinfo")?))
}

/// macOS: the mounted file systems as the system last knew them
/// (`MNT_NOWAIT`, so no file system is asked).
#[cfg(target_os = "macos")]
fn read_mounts_by_name() -> std::io::Result<Vec<MapByName>> {
    let field = |text: &[libc::c_char]| -> Vec<u8> {
        text.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect()
    };
    // SAFETY: a null buffer asks only for the count.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // Room for a few mounted since the count.
    let mut table: Vec<libc::statfs> = Vec::with_capacity(count as usize + 8);
    let size = libc::c_int::try_from(table.capacity() * std::mem::size_of::<libc::statfs>())
        .map_err(std::io::Error::other)?;
    // SAFETY: the buffer holds `capacity` entries, and `size` is their size in bytes.
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), size, libc::MNT_NOWAIT) };
    if filled < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the system filled the first `filled` entries.
    unsafe { table.set_len((filled as usize).min(table.capacity())) };
    Ok(table
        .iter()
        .filter_map(|mount| {
            use std::os::unix::ffi::OsStringExt;
            let point = PathBuf::from(OsString::from_vec(field(&mount.f_mntonname)));
            // SAFETY: `fsid_t` is `repr(C)` around two `i32`s, whose first is
            // the `st_dev` of every file on the mount.
            let [dev, _] = unsafe { std::mem::transmute::<libc::fsid_t, [i32; 2]>(mount.f_fsid) };
            // As `MetadataExt::dev` widens macOS's `i32` `st_dev`.
            let dev = dev as u64;
            by_name_on_macos(&field(&mount.f_fstypename), &field(&mount.f_mntfromname))
                .then_some((point, dev))
        })
        .flat_map(|(point, dev)| {
            // The root's folders are firmlinks into the data volume, where the
            // table lists a map such as `auto_home`.
            let root = point
                .strip_prefix("/System/Volumes/Data")
                .ok()
                .map(|rest| Path::new("/").join(rest));
            let root = root.filter(|root| root != Path::new("/"));
            std::iter::once(point).chain(root).map(move |point| MapByName { point, dev })
        })
        .collect())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn read_mounts_by_name() -> std::io::Result<Vec<MapByName>> {
    Ok(Vec::new())
}

/// The FUSE file systems that mount, or ask a server, by the name looked up
/// (`/mnt/afuse/<host>`, smbnetfs's `/<host>/<share>`), told by their FUSE
/// subtype (Linux's `fuse.<name>`) or, on macOS, by their default source, the
/// program's name, alone or followed by `@` and the device (`afuse@macfuse0`).
/// Every other FUSE mount (the document portal, sshfs, rclone,
/// gocryptfs, Cryptomator) is a fixed place.
const FUSE_BY_NAME: &[&[u8]] = &[b"afuse", b"smbnetfs"];

/// macOS: whether a mount of type `kind` from `from` mounts by name. Its
/// table can't tell an indirect map from a direct one, so every autofs map
/// counts but `-static`, the fstab entries' (`/-  -static` in
/// `/etc/auto_master`); a direct map an administrator adds is refused too,
/// for a page-named path only. All of AFS counts, as on Linux.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn by_name_on_macos(kind: &[u8], from: &[u8]) -> bool {
    (kind == b"autofs" && from != b"map -static")
        || kind == b"afs"
        || ([&b"macfuse"[..], b"osxfuse"].contains(&kind) && {
            let mut parts = from.splitn(2, |b| *b == b'@');
            let program = parts.next().unwrap_or_default();
            let device = parts.next().unwrap_or_default();
            FUSE_BY_NAME.contains(&program) && !device.iter().any(|b| b":/".contains(b))
        })
}

/// Linux: the mounts in `table` (`/proc/self/mountinfo`) that mount by name:
/// the autofs mounts marked `indirect`, such as `/smb` or a wildcard map,
/// every AFS mount (kAFS and OpenAFS are both `afs`, and the table doesn't
/// say whether the client looks cells up by name), and the [`FUSE_BY_NAME`]
/// subtypes. A `direct` map (an `x-systemd.automount` line in fstab included)
/// and an `offset` inside a mounted map are fixed places.
#[cfg(target_os = "linux")]
fn by_name_in_mountinfo(table: &[u8]) -> Vec<MapByName> {
    use std::os::unix::ffi::OsStringExt;
    table
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            // `id parent major:minor root point options [tags…] - type source super-options`
            let mut fields = line.split(|byte| *byte == b' ');
            let dev = std::str::from_utf8(fields.nth(2)?).ok()?;
            let (major, minor) = dev.split_once(':')?;
            let dev = libc::makedev(major.parse().ok()?, minor.parse().ok()?);
            let point = fields.nth(1)?;
            let mut rest = fields.skip_while(|field| *field != b"-").skip(1);
            let (kind, options) = (rest.next()?, rest.nth(1)?);
            let fuse = kind.strip_prefix(b"fuse.");
            ((kind == b"autofs" && options.split(|byte| *byte == b',').any(|o| o == b"indirect"))
                || kind == b"afs"
                || fuse.is_some_and(|subtype| FUSE_BY_NAME.contains(&subtype)))
            .then(|| MapByName { point: PathBuf::from(OsString::from_vec(unescaped(point))), dev })
        })
        .collect()
}

/// A mountinfo field with its `\ooo` escapes (a space is `\040`) undone.
#[cfg(target_os = "linux")]
fn unescaped(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code =
            bytes.get(at + 1..at + 4).filter(|code| code.iter().all(|b| (b'0'..=b'7').contains(b)));
        match code {
            Some(code) if bytes[at] == b'\\' => {
                out.push(code.iter().fold(0u8, |n, digit| n.wrapping_mul(8) + (digit - b'0')));
                at += 4;
            }
            _ => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    out
}

/// The most links one lookup follows before the system gives up (Linux's
/// `ELOOP` limit; macOS stops sooner).
const MAX_LINKS: usize = 40;

/// The longest path, with its ending NUL, the system looks up (`PATH_MAX`,
/// `MAXPATHLEN`).
#[cfg(target_os = "macos")]
const PATH_MAX: usize = 1024;
#[cfg(not(target_os = "macos"))]
const PATH_MAX: usize = 4096;

/// Whether the link `at` is one the system follows to the folder it stands
/// for rather than by its text: another process's `/proc/<pid>/root`, `cwd`
/// or `fd/<n>`, which can sit in a mount namespace of its own. Its text says
/// nothing about where the lookup goes, so the walk can't judge it. Linux's
/// `/proc/self` and `/proc/thread-self` are this process's own.
fn followed_by_folder(at: &Path) -> bool {
    let mut parts = at.components().skip(1);
    let (Some(proc_dir), Some(pid)) = (parts.next(), parts.next()) else { return false };
    proc_dir.as_os_str() == "proc"
        && !matches!(pid.as_os_str().to_str(), Some("self" | "thread-self"))
        && pid.as_os_str() != std::process::id().to_string().as_str()
}

/// Walks absolute `path` one name at a time as the system looks it up: a link
/// is replaced by its target and `..` leaves the folder actually reached. Once
/// a name isn't there (or can't be read), the rest is judged as written.
fn looks_up_automount(path: &Path, by_name: &[MapByName]) -> bool {
    let mut names: Vec<OsString> =
        path.components().rev().map(|part| part.as_os_str().to_owned()).collect();
    let mut at = PathBuf::from("/");
    let mut links = 0;
    let mut following = true;
    while let Some(name) = names.pop() {
        match Path::new(&name).components().next() {
            Some(Component::RootDir) => at = PathBuf::from("/"),
            Some(Component::ParentDir) => {
                at.pop();
            }
            Some(Component::Normal(name)) => {
                if is_automount(&at, name) || mounts_by_name_at(&at, name, by_name) {
                    return true;
                }
                at.push(name);
                if !following {
                    continue;
                }
                match std::fs::symlink_metadata(&at) {
                    // The map's own folder, by whatever spelling the volume
                    // folds to it; looking at it mounts nothing.
                    Ok(found) if on_map_by_name(&found, by_name) => return true,
                    Ok(found) if found.is_symlink() => {
                        if cfg!(target_os = "linux") && followed_by_folder(&at) {
                            return true;
                        }
                        let Ok(target) = std::fs::read_link(&at) else {
                            following = false;
                            continue;
                        };
                        links += 1;
                        if links > MAX_LINKS {
                            return true;
                        }
                        at.pop();
                        names.extend(
                            target.components().rev().map(|part| part.as_os_str().to_owned()),
                        );
                    }
                    Ok(_) => {}
                    Err(_) => following = false,
                }
            }
            _ => {}
        }
    }
    false
}

/// The folders whose [`AUTOMOUNT`] entries the automounter serves: the root,
/// and on macOS the data volume the root's folders are firmlinks into.
#[cfg(target_os = "macos")]
const AUTOMOUNT_IN: &[&str] = &["/", "/System/Volumes/Data"];
#[cfg(not(target_os = "macos"))]
const AUTOMOUNT_IN: &[&str] = &["/"];

/// The root's names macOS's lookup takes as a way to reach other folders
/// (`/.vol/<volume>/<folder id>`, `/.nofollow/…`, `/.resolve/<flags>/…`), so a
/// path through one can land in an [`AUTOMOUNT`] folder whatever it spells.
#[cfg(target_os = "macos")]
const REACHES_ANY: &[&str] = &[".vol", ".nofollow", ".resolve"];
#[cfg(not(target_os = "macos"))]
const REACHES_ANY: &[&str] = &[];

/// Whether `name` in the folder `at` is an [`AUTOMOUNT`] folder, or one of the
/// root's [`REACHES_ANY`] names.
fn is_automount(at: &Path, name: &OsStr) -> bool {
    let name = folded(name);
    (AUTOMOUNT.contains(&name.as_str()) && AUTOMOUNT_IN.iter().any(|folder| is_folder(at, folder)))
        || (REACHES_ANY.contains(&name.as_str()) && is_folder(at, "/"))
}

/// Whether `name` in the folder `at` is one of the maps that mount by name
/// ([`mounts_by_name`]) by its spelling, before anything looks it up. The
/// table lists each place a map is mounted, bind mounts included.
fn mounts_by_name_at(at: &Path, name: &OsStr, by_name: &[MapByName]) -> bool {
    let here = folded(at.join(name).as_os_str());
    by_name.iter().any(|map| folded(map.point.as_os_str()) == here)
}

/// Whether `found` is on one of the maps that mount by name, by its device,
/// for a spelling [`mounts_by_name_at`] doesn't fold as the volume does
/// (`/ſmb` on macOS).
fn on_map_by_name(found: &std::fs::Metadata, by_name: &[MapByName]) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        by_name.iter().any(|map| map.dev == found.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = (found, by_name);
        false
    }
}

/// Whether `at` is `folder`: by its spelling as the volume compares names, or,
/// where both can be read, by being the same folder, so a spelling the volume
/// folds that `to_lowercase` doesn't (`/ſystem`) or a bind mount of `/` is told
/// too. Reading `at` looks at nothing inside an [`AUTOMOUNT`] folder, since
/// the walk refuses before it steps into one.
fn is_folder(at: &Path, folder: &str) -> bool {
    if folded(at.as_os_str()) == folded(OsStr::new(folder)) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(at), Ok(folder)) = (std::fs::metadata(at), std::fs::metadata(folder)) {
            return at.dev() == folder.dev() && at.ino() == folder.ino();
        }
    }
    false
}

/// `text` as macOS's default volume compares names, ignoring case; as it is
/// elsewhere.
fn folded(text: &OsStr) -> String {
    let text = text.to_string_lossy();
    if cfg!(target_os = "macos") { text.to_lowercase() } else { text.into_owned() }
}

/// The fixed refusal of a server or device path the page named.
pub fn not_a_local_path() -> CommandError {
    CommandError::new(
        "VALIDATION_ERROR",
        "HoploDex takes a network or device location only when you choose it. Choose it again.",
    )
}

impl Grants {
    /// Records the files of one drop for `session`, which is the open one.
    pub fn record_drop(&mut self, session: SessionId, paths: Vec<PathBuf>, now: Timestamp) {
        self.forget_stale(now);
        self.drops.extend(paths.into_iter().map(|path| Dropped { session, path, at: now }));
        let over = self.drops.len().saturating_sub(MAX_DROPS);
        self.drops.drain(..over);
    }

    /// Takes one drop of `path` in `session`, if one is held and still fresh.
    pub fn take_drop(
        &mut self,
        session: SessionId,
        path: &Path,
        now: Timestamp,
    ) -> Result<PathBuf, CommandError> {
        self.forget_stale(now);
        let found = self.drops.iter().position(|d| d.session == session && d.path == path);
        found.map(|at| self.drops.remove(at).path).ok_or_else(not_dropped)
    }

    /// Holds a chooser answer for `session` under a new token.
    pub fn hold_pick(
        &mut self,
        session: SessionId,
        kind: PickKind,
        path: PathBuf,
        token: String,
    ) -> String {
        self.picks.push(Picked { session, kind, token: token.clone(), path });
        let over = self.picks.len().saturating_sub(MAX_PICKS);
        self.picks.drain(..over);
        token
    }

    /// Takes the answer held under `token` for `session` and `kind`.
    pub fn take_pick(
        &mut self,
        session: SessionId,
        kind: PickKind,
        token: &str,
    ) -> Result<PathBuf, CommandError> {
        let found = self
            .picks
            .iter()
            .position(|p| p.session == session && p.kind == kind && p.token == token);
        found.map(|at| self.picks.remove(at).path).ok_or_else(not_picked)
    }

    /// Takes the answer for `session` and `kind` whose path is `path`, and
    /// returns its token.
    pub fn take_pick_at(
        &mut self,
        session: SessionId,
        kind: PickKind,
        path: &Path,
    ) -> Result<String, CommandError> {
        let found = self
            .picks
            .iter()
            .position(|p| p.session == session && p.kind == kind && p.path == path);
        found.map(|at| self.picks.remove(at).token).ok_or_else(not_picked)
    }

    /// Forgets everything: the session ended.
    pub fn clear(&mut self) {
        self.drops.clear();
        self.picks.clear();
    }

    /// Forgets the drops past their lifetime. Another session's are left to
    /// [`clear`](Self::clear), so a late call from an ended session can't
    /// forget the open one's.
    fn forget_stale(&mut self, now: Timestamp) {
        // A clock set back counts as stale too.
        self.drops.retain(|d| d.at <= now && now - d.at <= DROP_LIFETIME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> SessionId {
        SessionId::from_request(n).unwrap()
    }

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + seconds).unwrap()
    }

    #[test]
    fn a_drop_is_taken_once_in_its_own_session() {
        let mut grants = Grants::default();
        grants.record_drop(id(1), vec!["/a/x.pdf".into(), "/a/y.png".into()], at(0));
        assert!(grants.take_drop(id(2), Path::new("/a/x.pdf"), at(1)).is_err());
        assert_eq!(
            grants.take_drop(id(1), Path::new("/a/x.pdf"), at(1)).unwrap(),
            Path::new("/a/x.pdf")
        );
        assert!(grants.take_drop(id(1), Path::new("/a/x.pdf"), at(1)).is_err());
        assert!(grants.take_drop(id(1), Path::new("/a/other.pdf"), at(1)).is_err());
    }

    #[test]
    fn a_drop_goes_stale() {
        let mut grants = Grants::default();
        grants.record_drop(id(1), vec!["/a/x.pdf".into(), "/a/y.pdf".into()], at(0));
        let limit = DROP_LIFETIME.as_secs();
        assert!(grants.take_drop(id(1), Path::new("/a/x.pdf"), at(limit)).is_ok());
        assert!(grants.take_drop(id(1), Path::new("/a/y.pdf"), at(limit + 1)).is_err());
        // A clock set back is no way to keep one.
        grants.record_drop(id(1), vec!["/a/z.pdf".into()], at(100));
        assert!(grants.take_drop(id(1), Path::new("/a/z.pdf"), at(99)).is_err());
    }

    #[test]
    fn the_same_file_dropped_twice_is_taken_twice() {
        let mut grants = Grants::default();
        grants.record_drop(id(1), vec!["/a/x.pdf".into()], at(0));
        grants.record_drop(id(1), vec!["/a/x.pdf".into()], at(1));
        assert!(grants.take_drop(id(1), Path::new("/a/x.pdf"), at(2)).is_ok());
        assert!(grants.take_drop(id(1), Path::new("/a/x.pdf"), at(2)).is_ok());
        assert!(grants.take_drop(id(1), Path::new("/a/x.pdf"), at(2)).is_err());
    }

    #[test]
    fn drops_are_bounded_and_the_oldest_go() {
        let mut grants = Grants::default();
        let paths = (0..=MAX_DROPS).map(|n| PathBuf::from(format!("/a/{n}.pdf"))).collect();
        grants.record_drop(id(1), paths, at(0));
        assert!(grants.take_drop(id(1), Path::new("/a/0.pdf"), at(0)).is_err());
        assert!(
            grants.take_drop(id(1), &PathBuf::from(format!("/a/{MAX_DROPS}.pdf")), at(0)).is_ok()
        );
    }

    #[test]
    fn a_pick_answers_only_its_own_question_once() {
        let mut grants = Grants::default();
        let token = grants.hold_pick(id(1), PickKind::ExportFolder, "/out".into(), "t1".into());
        assert!(grants.take_pick(id(1), PickKind::ImportFile, &token).is_err());
        assert!(grants.take_pick(id(2), PickKind::ExportFolder, &token).is_err());
        assert!(grants.take_pick(id(1), PickKind::ExportFolder, "t2").is_err());
        assert_eq!(
            grants.take_pick(id(1), PickKind::ExportFolder, &token).unwrap(),
            Path::new("/out")
        );
        assert!(grants.take_pick(id(1), PickKind::ExportFolder, &token).is_err());
    }

    #[test]
    fn a_pick_is_taken_by_its_path_once() {
        let mut grants = Grants::default();
        grants.hold_pick(id(1), PickKind::DatabaseFile, "/d/a.hoplodex".into(), "t1".into());
        assert!(
            grants.take_pick_at(id(1), PickKind::DatabaseFile, Path::new("/d/b.hoplodex")).is_err()
        );
        assert!(
            grants.take_pick_at(id(2), PickKind::DatabaseFile, Path::new("/d/a.hoplodex")).is_err()
        );
        assert!(
            grants.take_pick_at(id(1), PickKind::ExportFolder, Path::new("/d/a.hoplodex")).is_err()
        );
        assert!(
            grants.take_pick_at(id(1), PickKind::DatabaseFile, Path::new("/d/a.hoplodex")).is_ok()
        );
        assert!(
            grants.take_pick_at(id(1), PickKind::DatabaseFile, Path::new("/d/a.hoplodex")).is_err()
        );
    }

    #[test]
    fn server_and_device_paths_are_told_by_their_spelling() {
        for path in [
            r"\\server\share\a.hoplodex",
            r"\\?\C:\a.hoplodex",
            r"\\?\UNC\server\share",
            r"\\.\PhysicalDrive0",
            "//server/share/a.hoplodex",
            r"/\server\share",
            r"\??\UNC\server\share\a.hoplodex",
            r"\??\PhysicalDrive0",
            "/??/UNC/server/share/a.hoplodex",
        ] {
            assert!(is_server_or_device(Path::new(path)), "{path}");
        }
        for path in
            [r"C:\Users\a.hoplodex", "/usr/a/a.hoplodex", r"\Users\a", "/??", "/?/a", "a", ""]
        {
            assert!(!is_server_or_device(Path::new(path)), "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn paths_under_an_automount_folder_are_told_on_their_os() {
        let automounted: &[&str] = if cfg!(target_os = "macos") {
            &[
                "/net/server/a.hoplodex",
                "/Network/Servers/server/a",
                "/NET/server",
                "/Net",
                "/Networ\u{212A}/x",
                "/System/Volumes/Data/net/x",
                "/System/Volumes/Data/Network/x",
                "/system/volumes/data/NET",
                "/.vol/16777220/2/net/x",
                "/.VOL/1/2",
                "/.nofollow/net/x",
                "/.resolve/1/net/x",
            ]
        } else if cfg!(target_os = "linux") {
            &["/net/server/a.hoplodex"]
        } else {
            &[]
        };
        let respellings = |path: &str| {
            let rest = path.trim_start_matches('/');
            [
                path.to_owned(),
                format!("{path}/"),
                format!("//{rest}"),
                format!("/./{rest}"),
                format!("/{rest}/../{rest}"),
                format!("/tmp/../{rest}"),
                format!("/../{rest}"),
            ]
        };
        for path in automounted {
            for path in respellings(path) {
                assert!(is_server_or_device(Path::new(&path)), "{path}");
            }
        }
        // `/` as the working folder, as an app started from the desktop has.
        let here = std::env::current_dir().unwrap();
        let relative = here.components().skip(1).map(|_| "..").collect::<Vec<_>>().join("/");
        if let Some(first) = automounted.first() {
            assert!(is_server_or_device(&Path::new(&relative).join(first.trim_start_matches('/'))));
        }
        for path in ["/usr/a/net/a.hoplodex", "/network/a", "/netx/a", "/tmp/net", "/", "net-a"] {
            let told = cfg!(target_os = "macos") && path == "/network/a";
            assert_eq!(is_server_or_device(Path::new(path)), told, "{path}");
        }
        if cfg!(target_os = "linux") {
            assert!(!is_server_or_device(Path::new("/Network/Servers/a")));
            assert!(!is_server_or_device(Path::new("/NET/a")));
            assert!(!is_server_or_device(Path::new("/System/Volumes/Data/net/x")));
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_path_too_long_to_look_up_is_refused_at_once() {
        let long = format!("/tmp/{}", "net/".repeat(1_000_000));
        let started = std::time::Instant::now();
        assert!(is_server_or_device(Path::new(&long)));
        let padded = format!("/net/server/{}a.hoplodex", "./".repeat(PATH_MAX));
        assert!(is_server_or_device(Path::new(&padded)));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        // `ENAMETOOLONG`: the system looks up none of it.
        let too_long = if cfg!(target_os = "macos") { 63 } else { 36 };
        assert_eq!(std::fs::metadata(&long).unwrap_err().raw_os_error(), Some(too_long));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn links_into_an_automount_folder_are_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().canonicalize().unwrap();
        let link = |name: &str, target: &str| symlink(target, real.join(name)).unwrap();
        link("direct", "/net/server/x");
        link("first", "second");
        link("second", "/net");
        let up = real.components().skip(1).map(|_| "..").collect::<Vec<_>>().join("/");
        link("relative", &format!("{up}/net/server"));
        link("loop", "loop");
        std::fs::create_dir(real.join("folder")).unwrap();
        link("local", "folder");
        link("local_up", &format!("{up}/tmp"));
        link("usr", "/usr");
        for path in ["direct", "direct/a.hoplodex", "first/server/a", "relative/a", "loop/a"] {
            assert!(is_server_or_device(&real.join(path)), "{path}");
        }
        // A link's `..` leaves the folder the link reached, as the system's does.
        assert!(is_server_or_device(&real.join("usr/../net/server/a")));
        for path in ["local/a.hoplodex", "local_up/a", "folder/../local/a", "missing/../net/a"] {
            assert!(!is_server_or_device(&real.join(path)), "{path}");
        }
        // The volume folds `ſ` to `s` where it is case-insensitive, so this
        // reaches the data volume's folder only there.
        if cfg!(target_os = "macos") && std::fs::metadata("/\u{17F}ystem/Volumes/Data").is_ok() {
            assert!(is_server_or_device(Path::new("/\u{17F}ystem/Volumes/Data/net/x")));
            assert!(is_server_or_device(Path::new("/\u{17F}ystem/Volumes/Data/Network/x")));
        }
        if cfg!(target_os = "linux") {
            assert!(is_server_or_device(Path::new("/proc/self/root/net/server/a.hoplodex")));
            assert!(is_server_or_device(Path::new("/proc/self/root/proc/self/root/net")));
            assert!(!is_server_or_device(Path::new("/proc/self/root/tmp/a.hoplodex")));
            let own = format!("/proc/{}/root/tmp/a.hoplodex", std::process::id());
            assert!(!is_server_or_device(Path::new(&own)));
            // Another process's root may be another mount namespace's.
            assert!(is_server_or_device(Path::new("/proc/1/root/tmp/a.hoplodex")));
            assert!(is_server_or_device(Path::new("/proc/1/cwd/net/x")));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_maps_that_mount_by_name_are_read_from_the_mount_table() {
        let table = [
            "22 1 0:21 / /proc rw,nosuid,nodev,noexec,relatime shared:5 - proc proc rw",
            // An indirect map, such as auto.smb's: the name looked up is the host.
            "45 1 0:40 / /smb rw,relatime shared:30 - autofs /etc/auto.smb rw,fd=7,pgrp=900,timeout=300,minproto=5,maxproto=5,indirect,pipe_ino=23456",
            r"46 1 0:41 / /mnt/a\040wildcard\134map rw,relatime shared:31 master:2 - autofs /etc/auto.wild rw,fd=13,pgrp=900,timeout=300,minproto=5,maxproto=5,indirect",
            // An `x-systemd.automount` fstab line, and a direct map.
            "47 1 0:42 / /srv/media rw,relatime shared:32 - autofs systemd-1 rw,fd=50,pgrp=1,timeout=0,minproto=5,maxproto=5,direct,pipe_ino=12345",
            "48 1 0:43 / /mnt/direct rw,relatime - autofs /etc/auto.direct rw,fd=19,pgrp=900,timeout=300,minproto=5,maxproto=5,direct",
            // A plain NFS fstab mount, one mounted on the systemd trigger, and a
            // multi-mount's offset inside an indirect map.
            "49 1 0:44 / /mnt/nfs rw,relatime shared:34 - nfs4 server:/export rw,vers=4.2",
            "50 47 0:45 / /srv/media rw,relatime shared:35 - nfs4 server:/media rw,vers=4.2",
            "51 45 0:46 / /smb/host/share rw,relatime - autofs /etc/auto.smb rw,fd=7,pgrp=900,offset",
            // AFS: kAFS's dynamic root and a volume mounted in it, and OpenAFS.
            "52 1 0:50 / /afs rw,relatime shared:40 - afs none rw,dyn",
            "53 52 0:51 / /afs/example.org rw,relatime - afs %example.org:root.cell. rw",
            "54 1 0:52 / /mnt/openafs rw,relatime - afs AFS rw",
            // FUSE automounters, told by their subtype.
            "55 1 0:53 / /mnt/afuse rw,nosuid,nodev,relatime - fuse.afuse afuse rw,user_id=1000,group_id=1000",
            "56 1 0:54 / /mnt/smbnet rw,nosuid,nodev,relatime - fuse.smbnetfs smbnetfs rw,user_id=1000,group_id=1000",
            // Ordinary FUSE mounts: the document portal, sshfs, rclone,
            // gocryptfs, Cryptomator, and one with no subtype.
            "57 30 0:55 / /run/user/1000/doc rw,nosuid,nodev,relatime shared:331 - fuse.portal portal rw,user_id=1000,group_id=1000",
            "58 1 0:56 / /mnt/ssh rw,nosuid,nodev,relatime - fuse.sshfs user@host:/data rw,user_id=1000,group_id=1000",
            "59 1 0:57 / /mnt/rclone rw,nosuid,nodev,relatime - fuse.rclone remote: rw,user_id=1000,group_id=1000",
            "60 1 0:58 / /mnt/vault rw,nosuid,nodev,relatime - fuse.gocryptfs /home/u/cipher rw,user_id=1000,group_id=1000",
            "61 1 0:59 / /mnt/crypto rw,nosuid,nodev,relatime - fuse.cryptomator vault rw,user_id=1000,group_id=1000",
            "62 1 0:60 / /mnt/plain rw,nosuid,nodev,relatime - fuse afuse rw,user_id=1000,group_id=1000",
            "garbage",
            "",
        ]
        .join("\n");
        let map =
            |point: &str, minor| MapByName { point: point.into(), dev: libc::makedev(0, minor) };
        let found = [
            map("/smb", 40),
            map("/mnt/a wildcard\\map", 41),
            map("/afs", 50),
            map("/afs/example.org", 51),
            map("/mnt/openafs", 52),
            map("/mnt/afuse", 53),
            map("/mnt/smbnet", 54),
        ];
        assert_eq!(by_name_in_mountinfo(table.as_bytes()), found);
        // A mount point that isn't UTF-8, elsewhere or a map's own, loses nothing.
        let mut odd = b"60 1 0:47 / /mnt/caf\xe9 rw - ext4 /dev/sdb1 rw\n".to_vec();
        odd.extend_from_slice(table.as_bytes());
        odd.extend_from_slice(b"\n61 1 0:48 / /m\xff rw - autofs auto.x rw,indirect");
        let read = by_name_in_mountinfo(&odd);
        assert_eq!(read[..found.len()], found);
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(read[found.len()].point.as_os_str().as_bytes(), b"/m\xff");
        let unreadable = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(mounts_by_name(Err(unreadable)).is_empty());
    }

    #[test]
    fn on_macos_every_autofs_map_but_the_fstab_entries_afs_and_fuse_automounters_mount_by_name() {
        for from in ["map auto_home", "map -hosts", "map -fstab", "map auto_smb", "map auto_direct"]
        {
            assert!(by_name_on_macos(b"autofs", from.as_bytes()), "{from}");
        }
        assert!(!by_name_on_macos(b"autofs", b"map -static"));
        assert!(!by_name_on_macos(b"nfs", b"server:/export"));
        assert!(!by_name_on_macos(b"smbfs", b"//user@server/share"));
        assert!(by_name_on_macos(b"afs", b"AFS"));
        for kind in [&b"macfuse"[..], b"osxfuse"] {
            assert!(by_name_on_macos(kind, b"afuse"));
            assert!(by_name_on_macos(kind, b"smbnetfs"));
            assert!(by_name_on_macos(kind, b"afuse@macfuse0"));
            assert!(by_name_on_macos(kind, b"smbnetfs@osxfuse1"));
            for from in [
                &b"user@host:/data"[..],
                b"afuse@host:/data",
                b"rclone",
                b"rclone@macfuse0",
                b"gocryptfs",
                b"Cryptomator",
            ] {
                assert!(!by_name_on_macos(kind, from));
            }
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn paths_under_a_map_that_mounts_by_name_are_refused() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().canonicalize().unwrap();
        // A device no file is on, so only the spelling tells it.
        let by_name = [MapByName { point: real.join("auto"), dev: u64::MAX }];
        std::fs::create_dir(real.join("auto")).unwrap();
        std::fs::create_dir(real.join("fixed")).unwrap();
        symlink(real.join("auto/host"), real.join("into")).unwrap();
        symlink("fixed", real.join("local")).unwrap();
        let refused = |path: &str| looks_up_automount(&real.join(path), &by_name);
        for path in ["auto", "auto/host/a.hoplodex", "fixed/../auto/host", "into/a.hoplodex"] {
            assert!(refused(path), "{path}");
        }
        for path in ["fixed/a.hoplodex", "local/a.hoplodex", "autox/a", "fixed/auto/a"] {
            assert!(!refused(path), "{path}");
        }
        // Without the table, `/net` is still refused and nothing else is.
        assert!(looks_up_automount(Path::new("/net/server/a"), &[]));
        assert!(!looks_up_automount(&real.join("auto/host"), &[]));
        // The table itself can be read on this OS.
        assert!(read_mounts_by_name().is_ok());
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_map_is_told_by_its_device_whatever_the_spelling() {
        use std::os::unix::fs::MetadataExt;
        // A folder with a device of its own stands in for a map's.
        let own = if cfg!(target_os = "linux") { "/proc" } else { "/dev" };
        let dev = std::fs::metadata(own).unwrap().dev();
        let by_name = [MapByName { point: "/spelled/otherwise".into(), dev }];
        assert!(looks_up_automount(&Path::new(own).join("x"), &by_name));
        // `/usr`, not `/tmp`: macOS's `/tmp` is a link, so `/tmp/..` is `/private`.
        assert!(looks_up_automount(&Path::new("/usr/..").join(&own[1..]), &by_name));
        assert!(!looks_up_automount(Path::new("/tmp/a.hoplodex"), &by_name));
        // Each map the table lists is told by the device its folder shows.
        for map in read_mounts_by_name().unwrap() {
            if let Ok(found) = std::fs::metadata(&map.point) {
                assert_eq!(found.dev(), map.dev, "{}", map.point.display());
            }
        }
    }

    #[test]
    fn picks_are_bounded_and_go_when_the_session_ends() {
        let mut grants = Grants::default();
        for n in 0..=MAX_PICKS {
            grants.hold_pick(id(1), PickKind::ImportFile, "/f.csv".into(), format!("t{n}"));
        }
        assert!(grants.take_pick(id(1), PickKind::ImportFile, "t0").is_err());
        assert!(grants.take_pick(id(1), PickKind::ImportFile, "t1").is_ok());
        assert!(grants.take_pick(id(2), PickKind::ImportFile, "t2").is_err());
        grants.clear();
        assert!(grants.take_pick(id(1), PickKind::ImportFile, "t2").is_err());
    }
}
