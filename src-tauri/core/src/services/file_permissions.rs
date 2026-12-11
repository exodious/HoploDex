//! The permissions a user put on a database file itself, carried to the file
//! that replaces it (#420): the permission bits and the access list on Linux
//! and macOS, the file's DACL on Windows.

use std::io;
use std::path::Path;

/// Gives the file at `to` the permissions of the one at `from`. Both are plain
/// files in one folder. A file system that keeps no access lists is an error.
pub fn carry(from: &Path, to: &Path) -> io::Result<()> {
    platform::carry(from, to)
}

#[cfg(unix)]
mod platform {
    use std::ffi::{CStr, CString};
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
    use std::path::Path;

    pub fn carry(from: &Path, to: &Path) -> io::Result<()> {
        let old = std::fs::metadata(from)?;
        let c = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
        let bits = |mode| std::fs::set_permissions(to, std::fs::Permissions::from_mode(mode));
        // Closed to the group until its rights are known to land as they
        // were: the bits speak of the old file's group, and beside an access
        // list they are its mask, not the group's own rights. A failure below
        // leaves the group with nothing.
        bits(old.mode() & !0o070)?;
        chown(to, None, Some(old.gid()))?;
        match carry_acl(&c(from)?, &c(to)?) {
            Ok(true) => Ok(()),
            Ok(false) => bits(old.mode()),
            // A file system without access lists has none to lose.
            Err(err) if err.raw_os_error() == Some(libc::ENOTSUP) => {
                bits(old.mode())?;
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    /// The POSIX access list, which Linux keeps in one extended attribute.
    /// `true` when the old file has one, which then set the group's bits too.
    #[cfg(target_os = "linux")]
    fn carry_acl(from: &CStr, to: &CStr) -> io::Result<bool> {
        const ACL: &CStr = c"system.posix_acl_access";
        // The most an extended attribute holds (XATTR_SIZE_MAX).
        let mut value = vec![0u8; 65536];
        // SAFETY: both names are NUL-terminated and the length is the buffer's.
        let len = unsafe {
            libc::getxattr(from.as_ptr(), ACL.as_ptr(), value.as_mut_ptr().cast(), value.len())
        };
        if let Ok(len) = usize::try_from(len) {
            // SAFETY: as above, with the length just read into the buffer.
            let set =
                unsafe { libc::setxattr(to.as_ptr(), ACL.as_ptr(), value.as_ptr().cast(), len, 0) };
            return if set == 0 { Ok(true) } else { Err(io::Error::last_os_error()) };
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::ENODATA) {
            return Err(err);
        }
        // None of its own: drop one the folder's default gave the copy.
        // SAFETY: both names are NUL-terminated.
        if unsafe { libc::removexattr(to.as_ptr(), ACL.as_ptr()) } == 0 {
            return Ok(false);
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ENODATA) { Ok(false) } else { Err(err) }
    }

    /// The extended access list. It is declared here since `libc` doesn't bind
    /// `<sys/acl.h>`; the functions are in the system library. Always `false`:
    /// this list leaves the bits to be set.
    #[cfg(target_vendor = "apple")]
    fn carry_acl(from: &CStr, to: &CStr) -> io::Result<bool> {
        use std::ffi::{c_char, c_int, c_void};

        const ACL_TYPE_EXTENDED: c_int = 0x100;
        unsafe extern "C" {
            fn acl_get_file(path: *const c_char, kind: c_int) -> *mut c_void;
            fn acl_set_file(path: *const c_char, kind: c_int, acl: *mut c_void) -> c_int;
            fn acl_init(count: c_int) -> *mut c_void;
            fn acl_free(object: *mut c_void) -> c_int;
        }

        // SAFETY: the name is NUL-terminated.
        let mut acl = unsafe { acl_get_file(from.as_ptr(), ACL_TYPE_EXTENDED) };
        if acl.is_null() {
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::ENOENT) {
                return Err(err);
            }
            // None of its own: an empty one drops what the folder gave the copy.
            // SAFETY: no preconditions; the result is checked.
            acl = unsafe { acl_init(0) };
            if acl.is_null() {
                return Err(io::Error::last_os_error());
            }
        }
        // SAFETY: the name is NUL-terminated and `acl` is a list from the
        // library, not yet freed.
        let set = unsafe { acl_set_file(to.as_ptr(), ACL_TYPE_EXTENDED, acl) };
        let result = if set == 0 { Ok(false) } else { Err(io::Error::last_os_error()) };
        // SAFETY: freed once, and not used again.
        unsafe { acl_free(acl) };
        result
    }
}

#[cfg(windows)]
mod platform {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
        UNPROTECTED_DACL_SECURITY_INFORMATION,
    };

    pub fn carry(from: &Path, to: &Path) -> io::Result<()> {
        let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
        let mut dacl: *mut ACL = null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: a NUL-terminated name and pointers to locals; `descriptor`
        // receives a LocalAlloc'd one that `dacl` points into, freed below.
        let got = unsafe {
            GetNamedSecurityInfoW(
                wide(from).as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut descriptor,
            )
        };
        if got != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(got as i32));
        }
        // SAFETY: `descriptor` and `dacl` are the ones just read, alive until
        // the free that follows.
        let result = unsafe { set(&wide(to), descriptor, dacl) };
        // SAFETY: from GetNamedSecurityInfoW, freed once; `dacl` isn't used again.
        unsafe { LocalFree(descriptor.cast()) };
        result
    }

    /// # Safety
    /// `to` is NUL-terminated, and `dacl` is null or points into `descriptor`.
    unsafe fn set(to: &[u16], descriptor: PSECURITY_DESCRIPTOR, dacl: *mut ACL) -> io::Result<()> {
        // A null DACL grants everyone everything, so it is never copied. A
        // volume without access lists (FAT) gives none.
        if dacl.is_null() {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "it has no access list"));
        }
        let (mut control, mut revision) = (0, 0);
        // SAFETY: a valid descriptor and pointers to locals.
        if unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // Inheritance stays as it was: cut off, or taken from the folder.
        let inheritance = if control & SE_DACL_PROTECTED != 0 {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        // SAFETY: the name and DACL as the caller promises; owner, group and
        // SACL are left as they are.
        let set = unsafe {
            SetNamedSecurityInfoW(
                to.as_ptr().cast_mut(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | inheritance,
                null_mut(),
                null_mut(),
                dacl,
                null(),
            )
        };
        if set == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(set as i32)) }
    }
}
