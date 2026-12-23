//! `commands::photos`'s Tauri commands. The logic is
//! `hoplodex_core::commands::photos`, re-exported here.

use crate::commands::CommandError;
use crate::commands::firearms::DeleteResult;
use crate::ipc::ScopedSession;
use crate::models::photo::{PhotoRef, PhotoSummary};
use crate::models::record::RecordRef;
use crate::services::sandbox::Reach;
use std::sync::Arc;
use tauri::State;

pub use hoplodex_core::commands::photos::*;

#[tauri::command]
pub async fn list_photos(
    owner: RecordRef,
    session: ScopedSession,
) -> Result<Vec<PhotoSummary>, CommandError> {
    session.read(|conn| ops::list_photos(conn, owner))
}

#[tauri::command]
pub async fn list_photo_refs(session: ScopedSession) -> Result<Vec<PhotoRef>, CommandError> {
    session.read(ops::list_photo_refs)
}

#[tauri::command]
pub async fn add_photo(
    owner: RecordRef,
    file_bytes: Vec<u8>,
    original_filename: String,
    session: ScopedSession,
) -> Result<PhotoSummary, CommandError> {
    // Waiting for the decode lock and the decode itself take a thread for as
    // long as they last, so not an async one: a lock or a quit would wait for
    // it.
    tauri::async_runtime::spawn_blocking(move || {
        ops::add_photo_in_session(
            &session.session,
            session.id,
            owner,
            &file_bytes,
            &original_filename,
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not add the photo: {e}")))?
}

/// Adds a photo dropped onto the window, by the path the drop delivered; only
/// a file the user dropped (`ops::add_dropped_photo`).
#[tauri::command]
pub async fn add_photo_from_path(
    owner: RecordRef,
    path: String,
    session: ScopedSession,
    reach: State<'_, Arc<Reach>>,
) -> Result<PhotoSummary, CommandError> {
    // Not on an async thread, as `add_photo`.
    let reach = Arc::clone(&reach);
    tauri::async_runtime::spawn_blocking(move || {
        ops::add_dropped_photo(
            &session.session,
            session.id,
            owner,
            std::path::Path::new(&path),
            &reach,
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not add the photo: {e}")))?
}

/// Just the small cached thumbnail bytes for one photo — lets browse views
/// (BrowseList/BrowseTiles) render a firearm's designated thumbnail
/// without fetching every photo attached to it. Raw binary IPC, as
/// `get_photo_original`, not a JSON number array of about four bytes a byte.
#[tauri::command]
pub async fn get_photo_thumbnail(
    photo_id: i64,
    session: ScopedSession,
) -> Result<tauri::ipc::Response, CommandError> {
    session.read(|conn| Ok(tauri::ipc::Response::new(ops::get_photo_thumbnail(conn, photo_id)?)))
}

/// The full-resolution original bytes for one photo, returned as a raw
/// binary IPC response (an `ArrayBuffer` in the frontend, not a JSON number
/// array) so multi-megabyte photos transfer quickly — for the record view's
/// photo viewer, where condition details need to be legible. A rotated PNG
/// is turned first (`ops::view_photo`).
#[tauri::command]
pub async fn get_photo_original(
    photo_id: i64,
    session: ScopedSession,
) -> Result<tauri::ipc::Response, CommandError> {
    // Not on an async thread, as `add_photo`: a photo that has to be turned
    // may wait for the decode lock and takes seconds.
    tauri::async_runtime::spawn_blocking(move || {
        ops::view_photo(&session.session, session.id, photo_id, &|_| {})
            .map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not show the photo: {e}")))?
}

#[tauri::command]
pub async fn set_thumbnail_photo(
    owner: RecordRef,
    photo_id: i64,
    session: ScopedSession,
) -> Result<ThumbnailChoice, CommandError> {
    session.write(|conn| ops::set_thumbnail_photo(conn, owner, photo_id))
}

#[tauri::command]
pub async fn delete_photo(
    photo_id: i64,
    confirmed: bool,
    session: ScopedSession,
) -> Result<DeleteResult, CommandError> {
    session.write(|conn| ops::delete_photo(conn, photo_id, confirmed))
}
