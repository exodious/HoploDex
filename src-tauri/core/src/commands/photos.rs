use rusqlite::{Connection, OptionalExtension, named_params};
use serde::Serialize;

use crate::commands::CommandError;
use crate::commands::firearms::DeleteResult;
use crate::db::Cached;
use crate::models::database::{PhotoDetails, PhotoSettings, PhotoSize};
use crate::models::photo::{
    MAX_THUMBNAIL_BYTES, Photo, PhotoRef, PhotoSummary, check_shown, decode_picture, display_turn,
    photo_type, turned_png,
};
use crate::models::record::RecordRef;
use crate::models::rules::{MAX_PHOTO_BYTES, MAX_PHOTOS_PER_RECORD, size_label};
use crate::services::attachments::{
    read_attachment_file, require_room, require_size, require_total_room, safe_basename,
};
use crate::services::photo_files::{self, MAX_COPY_BYTES, MAX_COPY_SIDE};
use crate::services::sandbox::{Need, Reach};
use crate::session::{Session, SessionId};

/// What `set_thumbnail_photo` returns (006 contracts/tauri-commands.md "Photos
/// and documents (amended)"): the frontend already holds the record.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailChoice {
    pub thumbnail_photo_id: i64,
}

/// Pure, `Connection`-based business logic — mirrors `commands::firearms::ops`
/// (constitution: no mocks, integration tests call these directly against a
/// real temporary SQLCipher database).
pub mod ops {
    use super::*;
    use std::sync::{Mutex, PoisonError};

    pub fn get_photo(conn: &Connection, id: i64) -> Result<Photo, CommandError> {
        conn.query_row(
            "SELECT * FROM photos WHERE id = :id",
            named_params! { ":id": id },
            Photo::from_row,
        )
        .optional()
        .map_err(|e| CommandError::from_attachment_read(e, "photo"))?
        .ok_or_else(|| CommandError::not_found("No photo was found with that id."))
    }

    /// A photo's original for the web view to show: `ATTACHMENT_TOO_LARGE`
    /// when its header says it has more pixels than
    /// [`MAX_PHOTO_PIXELS`](crate::models::photo::MAX_PHOTO_PIXELS), before any
    /// of it leaves the backend.
    pub fn get_photo_original(conn: &Connection, id: i64) -> Result<Vec<u8>, CommandError> {
        let original = get_photo(conn, id)?.original_bytes;
        check_shown(&original)?;
        Ok(original)
    }

    /// How far [`view_photo`] has come with a photo it has to turn.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ViewStep {
        /// About to wait for [`DECODING`], holding none of the photo.
        Waiting,
        Turning,
        Turned,
    }

    /// What the web view is handed to show photo `photo_id` in session `id`:
    /// [`get_photo_original`], or for a PNG whose rotation tag it would not
    /// apply, a turned copy (issue #449). The stored photo is never changed,
    /// and one that can't be turned is handed out as stored.
    ///
    /// A turn takes [`DECODING`], shared with adding photos, and never holds
    /// the session meanwhile, so a lock, sleep, shutdown or quit never waits
    /// for it; one whose session is closing or gone sends nothing. `on_step`
    /// is told how far a turn has come.
    pub fn view_photo(
        session: &Session,
        id: SessionId,
        photo_id: i64,
        on_step: &dyn Fn(ViewStep),
    ) -> Result<Vec<u8>, CommandError> {
        let read = || session.read(id, |conn| get_photo_original(conn, photo_id));
        let original = read()?;
        if display_turn(&original).is_none() {
            return Ok(original);
        }
        drop(original);
        on_step(ViewStep::Waiting);
        let _one = DECODING.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = || session.current_id() == id && !session.is_closing();
        if !wanted() {
            return Err(CommandError::database_closed());
        }
        // Again: meanwhile the photo may have gone.
        let original = read()?;
        let Some(turn) = display_turn(&original) else { return Ok(original) };
        on_step(ViewStep::Turning);
        let copy = turned_png(&original, turn, &wanted);
        on_step(ViewStep::Turned);
        // The read first: it can wait for the session, and a close may begin meanwhile.
        session.read(id, |_| Ok(()))?;
        if !wanted() {
            return Err(CommandError::database_closed());
        }
        Ok(copy.unwrap_or(original))
    }

    // A photo's name, type, sort order, date and thumbnail come after its original
    // in the row, so a statement that reads one from the row reads the whole
    // original first, about 2 ms a MiB (0011_photo_list_indexes.sql). The
    // statements below read them from `idx_photos_summary` and the owner
    // indexes alone, which `query_plan_test` checks.

    /// One photo's [`PhotoSummary::COLUMNS`] by id. `INDEXED BY`, because the
    /// planner keeps the rowid, which reads the original.
    pub fn summary_by_id_sql() -> String {
        format!(
            "SELECT {} FROM photos INDEXED BY idx_photos_summary WHERE id = :id",
            PhotoSummary::COLUMNS
        )
    }

    /// The summaries of the photos `owner_column` = `:id`, in order: the ids from
    /// the owner's index, then each summary from `idx_photos_summary`.
    pub fn list_sql(owner_column: &str) -> String {
        format!(
            "SELECT {} FROM photos INDEXED BY idx_photos_summary
             WHERE id IN (SELECT id FROM photos WHERE {owner_column} = :id) ORDER BY sort_order",
            PhotoSummary::COLUMNS
        )
    }

    /// The sort order of the next photo of `owner_column` = `:id`.
    pub fn next_sort_order_sql(owner_column: &str) -> String {
        format!("SELECT COALESCE(MAX(sort_order) + 1, 0) FROM photos WHERE {owner_column} = :id")
    }

    /// The photo that becomes the owner's thumbnail when its thumbnail is deleted.
    pub fn next_oldest_sql(owner_column: &str) -> String {
        format!("SELECT id FROM photos WHERE {owner_column} = :id ORDER BY sort_order LIMIT 1")
    }

    /// A photo without its original, which only export and the photo viewer
    /// read.
    pub fn get_photo_summary(conn: &Connection, id: i64) -> Result<PhotoSummary, CommandError> {
        conn.query_row(&summary_by_id_sql(), named_params! { ":id": id }, PhotoSummary::from_row)
            .optional()
            .map_err(CommandError::from_db)?
            .ok_or_else(|| CommandError::not_found("No photo was found with that id."))
    }

    /// A photo's thumbnail; `ATTACHMENT_TOO_LARGE` for one over
    /// [`MAX_THUMBNAIL_BYTES`] or not a BLOB, which [`PhotoSummary::COLUMNS`]
    /// leaves unread.
    pub fn get_photo_thumbnail(conn: &Connection, id: i64) -> Result<Vec<u8>, CommandError> {
        let bytes = get_photo_summary(conn, id)?.thumbnail_bytes;
        let stored_empty = || {
            conn.query_row(
                "SELECT CASE WHEN typeof(thumbnail_bytes) = 'blob' \
                 THEN length(thumbnail_bytes) = 0 ELSE 0 END FROM photos WHERE id = :id",
                named_params! { ":id": id },
                |row| row.get::<_, bool>(0),
            )
            .map_err(CommandError::from_db)
        };
        if bytes.is_empty() && !stored_empty()? {
            return Err(CommandError::attachment_too_large(
                format!(
                    "This photo's thumbnail is too large to show. HoploDex shows one of at most {}.",
                    size_label(MAX_THUMBNAIL_BYTES)
                ),
                MAX_THUMBNAIL_BYTES,
            ));
        }
        Ok(bytes)
    }

    /// Fails with `NOT_FOUND` when the owner's row doesn't exist.
    fn require_owner(conn: &Connection, owner: RecordRef) -> Result<(), CommandError> {
        let exists: bool = conn
            .query_row(
                &format!("SELECT EXISTS (SELECT 1 FROM {} WHERE id = :id)", owner.table()),
                named_params! { ":id": owner.id() },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        if exists { Ok(()) } else { Err(no_owner(owner)) }
    }

    fn no_owner(owner: RecordRef) -> CommandError {
        CommandError::not_found(format!("No {} was found with that id.", owner.noun()))
    }

    /// The owner's `uid`, which unlike its id is never a later record's.
    fn owner_uid(conn: &Connection, owner: RecordRef) -> Result<String, CommandError> {
        conn.query_row(
            &format!("SELECT uid FROM {} WHERE id = :id", owner.table()),
            named_params! { ":id": owner.id() },
            |row| row.get(0),
        )
        .optional()
        .map_err(CommandError::from_db)?
        .ok_or_else(|| no_owner(owner))
    }

    /// The owner's photos without their originals.
    pub fn list_photos(
        conn: &Connection,
        owner: RecordRef,
    ) -> Result<Vec<PhotoSummary>, CommandError> {
        let mut stmt =
            conn.prepare(&list_sql(owner.owner_column())).map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(named_params! { ":id": owner.id() }, PhotoSummary::from_row)
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    /// Every record's photos, in id order, as ids and owners (030 FR-002). The
    /// columns it asks for come before the original in the row, so no photo is
    /// read.
    pub fn list_photo_refs(conn: &Connection) -> Result<Vec<PhotoRef>, CommandError> {
        let mut stmt = conn
            .prepare("SELECT id, firearm_id, accessory_id FROM photos ORDER BY id")
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PhotoRef { id: row.get("id")?, owner: RecordRef::from_owner_row(row)? })
            })
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    /// What [`add_photo`] makes of a picked file: what is stored of it. It
    /// takes no database, so that [`add_photo_in_session`] decodes without
    /// holding the session.
    struct DecodedPhoto {
        filename: String,
        mime_type: &'static str,
        bytes: Vec<u8>,
        thumbnail: Vec<u8>,
    }

    /// The database's answers on how to store a photo, or
    /// `PHOTO_STORAGE_UNDECIDED` while either isn't chosen (040 FR-001).
    pub fn require_photo_answers(
        conn: &Connection,
    ) -> Result<(PhotoSize, PhotoDetails), CommandError> {
        let (settings, has_photos) = conn
            .query_row(
                "SELECT photo_size, photo_details, EXISTS (SELECT 1 FROM photos)
                 FROM collection_settings",
                [],
                |row| Ok((PhotoSettings::from_stored(row.get(0)?, row.get(1)?), row.get(2)?)),
            )
            .map_err(CommandError::from_db)?;
        match (settings.size, settings.details) {
            (Some(size), Some(details)) => Ok((size, details)),
            _ => Err(CommandError::photo_storage_undecided(settings, has_photos)),
        }
    }

    /// The name and type of a picked file. The name comes over IPC, and is only
    /// ever a name: no path in it (issue #68; the export checks again, for rows
    /// made before this).
    fn name_and_type(
        file_bytes: &[u8],
        original_filename: &str,
    ) -> Result<(String, &'static str), CommandError> {
        let filename = safe_basename(original_filename, "photo");
        let mime_type = photo_type(&filename, file_bytes)?;
        Ok((filename, mime_type))
    }

    /// What the answers make of the file (040 FR-009 to FR-020), and its
    /// thumbnail. Everything left out is only ever in memory (040 FR-022).
    fn decode_photo(
        file_bytes: &[u8],
        original_filename: &str,
        (size, details): (PhotoSize, PhotoDetails),
    ) -> Result<DecodedPhoto, CommandError> {
        let (filename, mut mime_type) = name_and_type(file_bytes, original_filename)?;
        // Decoding the file as picked applies the limits to it, before
        // anything walks it.
        let picture = decode_picture(&filename, file_bytes)?;
        let thumbnail = picture.thumbnail()?;
        let still = photo_files::still(file_bytes, details).map_err(|_| {
            CommandError::new(
                "VALIDATION_ERROR",
                format!(
                    "{filename}: HoploDex couldn't remove the details saved inside this photo, \
                     so it wasn't added."
                ),
            )
        })?;
        let mut bytes = still.bytes;
        let over = picture.image.width().max(picture.image.height()) > MAX_COPY_SIDE
            || still.picked_len > MAX_COPY_BYTES;
        if size == PhotoSize::Smaller && over {
            let copy = photo_files::smaller_copy(&bytes, picture, details).map_err(|_| {
                CommandError::new("INTERNAL_ERROR", "Failed to make a smaller copy of the photo.")
            })?;
            if copy.len() < bytes.len() {
                bytes = copy;
                mime_type = "image/jpeg";
            }
        }
        Ok(DecodedPhoto { filename, mime_type, bytes, thumbnail })
    }

    /// The first photo added to a record automatically becomes its
    /// thumbnail (001 FR-008, US4-1; 006 FR-007a). A record
    /// holds at most `MAX_PHOTOS_PER_RECORD` (001 FR-007, amended 2026-10-11).
    pub fn add_photo(
        conn: &Connection,
        owner: RecordRef,
        file_bytes: &[u8],
        original_filename: &str,
    ) -> Result<PhotoSummary, CommandError> {
        admit_photo(conn, owner, file_bytes.len() as u64)?;
        name_and_type(file_bytes, original_filename)?;
        let answers = require_photo_answers(conn)?;
        let photo = decode_photo(file_bytes, original_filename, answers)?;
        insert_photo(conn, owner, photo)
    }

    /// Held through each decode of [`add_photo_in_session`], for a dropped
    /// photo from before its file is read, and through each turn of
    /// [`view_photo`], so that they run one at a time: each may take the whole
    /// decode budget, and several at once would add up, as would the files held
    /// in memory while they wait. A lock never takes it.
    pub static DECODING: Mutex<()> = Mutex::new(());

    /// [`add_photo`] for session `id`, decoding between two holds of the
    /// session, so that a lock, sleep, shutdown or quit never waits for a
    /// decode (code scanning alert
    /// untrusted-images/cwe-835/src-tauri/src/models/photo.rs#generate_thumbnail).
    pub fn add_photo_in_session(
        session: &Session,
        id: SessionId,
        owner: RecordRef,
        file_bytes: &[u8],
        original_filename: &str,
    ) -> Result<PhotoSummary, CommandError> {
        let uid = session.read(id, |conn| owner_uid(conn, owner))?;
        add_photo_to(session, id, owner, &uid, file_bytes, original_filename)
    }

    /// The rest of [`add_photo_in_session`], for the record whose `uid` was
    /// read before anything that takes time.
    fn add_photo_to(
        session: &Session,
        id: SessionId,
        owner: RecordRef,
        uid: &str,
        file_bytes: &[u8],
        original_filename: &str,
    ) -> Result<PhotoSummary, CommandError> {
        let answers = admit(session, id, owner, file_bytes, original_filename)?;
        let photo = {
            let _one = DECODING.lock().unwrap_or_else(PoisonError::into_inner);
            decode_photo(file_bytes, original_filename, answers)?
        };
        store(session, id, owner, uid, file_bytes.len() as u64, photo)
    }

    /// What the database's answers are, once the session says the photo may be
    /// added to the record.
    fn admit(
        session: &Session,
        id: SessionId,
        owner: RecordRef,
        file_bytes: &[u8],
        original_filename: &str,
    ) -> Result<(PhotoSize, PhotoDetails), CommandError> {
        session.read(id, |conn| {
            admit_photo(conn, owner, file_bytes.len() as u64)?;
            name_and_type(file_bytes, original_filename)?;
            require_photo_answers(conn)
        })
    }

    /// The second hold of the session, which stores `photo`.
    fn store(
        session: &Session,
        id: SessionId,
        owner: RecordRef,
        uid: &str,
        size: u64,
        photo: DecodedPhoto,
    ) -> Result<PhotoSummary, CommandError> {
        session.write(id, |conn| {
            // Again: meanwhile the record may have filled up, or gone, and its
            // id been taken by another.
            if owner_uid(conn, owner)? != uid {
                return Err(no_owner(owner));
            }
            admit_photo(conn, owner, size)?;
            insert_photo(conn, owner, photo)
        })
    }

    fn insert_photo(
        conn: &Connection,
        owner: RecordRef,
        photo: DecodedPhoto,
    ) -> Result<PhotoSummary, CommandError> {
        let DecodedPhoto {
            filename: original_filename,
            mime_type,
            bytes,
            thumbnail: thumbnail_bytes,
        } = photo;

        let next_sort_order: i64 = conn
            .query_row(
                &next_sort_order_sql(owner.owner_column()),
                named_params! { ":id": owner.id() },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;

        let (firearm_id, accessory_id) = owner.owner_columns();
        conn.execute(
            "INSERT INTO photos (
                uid, firearm_id, accessory_id, original_bytes, original_filename, mime_type,
                thumbnail_bytes, sort_order, created_at
            ) VALUES (
                :uid, :firearm_id, :accessory_id, :original_bytes, :original_filename, :mime_type,
                :thumbnail_bytes, :sort_order, datetime('now')
            )",
            named_params! {
                // 009 FR-001: the record's identifier, never sent over IPC.
                ":uid": crate::services::record_id::generate(),
                ":firearm_id": firearm_id,
                ":accessory_id": accessory_id,
                ":original_bytes": bytes,
                ":original_filename": original_filename,
                ":mime_type": mime_type,
                ":thumbnail_bytes": thumbnail_bytes,
                ":sort_order": next_sort_order,
            },
        )
        .map_err(CommandError::from_db)?;
        let photo_id = conn.last_insert_rowid();

        let has_thumbnail: bool = conn
            .query_row(
                &format!(
                    "SELECT thumbnail_photo_id IS NOT NULL FROM {} WHERE id = :id",
                    owner.table()
                ),
                named_params! { ":id": owner.id() },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        if !has_thumbnail {
            set_owner_thumbnail(conn, owner, Some(photo_id))?;
        }

        // Not `get_photo`: that reads back the original just written.
        get_photo_summary(conn, photo_id)
    }

    /// Whether `owner` takes one more photo of `size` bytes: it exists, it has
    /// room for another, and the photo is small enough on its own and with the
    /// rest. Checked before any of the photo is read or decoded.
    fn admit_photo(conn: &Connection, owner: RecordRef, size: u64) -> Result<(), CommandError> {
        require_owner(conn, owner)?;
        require_room(conn, owner, "photos", "photos", MAX_PHOTOS_PER_RECORD)?;
        require_size("photo", size, MAX_PHOTO_BYTES)?;
        require_total_room(conn, owner, size)
    }

    fn set_owner_thumbnail(
        conn: &Connection,
        owner: RecordRef,
        photo_id: Option<i64>,
    ) -> Result<(), CommandError> {
        conn.execute(
            &format!("UPDATE {} SET thumbnail_photo_id = :photo_id WHERE id = :id", owner.table()),
            named_params! { ":photo_id": photo_id, ":id": owner.id() },
        )
        .map_err(CommandError::from_db)?;
        Ok(())
    }

    /// `add_photo` for a file dropped onto the main window in session `id`,
    /// which arrives as a path, not as bytes: a path the user didn't drop there
    /// moments ago is refused with a fixed `VALIDATION_ERROR` before reach or
    /// the file is looked at, and a drop is added once (code scanning alert
    /// `paths/cwe-73` on `add_document_from_path`).
    ///
    /// Inside a Flatpak a file that can't be seen and lies outside reach is
    /// refused with `LOCATION_OUT_OF_REACH` before it is read, for the file
    /// chooser and a drop alike (011 FR-007, 011 US1-5).
    pub fn add_dropped_photo(
        session: &Session,
        id: SessionId,
        owner: RecordRef,
        path: &std::path::Path,
        reach: &Reach,
    ) -> Result<PhotoSummary, CommandError> {
        // Before the drop is taken, so that the same drop is added once the
        // question is answered (040 research.md §2).
        if let Err(refused) = session.read(id, |conn| require_photo_answers(conn).map(drop)) {
            if refused.code == "PHOTO_STORAGE_UNDECIDED" {
                session.hold_drops(id);
            }
            return Err(refused);
        }
        let path = session.take_drop(id, path)?;
        let path = reach.check(&path, Need::AttachPhoto)?;
        let uid = session.read(id, |conn| owner_uid(conn, owner))?;
        // Before the file is read, not only before the decode: the add holds
        // the file's bytes from the read to the end, and the commands run on
        // many threads, so adds waiting for the lock would each hold one.
        let _one = DECODING.lock().unwrap_or_else(PoisonError::into_inner);
        let file = read_attachment_file(
            &path,
            |size| session.read(id, |conn| admit_photo(conn, owner, size)),
            |name, head| photo_type(&safe_basename(name, "photo"), head).map(drop),
        )?;
        let answers = admit(session, id, owner, &file.bytes, &file.filename)?;
        let photo = decode_photo(&file.bytes, &file.filename, answers)?;
        store(session, id, owner, &uid, file.bytes.len() as u64, photo)
    }

    /// Makes `photo_id` the owner's thumbnail; a photo of a different owner
    /// is `NOT_FOUND`.
    pub fn set_thumbnail_photo(
        conn: &Connection,
        owner: RecordRef,
        photo_id: i64,
    ) -> Result<ThumbnailChoice, CommandError> {
        let photo = get_photo_summary(conn, photo_id)?;
        if photo.owner != owner {
            return Err(CommandError::not_found(format!(
                "That photo does not belong to this {}.",
                owner.noun()
            )));
        }
        set_owner_thumbnail(conn, owner, Some(photo_id))?;
        Ok(ThumbnailChoice { thumbnail_photo_id: photo_id })
    }

    /// If the deleted photo was the thumbnail, falls back to the
    /// next-oldest remaining photo, or `null` (generic thumbnail) if none
    /// remain (001 contracts/tauri-commands.md's `delete_photo`).
    pub fn delete_photo(
        conn: &Connection,
        photo_id: i64,
        confirmed: bool,
    ) -> Result<DeleteResult, CommandError> {
        if !confirmed {
            return Err(CommandError::new(
                "CONFIRMATION_REQUIRED",
                "Deletion must be explicitly confirmed.",
            ));
        }

        let owner = get_photo_summary(conn, photo_id)?.owner;
        let was_thumbnail: bool = conn
            .cached_row(
                &format!(
                    "SELECT thumbnail_photo_id IS :photo_id FROM {} WHERE id = :id",
                    owner.table()
                ),
                named_params! { ":photo_id": photo_id, ":id": owner.id() },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;

        conn.cached_execute(
            "DELETE FROM photos WHERE id = :photo_id",
            named_params! { ":photo_id": photo_id },
        )
        .map_err(CommandError::from_db)?;

        if was_thumbnail {
            let next_oldest: Option<i64> = conn
                .cached_row(
                    &next_oldest_sql(owner.owner_column()),
                    named_params! { ":id": owner.id() },
                    |row| row.get(0),
                )
                .optional()
                .map_err(CommandError::from_db)?;
            set_owner_thumbnail(conn, owner, next_oldest)?;
        }

        crate::db::reclaim_freed_space(conn);
        Ok(DeleteResult { deleted: true })
    }
}
