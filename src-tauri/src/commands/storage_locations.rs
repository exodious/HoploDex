//! `commands::storage_locations`'s Tauri commands. The logic is
//! `hoplodex_core::commands::storage_locations`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::models::storage_location::{StorageLocation, StorageLocationInput};

pub use hoplodex_core::commands::storage_locations::*;

#[tauri::command]
pub async fn list_storage_locations(
    session: ScopedSession,
) -> Result<ListStorageLocationsOutput, CommandError> {
    session.read(ops::list_storage_locations)
}

#[tauri::command]
pub async fn create_storage_location(
    input: StorageLocationInput,
    session: ScopedSession,
) -> Result<StorageLocation, CommandError> {
    session.write(|conn| ops::create_storage_location(conn, &input))
}

#[tauri::command]
pub async fn update_storage_location(
    id: i64,
    input: StorageLocationInput,
    session: ScopedSession,
) -> Result<StorageLocation, CommandError> {
    session.write(|conn| ops::update_storage_location(conn, id, &input))
}

#[tauri::command]
pub async fn get_storage_location_deletion_impact(
    id: i64,
    session: ScopedSession,
) -> Result<DeletionImpact, CommandError> {
    session.read(|conn| ops::get_deletion_impact(conn, id))
}

#[tauri::command]
pub async fn delete_storage_location(
    id: i64,
    move_records_to: Option<i64>,
    session: ScopedSession,
) -> Result<DeleteOutput, CommandError> {
    session.write(|conn| ops::delete_storage_location(conn, id, move_records_to))
}

#[tauri::command]
pub async fn move_to_storage_location(
    input: MoveInput,
    session: ScopedSession,
) -> Result<MoveOutput, CommandError> {
    session.write(|conn| {
        ops::move_to_storage_location(conn, &input.records, input.storage_location_id)
    })
}

#[tauri::command]
pub async fn restore_storage_locations(
    input: RestoreInput,
    session: ScopedSession,
) -> Result<RestoreOutput, CommandError> {
    session.write(|conn| ops::restore_storage_locations(conn, &input.changes))
}
