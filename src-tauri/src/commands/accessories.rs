//! `commands::accessories`'s Tauri commands. The logic is
//! `hoplodex_core::commands::accessories`, re-exported here.

use crate::commands::CommandError;
use crate::commands::firearms::{DeleteResult, DisposeInput};
use crate::ipc::ScopedSession;
use crate::models::accessory::{Accessory, AccessoryInput};
use crate::services::mounts::{self};

pub use hoplodex_core::commands::accessories::*;

#[tauri::command]
pub async fn create_accessory(
    input: AccessoryInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| ops::create_accessory(conn, &input, None))
}

#[tauri::command]
pub async fn update_accessory(
    id: i64,
    input: AccessoryInput,
    mount_changes: Option<Vec<mounts::MountChange>>,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| {
        ops::update_accessory_with_mounted(
            conn,
            id,
            &input,
            mount_changes.as_deref().unwrap_or_default(),
        )
    })
}

#[tauri::command]
pub async fn get_accessory(
    id: i64,
    session: ScopedSession,
) -> Result<AccessoryDetail, CommandError> {
    session.read(|conn| ops::get_accessory(conn, id))
}

#[tauri::command]
pub async fn list_accessories(
    input: ListAccessoriesInput,
    session: ScopedSession,
) -> Result<ListAccessoriesOutput, CommandError> {
    session.read(|conn| ops::list_accessories(conn, &input))
}

#[tauri::command]
pub async fn dispose_accessory(
    id: i64,
    input: DisposeInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| ops::dispose_accessory(conn, id, &input))
}

#[tauri::command]
pub async fn reverse_accessory_disposition(
    id: i64,
    input: ReverseAccessoryDispositionInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| ops::reverse_accessory_disposition(conn, id, &input))
}

#[tauri::command]
pub async fn delete_accessory(
    id: i64,
    confirmed: bool,
    session: ScopedSession,
) -> Result<DeleteResult, CommandError> {
    session.write(|conn| ops::delete_accessory(conn, id, confirmed))
}
