//! Replacing a database file in one step, and recovering a replacement
//! that was interrupted (003 research.md §4; 003 contracts/database-file.md
//! "Replacing the file"). Plain files stand in for databases: the swap never
//! looks inside them.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::services::disk_space;
use hoplodex_lib::services::file_swap::{self, testing};
use tempfile::TempDir;

/// What `lifecycle::open` does around opening the database: finish an
/// interrupted swap first, tidy what is left once the passphrase has opened it.
fn recover(path: &std::path::Path) {
    file_swap::finish_interrupted(path);
    file_swap::remove_leftovers(path);
}

struct Folder {
    dir: TempDir,
}

impl Folder {
    fn new() -> Self {
        Self { dir: TempDir::new().unwrap() }
    }

    fn original(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    fn new_copy(&self) -> PathBuf {
        self.dir.path().join(".Mine.hoplodex.new")
    }

    fn old_copy(&self) -> PathBuf {
        self.dir.path().join(".Mine.hoplodex.old")
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The original and its verified replacement, as a passphrase change or
    /// a restore leaves them just before the swap.
    fn ready(&self) {
        fs::write(self.original(), b"old contents").unwrap();
        fs::write(self.new_copy(), b"new contents").unwrap();
    }
}

#[test]
fn the_temporary_names_sit_beside_the_original() {
    let folder = Folder::new();
    assert_eq!(file_swap::new_path(&folder.original()), folder.new_copy());
    assert_eq!(file_swap::old_path(&folder.original()), folder.old_copy());
}

#[test]
fn replacing_puts_the_new_copy_in_place_and_securely_deletes_the_old_one() {
    let folder = Folder::new();
    folder.ready();

    let replaced = file_swap::replace(&folder.original()).unwrap();

    assert!(replaced.old_removed);
    assert_eq!(fs::read(folder.original()).unwrap(), b"new contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn an_old_copy_that_cannot_be_deleted_is_reported() {
    let folder = Folder::new();
    folder.ready();
    let _stuck = testing::keep_old_copy();

    let replaced = file_swap::replace(&folder.original()).unwrap();

    assert!(!replaced.old_removed);
    assert_eq!(replaced.old_path, folder.old_copy());
    assert_eq!(fs::read(folder.old_copy()).unwrap(), b"old contents");
    assert_eq!(fs::read(folder.original()).unwrap(), b"new contents");
}

#[test]
fn without_hard_links_the_swap_uses_two_renames() {
    let folder = Folder::new();
    folder.ready();
    let _no_links = testing::disable_hard_links();

    let replaced = file_swap::replace(&folder.original()).unwrap();

    assert!(replaced.old_removed);
    assert_eq!(fs::read(folder.original()).unwrap(), b"new contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn recovery_completes_a_swap_stopped_between_the_two_renames() {
    // The original was renamed to .old and the crash came before .new took
    // its place.
    let folder = Folder::new();
    fs::write(folder.old_copy(), b"old contents").unwrap();
    fs::write(folder.new_copy(), b"new contents").unwrap();

    recover(&folder.original());

    assert_eq!(fs::read(folder.original()).unwrap(), b"new contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn recovery_puts_back_an_original_left_only_as_old() {
    let folder = Folder::new();
    fs::write(folder.old_copy(), b"old contents").unwrap();

    recover(&folder.original());

    assert_eq!(fs::read(folder.original()).unwrap(), b"old contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn recovery_undoes_a_swap_stopped_before_its_rename() {
    // Hard link made, rename not yet done: .old is the original under a
    // second name, and must be unlinked, never overwritten.
    let folder = Folder::new();
    folder.ready();
    fs::hard_link(folder.original(), folder.old_copy()).unwrap();

    recover(&folder.original());

    assert_eq!(fs::read(folder.original()).unwrap(), b"old contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn recovery_finishes_deleting_an_old_copy_after_a_completed_swap() {
    let folder = Folder::new();
    fs::write(folder.original(), b"new contents").unwrap();
    fs::write(folder.old_copy(), b"old contents").unwrap();

    recover(&folder.original());

    assert_eq!(fs::read(folder.original()).unwrap(), b"new contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn recovery_removes_a_copy_that_never_got_as_far_as_the_swap() {
    let folder = Folder::new();
    folder.ready();

    recover(&folder.original());

    assert_eq!(fs::read(folder.original()).unwrap(), b"old contents");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

#[test]
fn recovery_with_nothing_to_recover_changes_nothing() {
    let folder = Folder::new();
    fs::write(folder.original(), b"contents").unwrap();

    recover(&folder.original());
    recover(&folder.dir.path().join("Missing.hoplodex"));

    assert_eq!(folder.names(), vec!["Mine.hoplodex"]);
}

fn assert_replace_failed(folder: &Folder, result: Result<file_swap::Replaced, CommandError>) {
    let error = result.unwrap_err();
    assert_eq!(error.code, "REPLACE_FAILED");
    assert_eq!(
        error.details.as_deref().unwrap()["path"],
        folder.original().to_string_lossy().as_ref()
    );
    assert_eq!(fs::read(folder.original()).unwrap(), b"old contents", "the original is unchanged");
    assert_eq!(folder.names(), vec!["Mine.hoplodex"], "the new copy is removed");
}

#[test]
fn a_final_rename_that_keeps_failing_leaves_the_original_and_removes_the_copy() {
    let folder = Folder::new();
    folder.ready();
    let _refused = testing::fail_final_rename(Duration::from_millis(200));

    let started = std::time::Instant::now();
    let result = file_swap::replace(&folder.original());

    assert!(started.elapsed() >= Duration::from_millis(200), "it was retried");
    assert_replace_failed(&folder, result);
}

#[test]
fn a_final_rename_that_keeps_failing_without_hard_links_puts_the_original_back() {
    let folder = Folder::new();
    folder.ready();
    let _no_links = testing::disable_hard_links();
    let _refused = testing::fail_final_rename(Duration::from_millis(50));

    let result = file_swap::replace(&folder.original());

    assert_replace_failed(&folder, result);
}

#[test]
fn the_free_space_check_asks_for_the_file_size_plus_five_percent() {
    let folder = Folder::new();
    let _space = disk_space::testing::fake_available_space(|_| Some(1_000));

    assert_eq!(disk_space::room_for_copy(1_000), 1_050);
    assert_eq!(disk_space::room_for_copy(1_001), 1_052, "rounded up");
    let short = disk_space::check_room_for_copy(1_000, folder.dir.path()).unwrap_err();
    assert_eq!(short.bytes_needed, 1_050);
    assert_eq!(short.bytes_available, 1_000);
    assert_eq!(short.path, folder.dir.path());
    let error = CommandError::from(short);
    assert_eq!(error.code, "INSUFFICIENT_SPACE");
    assert!(disk_space::check_room_for_copy(952, folder.dir.path()).is_ok());
}

#[test]
fn the_real_free_space_is_measured() {
    let folder = Folder::new();
    assert!(disk_space::available_space(folder.dir.path()).unwrap() > 0);
    assert!(disk_space::check_room_for_copy(1, folder.dir.path()).is_ok());
}

/// #420: the file that takes a database's place keeps the permissions the user
/// put on the file itself, its access list included.
#[test]
fn the_file_that_takes_a_databases_place_keeps_its_own_permissions() {
    for case in acl::CASES {
        let folder = Folder::new();
        folder.ready();
        acl::restrict(&folder.original(), case);
        let before = acl::read(&folder.original());
        assert_ne!(acl::read(&folder.new_copy()), before, "{case}: the case changes nothing");

        file_swap::replace(&folder.original()).unwrap();

        assert_eq!(acl::read(&folder.original()), before, "{case}");
        assert_eq!(folder.names(), ["Mine.hoplodex"], "{case}");
    }
}

/// #420: a database without an access list of its own doesn't gain the one its
/// folder gives every new file. (On Windows that list is the file's own.)
#[cfg(unix)]
#[test]
fn a_replaced_file_gains_no_access_list_from_its_folder() {
    let folder = Folder::new();
    fs::write(folder.original(), b"old contents").unwrap();
    let before = acl::read(&folder.original());
    acl::give_new_files_one(folder.dir.path());
    fs::write(folder.new_copy(), b"new contents").unwrap();
    assert_ne!(acl::read(&folder.new_copy()), before, "the folder gives nothing");

    file_swap::replace(&folder.original()).unwrap();

    assert_eq!(acl::read(&folder.original()), before);
}

/// A POSIX access list, in the kernel's form: version 2, then (tag, rights, id).
#[cfg(target_os = "linux")]
mod acl {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    pub const CASES: [&str; 1] = ["a second user may read"];

    /// user::rw-, user:12345:r--, group::---, mask::r--, other::---
    fn list() -> Vec<u8> {
        let mut value = 2u32.to_le_bytes().to_vec();
        let nobody = u32::MAX;
        for (tag, rights, id) in
            [(1u16, 6u16, nobody), (2, 4, 12345), (4, 0, nobody), (16, 4, nobody), (32, 0, nobody)]
        {
            value.extend(tag.to_le_bytes());
            value.extend(rights.to_le_bytes());
            value.extend(id.to_le_bytes());
        }
        value
    }

    fn c(path: &Path) -> CString {
        CString::new(path.as_os_str().as_bytes()).unwrap()
    }

    fn set(path: &Path, name: &CStr) {
        let value = list();
        // SAFETY: NUL-terminated names and the value's own length.
        let set = unsafe {
            libc::setxattr(c(path).as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0)
        };
        assert_eq!(set, 0, "{}", std::io::Error::last_os_error());
    }

    pub fn restrict(path: &Path, _case: &str) {
        set(path, c"system.posix_acl_access");
    }

    pub fn give_new_files_one(folder: &Path) {
        set(folder, c"system.posix_acl_default");
    }

    /// The permission bits and the access list, empty when there is none.
    pub fn read(path: &Path) -> (u32, Vec<u8>) {
        let mut value = vec![0u8; 1024];
        // SAFETY: NUL-terminated names and the buffer's own length.
        let len = unsafe {
            libc::getxattr(
                c(path).as_ptr(),
                c"system.posix_acl_access".as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
            )
        };
        value.truncate(usize::try_from(len).unwrap_or(0));
        (std::fs::metadata(path).unwrap().permissions().mode() & 0o777, value)
    }
}

#[cfg(target_os = "macos")]
mod acl {
    use std::path::Path;
    use std::process::Command;

    pub const CASES: [&str; 1] = ["nobody may read"];

    fn chmod(entry: &str, path: &Path) {
        assert!(Command::new("chmod").args(["+a", entry]).arg(path).status().unwrap().success());
    }

    pub fn restrict(path: &Path, _case: &str) {
        chmod("user:nobody allow read", path);
    }

    pub fn give_new_files_one(folder: &Path) {
        chmod("user:nobody allow read,file_inherit", folder);
    }

    /// The mode and the access list's entries, as `ls -le` prints them.
    pub fn read(path: &Path) -> (String, Vec<String>) {
        let out = Command::new("ls").arg("-le").arg(path).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let mut lines = text.lines();
        // The first ten characters: a trailing `@` marks extended attributes.
        let mode = lines.next().unwrap()[..10].to_owned();
        (mode, lines.map(|line| line.trim().to_owned()).collect())
    }
}

#[cfg(windows)]
mod acl {
    use std::path::Path;
    use std::process::Command;

    pub const CASES: [&str; 2] = ["an entry added", "inheritance cut off"];

    fn icacls(path: &Path, args: &[&str]) -> String {
        let out = Command::new("icacls").arg(path).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    pub fn restrict(path: &Path, case: &str) {
        if case == "inheritance cut off" {
            // The folder's entries become the file's own first, so it stays ours.
            icacls(path, &["/inheritance:d"]);
        }
        // Everyone, read.
        icacls(path, &["/grant", "*S-1-1-0:(R)"]);
    }

    /// The access list's entries, inherited ones marked `(I)`.
    pub fn read(path: &Path) -> Vec<String> {
        let name = path.to_string_lossy().into_owned();
        icacls(path, &[])
            .replace(&name, "")
            .lines()
            .map(|line| line.trim().to_owned())
            .filter(|line| line.contains(":("))
            .collect()
    }
}

/// #420: the group the permission bits speak of comes too, so no other group
/// gets its rights.
#[cfg(unix)]
#[test]
fn a_replaced_file_keeps_its_group() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};

    let folder = Folder::new();
    folder.ready();
    let original = folder.original();
    fs::set_permissions(&original, fs::Permissions::from_mode(0o640)).unwrap();
    let own = fs::metadata(&original).unwrap().gid();
    // Another group of this user's, or any at all for root.
    let mut groups = vec![0; 256];
    // SAFETY: the length is the buffer's.
    let count = unsafe { libc::getgroups(groups.len() as libc::c_int, groups.as_mut_ptr()) };
    groups.truncate(usize::try_from(count).unwrap_or(0));
    groups.push(12345);
    let Some(group) =
        groups.into_iter().find(|&g| g != own && chown(&original, None, Some(g)).is_ok())
    else {
        eprintln!("this user has no second group: nothing to check");
        return;
    };

    file_swap::replace(&original).unwrap();

    let replaced = fs::metadata(&original).unwrap();
    assert_eq!((replaced.gid(), replaced.mode() & 0o777), (group, 0o640));
}
