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
/// on every OS, and a path under an automount map's folder ([`AUTOMOUNT`]).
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

/// Whether `path` is an [`AUTOMOUNT`] folder or below one, either as written
/// once `.` and `..` are taken out, or as the system looks it up, following
/// its links (`/proc/self/root`, `/Volumes/Macintosh HD`) without ever looking
/// inside an [`AUTOMOUNT`] folder. macOS's default volume ignores case, so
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
    let written = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    [written, crate::services::sandbox::absolute(path)].iter().any(|path| looks_up_automount(path))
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
fn looks_up_automount(path: &Path) -> bool {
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
                if is_automount(&at, name) {
                    return true;
                }
                at.push(name);
                if !following {
                    continue;
                }
                match std::fs::symlink_metadata(&at) {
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
            [r"C:\Users\a.hoplodex", "/home/a/a.hoplodex", r"\Users\a", "/??", "/?/a", "a", ""]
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
        for path in ["/home/a/net/a.hoplodex", "/network/a", "/netx/a", "/tmp/net", "/", "net-a"] {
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
