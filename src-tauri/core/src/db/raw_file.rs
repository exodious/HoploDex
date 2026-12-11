//! Reading an open database's file, ciphertext and all, through SQLite's own
//! file handle (003 research.md §3, "Reading the open file").
//!
//! On Linux and macOS, closing any file descriptor on a file drops every
//! POSIX lock the process holds on it, SQLite's exclusive lock included.
//! Reading an open database with `std::fs` would therefore release it to
//! another copy of HoploDex the moment the reader closed. SQLite's unix VFS
//! knows this and never closes a descriptor on a locked file, so every read
//! of an open database goes through the descriptor SQLite already holds. On
//! Windows the same path avoids the lock bytes a second handle can't read.

use std::ffi::{CStr, c_int, c_void};
use std::io;
use std::marker::PhantomData;
use std::ptr::NonNull;

use rusqlite::{Connection, ffi};

/// The main database file of an open connection, read at an offset through
/// the connection's own VFS handle. SQLCipher encrypts above the VFS, so the
/// bytes are exactly what is on disk.
pub struct RawFile<'conn> {
    file: NonNull<ffi::sqlite3_file>,
    _conn: PhantomData<&'conn Connection>,
}

impl<'conn> RawFile<'conn> {
    /// The main database file of `conn`, which must not be used from another
    /// thread while this is alive (the session's mutex sees to that).
    pub fn of(conn: &'conn Connection) -> io::Result<Self> {
        Self::of_schema(conn, c"main")
    }

    /// [`of`](Self::of) for the file attached to `conn` as `schema`, which must
    /// stay attached while this is alive.
    pub fn of_schema(conn: &'conn Connection, schema: &CStr) -> io::Result<Self> {
        let mut file: *mut ffi::sqlite3_file = std::ptr::null_mut();
        // SAFETY: `conn.handle()` is a live connection for `'conn`, and
        // SQLITE_FCNTL_FILE_POINTER writes one `sqlite3_file*` to the
        // pointer it is given.
        let rc = unsafe {
            ffi::sqlite3_file_control(
                conn.handle(),
                schema.as_ptr(),
                ffi::SQLITE_FCNTL_FILE_POINTER,
                (&mut file as *mut *mut ffi::sqlite3_file).cast::<c_void>(),
            )
        };
        // SAFETY: a non-null `file` from SQLite points at its open file
        // object, whose `pMethods` is null only while the file is closed.
        // Holding it as `NonNull` keeps the null check in the type, so no
        // later dereference can see the null it started as (code scanning
        // alerts #55, #68).
        let file = NonNull::new(file)
            .filter(|file| rc == ffi::SQLITE_OK && !unsafe { file.as_ref() }.pMethods.is_null())
            .ok_or_else(|| io::Error::other("the database file is not open"))?;
        Ok(Self { file, _conn: PhantomData })
    }

    fn methods(&self) -> &ffi::sqlite3_io_methods {
        // SAFETY: `file` and its `pMethods` were checked non-null in `of`,
        // and SQLite keeps both for as long as the connection holds the file
        // open, which outlives `'conn` (for an attached schema, as long as it
        // stays attached: `of_schema`).
        unsafe { &*self.file.as_ref().pMethods }
    }

    /// The file's length in bytes.
    pub fn size(&self) -> io::Result<u64> {
        let size_of = self.methods().xFileSize.ok_or_else(|| io::Error::other("no xFileSize"))?;
        let mut size: ffi::sqlite3_int64 = 0;
        // SAFETY: `self.file` is the open file these methods belong to.
        let rc = unsafe { size_of(self.file.as_ptr(), &mut size) };
        if rc != ffi::SQLITE_OK {
            return Err(io::Error::other(format!("could not size the database file ({rc})")));
        }
        u64::try_from(size).map_err(io::Error::other)
    }

    /// Fills `buf` from `offset`. The caller keeps `offset + buf.len()`
    /// within [`size`](Self::size): SQLite zero-fills a short read.
    pub fn read_exact_at(&self, buf: &mut [u8], offset: u64) -> io::Result<()> {
        let read = self.methods().xRead.ok_or_else(|| io::Error::other("no xRead"))?;
        let amount = c_int::try_from(buf.len()).map_err(io::Error::other)?;
        let offset = ffi::sqlite3_int64::try_from(offset).map_err(io::Error::other)?;
        // SAFETY: `buf` is valid for `amount` bytes, and `self.file` is the
        // open file these methods belong to.
        let rc =
            unsafe { read(self.file.as_ptr(), buf.as_mut_ptr().cast::<c_void>(), amount, offset) };
        match rc {
            ffi::SQLITE_OK => Ok(()),
            ffi::SQLITE_IOERR_SHORT_READ => {
                Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the database file is shorter"))
            }
            _ => Err(io::Error::other(format!("could not read the database file ({rc})"))),
        }
    }
}
