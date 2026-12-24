use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, named_params};
use serde::Serialize;

use crate::commands::CommandError;
use crate::commands::firearms::DeleteResult;
use crate::db::Cached;
use crate::models::database::IdlePauseReason;
use crate::models::document_attachment::{DocumentAttachment, DocumentInfo};
use crate::models::document_opening::DocumentOpening;
use crate::models::record::DocumentOwner;
use crate::models::rules::{MAX_DOCUMENT_BYTES, MAX_DOCUMENTS_PER_RECORD};
use crate::services::attachments::{
    read_attachment_file, require_room, require_size, require_total_room, safe_basename,
};
use crate::services::consent::{Consent, ConsentAnswer, ConsentRequest, needs_consent};
use crate::services::document_types::{self, DocumentType, classify, classify_header};
use crate::services::machine_settings::MachineSettings;
use crate::services::sandbox::{Need, Reach};
use crate::services::secure_delete::{secure_delete_dir, secure_delete_file};
use crate::session::{Session, SessionId};

/// Why the OS could not open a copy.
#[derive(Debug)]
pub enum OpenFailure {
    /// The OS has no program for the file's type (`SE_ERR_NOASSOC`,
    /// `open`'s non-zero exit, `xdg-open`'s exit 3 or 4; 007 research.md §18).
    NoApp,
    Other(String),
}

/// Hands a file to the OS's default program for its type: the app's on the
/// platform's own launcher, the E2E build's on a log, the tests' on a fake.
/// What it starts is the other app's, not HoploDex's: it is never waited for
/// past its start, and it outlives HoploDex.
pub trait Opener: Send + Sync {
    /// Whether the OS has a program for files with this extension (no dot,
    /// the type's canonical one), asked before any dialog or copy
    /// (007 research.md §18, amended 2026-10-07). The default is yes: Linux and
    /// macOS learn there is none from `open`'s exit status, and Windows
    /// answers from its file associations, because `ShellExecuteExW` shows
    /// its "How do you want to open this file?" picker rather than failing.
    fn has_app(&self, _extension: &str) -> bool {
        true
    }

    fn open(&self, path: &Path) -> Result<(), OpenFailure>;

    /// Shows `path` in the OS's file manager (013 FR-024).
    fn reveal(&self, _path: &Path) -> Result<(), OpenFailure> {
        Err(OpenFailure::Other("this opener can't show a file".into()))
    }

    /// Hands a web address to the OS's handler for it, the default browser
    /// (#256). Only `project_pages`' fixed addresses come here.
    fn open_url(&self, _url: &str) -> Result<(), OpenFailure> {
        Err(OpenFailure::Other("this opener can't open an address".into()))
    }
}

/// What `open_document` answers: `opened` is false when the user canceled
/// the native confirmation.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct OpenedDocument {
    pub opened: bool,
}

/// Pure, `Connection`-based business logic — mirrors `commands::firearms::ops`
/// (constitution: no mocks, integration tests call these directly against a
/// real temporary SQLCipher database).
pub mod ops {
    use super::*;

    pub fn get_document(conn: &Connection, id: i64) -> Result<DocumentAttachment, CommandError> {
        conn.query_row(
            "SELECT * FROM document_attachments WHERE id = :id",
            named_params! { ":id": id },
            DocumentAttachment::from_row,
        )
        .optional()
        .map_err(|e| CommandError::from_attachment_read(e, "document"))?
        .ok_or_else(|| CommandError::not_found("No document was found with that id."))
    }

    /// `list_documents`' statement for `owner`: only columns that
    /// `idx_document_attachments_*` holds, so no row is read. A row's name,
    /// type and date follow its file, and reading them from the row reads the
    /// whole file first. The table's `CHECK` leaves the other two owner
    /// columns NULL, so they are not read either.
    pub fn list_documents_sql(owner: DocumentOwner) -> String {
        let column = owner.owner_column();
        let [firearm, accessory, policy] = ["firearm_id", "accessory_id", "policy_id"]
            .map(|c| if c == column { c } else { "NULL" });
        format!(
            "SELECT id, {firearm} AS firearm_id, {accessory} AS accessory_id, {policy} AS policy_id,
                    original_filename, mime_type, created_at
             FROM document_attachments WHERE {column} = :id ORDER BY created_at, id"
        )
    }

    /// The owner's documents without their content, which is read only to
    /// preview or reopen one.
    pub fn list_documents(
        conn: &Connection,
        owner: impl Into<DocumentOwner>,
    ) -> Result<Vec<DocumentInfo>, CommandError> {
        let owner = owner.into();
        let mut stmt = conn.prepare(&list_documents_sql(owner)).map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(named_params! { ":id": owner.id() }, DocumentInfo::from_row)
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    /// The document types in table order (007 contracts/tauri-commands.md
    /// `list_document_types`): what the picker's `accept` and the drop
    /// router read, so the frontend keeps no list of its own.
    pub fn list_document_types() -> &'static [DocumentType] {
        document_types::all()
    }

    pub fn add_document(
        conn: &Connection,
        owner: impl Into<DocumentOwner>,
        file_bytes: &[u8],
        original_filename: &str,
    ) -> Result<DocumentAttachment, CommandError> {
        let owner = owner.into();
        // A document over its size is refused before its content is looked at
        // (001 FR-010, amended 2026-11-04).
        require_size("document", file_bytes.len() as u64, MAX_DOCUMENT_BYTES)?;
        // The type recorded is the one the content check finds, whatever the
        // file chooser said (007 FR-016). Nothing is stored on a refusal.
        // Judged as a dropped file is, first by its first bytes.
        classify_header(original_filename, file_bytes)?;
        let document_type = classify(original_filename, file_bytes)?;
        // The name comes over IPC. A name is only ever a name: no path in it
        // (issue #68; the copy for another app uses `safe_stem` as well).
        let original_filename = safe_basename(original_filename, "document");
        admit_document(conn, owner, file_bytes.len() as u64)?;
        let (firearm_id, accessory_id, policy_id) = owner.owner_columns();
        conn.execute(
            "INSERT INTO document_attachments (
                uid, firearm_id, accessory_id, policy_id, file_bytes, original_filename, mime_type,
                created_at
            ) VALUES (
                :uid, :firearm_id, :accessory_id, :policy_id, :file_bytes, :original_filename,
                :mime_type, datetime('now')
            )",
            named_params! {
                // 009 FR-001: the record's identifier, never sent over IPC.
                ":uid": crate::services::record_id::generate(),
                ":firearm_id": firearm_id,
                ":accessory_id": accessory_id,
                ":policy_id": policy_id,
                ":file_bytes": file_bytes,
                ":original_filename": original_filename,
                ":mime_type": document_type.mime_type,
            },
        )
        .map_err(CommandError::from_db)?;

        get_document(conn, conn.last_insert_rowid())
    }

    /// Whether `owner` takes one more document of `size` bytes: it exists, it
    /// has room for another (001 FR-010, amended 2026-10-11), and the document
    /// is small enough on its own and with the rest (amended 2026-11-04).
    fn admit_document(
        conn: &Connection,
        owner: DocumentOwner,
        size: u64,
    ) -> Result<(), CommandError> {
        let exists: bool = conn
            .query_row(
                &format!("SELECT EXISTS (SELECT 1 FROM {} WHERE id = :id)", owner.table()),
                named_params! { ":id": owner.id() },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        if !exists {
            return Err(CommandError::not_found(format!(
                "No {} was found with that id.",
                owner.noun()
            )));
        }
        require_room(conn, owner, "document_attachments", "documents", MAX_DOCUMENTS_PER_RECORD)?;
        require_size("document", size, MAX_DOCUMENT_BYTES)?;
        require_total_room(conn, owner, size)
    }

    /// `add_document` for a file already on disk — a document dropped onto
    /// the window arrives as a path, not as bytes. Its size is judged before
    /// any of it is read and its type from its name and first bytes before the
    /// rest is (001 FR-010, amended 2026-11-04); then it is classified by its
    /// content like any other.
    ///
    /// Inside a Flatpak a file that can't be seen and lies outside reach is
    /// refused with `LOCATION_OUT_OF_REACH` before it is read, for the file
    /// chooser and a drop alike (011 FR-007, 011 US1-5).
    pub fn add_document_from_path(
        conn: &Connection,
        owner: impl Into<DocumentOwner>,
        path: &Path,
        reach: &Reach,
    ) -> Result<DocumentAttachment, CommandError> {
        let owner = owner.into();
        let path = reach.check(path, Need::AttachDocument)?;
        let file = read_attachment_file(
            &path,
            |size| admit_document(conn, owner, size),
            |name, head| classify_header(name, head).map(|_| ()).map_err(Into::into),
        )?;
        add_document(conn, owner, &file.bytes, &file.filename)
    }

    /// [`add_document_from_path`] for a file dropped onto the main window in
    /// session `id`: a path the user didn't drop there moments ago is refused
    /// with a fixed `VALIDATION_ERROR` before reach or the file is looked at,
    /// and a drop attaches once (code scanning alert `paths/cwe-73` on
    /// `add_document_from_path`).
    pub fn add_dropped_document(
        session: &Session,
        id: SessionId,
        owner: impl Into<DocumentOwner>,
        path: &Path,
        reach: &Reach,
    ) -> Result<DocumentAttachment, CommandError> {
        let owner = owner.into();
        let path = session.take_drop(id, path)?;
        session.write(id, |conn| add_document_from_path(conn, owner, &path, reach))
    }

    pub fn delete_document(
        conn: &Connection,
        id: i64,
        confirmed: bool,
    ) -> Result<DeleteResult, CommandError> {
        if !confirmed {
            return Err(CommandError::new(
                "CONFIRMATION_REQUIRED",
                "Deletion must be explicitly confirmed.",
            ));
        }
        let deleted = conn
            .cached_execute(
                "DELETE FROM document_attachments WHERE id = :id",
                named_params! { ":id": id },
            )
            .map_err(CommandError::from_db)?;
        if deleted == 0 {
            return Err(CommandError::not_found("No document was found with that id."));
        }
        // The file name is in the document-names index (007 research.md §19).
        crate::db::reclaim_deleted_record(conn);
        Ok(DeleteResult { deleted: true })
    }

    /// Reopens a document from its record in the OS's default program for
    /// its type, through a temporary copy under `opened_documents_dir`, after
    /// the user's native confirmation (007 FR-008 to FR-012,
    /// contracts/tauri-commands.md "open_document"). The dialog and the opener run
    /// outside the session's lock; the copy is written under it, and only
    /// into the open that asked (007 research.md §18).
    pub fn open_document(
        session: &Session,
        session_id: SessionId,
        machine: &MachineSettings,
        consent: &dyn Consent,
        opener: &dyn Opener,
        opened_documents_dir: &Path,
        id: i64,
    ) -> Result<OpenedDocument, CommandError> {
        log::debug!("opening a document in another app");
        // 1. The document, and the open it was read from.
        let (document, stamp) = session.read_stamped(session_id, |conn| get_document(conn, id))?;
        // 2. Refused by the attach rules before any dialog (007 FR-017).
        let document_type = classify(&document.original_filename, &document.file_bytes)?;
        // 2a. No program for the type: say so before asking or writing anything
        // (007 FR-010, research.md §18).
        if !opener.has_app(document_type.canonical_extension) {
            return Err(no_app_error(document_type, false));
        }
        // 3. Ask, unless this session has already said yes to the setting.
        let setting = machine.document_opening();
        let mut said_yes = false;
        if needs_consent(setting, stamp.external_open_confirmed) {
            crate::commands::preview::ops::hide_pdf_surface(session, session_id);
            let request = ConsentRequest::Document {
                name: document.original_filename.clone(),
                kind: document_type.label.to_owned(),
                first_of_session_with_external: setting == DocumentOpening::External
                    && !stamp.external_open_confirmed,
            };
            let answer = {
                let _paused = IdlePause::new(session);
                consent.ask(request)
            };
            if answer == ConsentAnswer::Cancel {
                return Ok(OpenedDocument { opened: false });
            }
            said_yes = true;
        }
        // 4. The copy, under the lock, into the open that asked.
        let path = session.inspect_mut(session_id, |open| {
            if said_yes {
                open.external_open_confirmed = true;
            }
            write_copy(opened_documents_dir, id, &document, document_type)
        })?;
        // 5. The lock is free: start the other app.
        match opener.open(&path) {
            Ok(()) => Ok(OpenedDocument { opened: true }),
            Err(OpenFailure::NoApp) => {
                delete_copy(&path);
                Err(no_app_error(document_type, true))
            }
            Err(OpenFailure::Other(reason)) => Err(CommandError::new(
                "INTERNAL_ERROR",
                format!("Could not open the document: {reason}"),
            )),
        }
    }

    /// `NO_APP_FOR_DOCUMENT`; the second sentence only when a copy had been
    /// made and was deleted.
    fn no_app_error(document_type: &DocumentType, copy_deleted: bool) -> CommandError {
        let mut message =
            format!("This computer has no app that opens {} documents.", document_type.label);
        if copy_deleted {
            message.push_str(" HoploDex deleted the copy it made.");
        }
        CommandError::new("NO_APP_FOR_DOCUMENT", message)
    }

    /// The native dialog is up: the idle clock waits for it, as it does for
    /// a file chooser (007 research.md §16), and starts again when this is
    /// dropped.
    pub(crate) struct IdlePause<'a>(&'a Session);

    impl<'a> IdlePause<'a> {
        pub(crate) fn new(session: &'a Session) -> Self {
            session.idle().set_paused(
                IdlePauseReason::NativeDialog,
                true,
                session.clock().now().timestamp(),
            );
            Self(session)
        }
    }

    impl Drop for IdlePause<'_> {
        fn drop(&mut self) {
            self.0.idle().set_paused(
                IdlePauseReason::NativeDialog,
                false,
                self.0.clock().now().timestamp(),
            );
        }
    }

    /// Securely deletes a copy `open_document` made and its folder, once the
    /// OS had no program for it.
    fn delete_copy(path: &Path) {
        if let Err(err) = secure_delete_file(path) {
            log::warn!(
                "could not delete the opened-document copy in {}: {err}",
                crate::logging::place(path)
            );
        }
        if let Some(folder) = path.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }

    /// Securely deletes every temporary copy `open_document` left under
    /// `dir` (001 FR-035), returning the files that could not be deleted. Run on
    /// normal exit, and again at every startup as the backstop for crashes,
    /// forced kills, and anything a previous run failed to delete.
    pub fn clear_opened_documents(dir: &Path) -> Vec<PathBuf> {
        secure_delete_dir(dir)
    }
}

/// An E2E build never hands the copy on, which would start a real viewer on
/// the test machine, and no harness can stub the default app everywhere:
/// Windows and macOS look it up in their own registrations, not on `PATH`
/// (#27). It appends the copy's path to `HOPLODEX_E2E_OPENED_LOG` instead,
/// a file in the sandbox, for the specs to check.
#[cfg(feature = "e2e")]
pub struct E2eOpener;

#[cfg(feature = "e2e")]
impl Opener for E2eOpener {
    /// Recorded like an opened copy: nothing to start on the test machine.
    fn reveal(&self, path: &Path) -> Result<(), OpenFailure> {
        self.open(path)
    }

    /// Recorded like an opened copy: no browser starts on the test machine.
    fn open_url(&self, url: &str) -> Result<(), OpenFailure> {
        self.open(Path::new(url))
    }

    fn open(&self, path: &Path) -> Result<(), OpenFailure> {
        use std::io::Write;

        let Some(log) = std::env::var_os("HOPLODEX_E2E_OPENED_LOG") else {
            return Ok(());
        };
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .and_then(|mut file| writeln!(file, "{}", path.display()))
            .map_err(|e| OpenFailure::Other(e.to_string()))
    }
}

// ---------------------------------------------------------------- the copy

/// A failure to write the copy: `what` of it, at `path`. A full disk is
/// `DISK_FULL`, naming `path`.
fn copy_error(what: &str, path: &Path, e: std::io::Error) -> CommandError {
    CommandError::from_io(&e, || {
        CommandError::new("INTERNAL_ERROR", format!("Could not prepare the document: {what}: {e}"))
    })
    .located_at(path)
}

/// Writes (or reuses) the copy of `document` that is handed to the other
/// app: `<root>/<id>/<stem>.<canonical extension>`, private from creation
/// (007 research.md §18, settles #71) and marked as from elsewhere. A copy that
/// is already there with the same length is reused, since documents never
/// change after attaching and Windows can't rewrite a file another program
/// holds open; any other is replaced.
fn write_copy(
    root: &Path,
    id: i64,
    document: &DocumentAttachment,
    document_type: &DocumentType,
) -> Result<PathBuf, CommandError> {
    let folder = root.join(id.to_string());
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent).map_err(|e| copy_error("its folder", parent, e))?;
    }
    private_dir(root)?;
    private_dir(&folder)?;
    protect_folder(&folder).map_err(|e| copy_error("its folder's protection", &folder, e))?;
    let path = folder.join(format!(
        "{}.{}",
        safe_stem(&document.original_filename),
        document_type.canonical_extension
    ));
    let bytes = &document.file_bytes;
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() && meta.len() == bytes.len() as u64 => return Ok(path),
        Ok(meta) if meta.is_dir() => {
            return Err(copy_error(
                "its file",
                &path,
                std::io::Error::other("a folder is in the way"),
            ));
        }
        // A link, or a file of another length: replaced.
        Ok(_) => std::fs::remove_file(&path).map_err(|e| copy_error("its file", &path, e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(copy_error("its file", &path, e)),
    }
    create_private_file(&path, bytes).map_err(|e| copy_error("its file", &path, e))?;
    if let Err(e) = mark_untrusted(&path) {
        // A copy that can't be marked is not handed on.
        let _ = secure_delete_file(&path);
        return Err(copy_error("its mark", &path, e));
    }
    Ok(path)
}

/// Creates `path` (its parent exists) readable by the user alone, or checks
/// that what is there is such a folder. Unix: created `0700` with no window
/// in which it is wider, and an existing one is used only if it is a
/// directory, not a symbolic link, owned by the user.
fn private_dir(path: &Path) -> Result<(), CommandError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => private_dir_existing(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(path) {
                Ok(()) => Ok(()),
                // Made by someone between the check and here: judged like
                // any folder that was already there.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    private_dir_existing(path)
                }
                Err(e) => Err(copy_error("its folder", path, e)),
            }
        }
        Err(e) => Err(copy_error("its folder", path, e)),
    }
}

/// A folder that is already there is used only if it is a directory (not a
/// link) owned by the user.
fn private_dir_existing(path: &Path) -> Result<(), CommandError> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| copy_error("its folder", path, e))?;
    if !meta.is_dir() {
        return Err(copy_error("its folder", path, std::io::Error::other("it is not a folder")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: `geteuid` has no preconditions and cannot fail.
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(copy_error(
                "its folder",
                path,
                std::io::Error::other("it belongs to another user"),
            ));
        }
    }
    Ok(())
}

/// Writes `bytes` to a new file at `path`, `0600` from creation on Unix.
fn create_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Not followed if something put a link there since the check, and
        // no wider than `0600` whatever the umask.
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    // A copy that couldn't be written whole (the disk filled) is not left
    // behind: it was made here, by `create_new`. Overwritten like every
    // other decrypted copy, which needs no new space.
    let written = file.write_all(bytes).and_then(|()| file.flush());
    if written.is_err() {
        drop(file);
        let _ = secure_delete_file(path);
    }
    written
}

/// The copy's file name without its extension: the stored name's last path
/// component with characters that are invalid on any supported OS replaced,
/// its own extension dropped (the canonical one is used, 007 FR-017), nothing
/// hidden, nothing a Windows name can't be.
fn safe_stem(original: &str) -> String {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let last_component = original.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last_component
        .chars()
        .map(|c| if c.is_control() || r#"<>:"|?*"#.contains(c) { '_' } else { c })
        .collect();
    let stem = match cleaned.rsplit_once('.') {
        Some((stem, _)) if !stem.trim_matches('.').is_empty() => stem,
        _ => &cleaned,
    };
    let stem = stem.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem: String = stem.chars().take(100).collect();
    let stem = stem.trim_end_matches(|c: char| c == '.' || c.is_whitespace()).to_owned();
    if stem.is_empty() {
        "document".into()
    } else if RESERVED.contains(&stem.to_ascii_uppercase().as_str()) {
        format!("_{stem}")
    } else {
        stem
    }
}

// Per-OS marks on a copy and its folder. Each OS has its own function, so
// the sessions that finish them each touch one place.

/// Windows (007 T091): gives `folder` a protected DACL granting only the current
/// user (`SetSecurityInfo`), so nothing inherited from a relocated cache
/// folder widens it. Unix folders are `0700` from creation (`private_dir`);
/// macOS has the same.
#[cfg(not(windows))]
fn protect_folder(_folder: &Path) -> std::io::Result<()> {
    Ok(())
}

/// The folder's handle is opened without following a reparse point, and must
/// be a directory; its DACL becomes one ACE, full control for the current
/// user, inherited by the copy written into it, with inheritance from above
/// cut off.
#[cfg(windows)]
fn protect_folder(folder: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        EXPLICIT_ACCESS_W, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW,
        SetSecurityInfo, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        SUB_CONTAINERS_AND_OBJECTS_INHERIT,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ALL_ACCESS, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, READ_CONTROL,
        WRITE_DAC,
    };

    let handle = std::fs::OpenOptions::new()
        .access_mode(READ_CONTROL | WRITE_DAC)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(folder)?;
    // Not a link or junction swapped in since `private_dir` looked.
    if !handle.metadata()?.is_dir() {
        return Err(std::io::Error::other("it is not a folder"));
    }
    let mut user = current_user_sid()?;
    let access = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_ALL_ACCESS,
        grfAccessMode: SET_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: user.as_mut_ptr().cast(),
        },
    };
    let mut acl: *mut ACL = std::ptr::null_mut();
    // SAFETY: one valid entry whose SID outlives the call; `acl` receives a
    // LocalAlloc'd ACL, freed below.
    let made = unsafe { SetEntriesInAclW(1, &access, std::ptr::null(), &mut acl) };
    if made != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(made as i32));
    }
    // SAFETY: the handle is open with WRITE_DAC and `acl` is the valid ACL
    // made above; owner, group and SACL are left as they are.
    let set = unsafe {
        SetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            acl,
            std::ptr::null(),
        )
    };
    // SAFETY: `acl` came from SetEntriesInAclW and is freed once.
    unsafe { LocalFree(acl.cast()) };
    if set != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(set as i32));
    }
    Ok(())
}

/// The SID of the user the process runs as, copied out of its token.
#[cfg(windows)]
fn current_user_sid() -> std::io::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        CopySid, GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo-handle of this process; `token` receives a handle
    // closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let result = (|| {
        let mut needed = 0u32;
        // SAFETY: a size query with no buffer; it fails, setting `needed`.
        unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed) };
        // u64s, so the buffer is aligned for TOKEN_USER.
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
        // SAFETY: `buffer` holds `needed` bytes.
        if unsafe {
            GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), needed, &mut needed)
        } == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: filled with a TOKEN_USER, whose SID points into `buffer`.
        let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        // SAFETY: a valid SID, copied into a buffer of its length.
        let length = unsafe { GetLengthSid(sid) };
        let mut copy = vec![0u8; length as usize];
        if unsafe { CopySid(length, copy.as_mut_ptr().cast(), sid) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(copy)
    })();
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(token) };
    result
}

/// Marks the copy as having come from elsewhere, for the other app and the
/// OS to treat as untrusted (007 research.md §18). An exported document gets
/// the same mark (025 FR-011). Linux has no such mark.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn mark_untrusted(_copy: &Path) -> std::io::Result<()> {
    Ok(())
}

/// macOS (007 T090): adds the `com.apple.quarantine` attribute with `setxattr`
/// through `libc`, in the form a browser gives a download
/// (`flags;hex seconds;agent;event`, the flags Chrome's `0081`, no event in
/// the quarantine database), so the OS and the other app treat the copy as
/// from elsewhere. Not on a link: the copy was just created as a file.
#[cfg(target_os = "macos")]
pub(crate) fn mark_untrusted(copy: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let value = format!("0081;{seconds:08x};HoploDex;");
    let path = CString::new(copy.as_os_str().as_bytes())?;
    // SAFETY: both strings are NUL-terminated and outlive the call, and
    // `value` is valid for its length.
    let result = unsafe {
        libc::setxattr(
            path.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if result == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Windows: a `:Zone.Identifier` stream holding `ZoneId=3` (the Internet
/// zone), what a browser writes on a download, so Office opens the copy in
/// Protected View and SmartScreen applies.
#[cfg(windows)]
pub(crate) fn mark_untrusted(copy: &Path) -> std::io::Result<()> {
    let mut stream = copy.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_name_becomes_a_safe_stem() {
        assert_eq!(safe_stem("receipt.pdf"), "receipt");
        assert_eq!(safe_stem("receipt.Pdf"), "receipt");
        assert_eq!(safe_stem("../../escape:me?.pdf"), "escape_me_");
        assert_eq!(safe_stem("a\\b/c d.tar.gz"), "c d.tar");
        assert_eq!(safe_stem("no extension"), "no extension");
        // Nothing hidden, empty, or a name Windows can't have.
        assert_eq!(safe_stem(".pdf"), "pdf");
        assert_eq!(safe_stem(".."), "document");
        assert_eq!(safe_stem(""), "document");
        assert_eq!(safe_stem("trailing. .pdf"), "trailing");
        assert_eq!(safe_stem("CON.pdf"), "_CON");
        assert_eq!(safe_stem(&format!("{}.pdf", "x".repeat(300))).chars().count(), 100);
    }
}
