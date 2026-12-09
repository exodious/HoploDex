//! `commands::firearms`'s Tauri commands. The logic is
//! `hoplodex_core::commands::firearms`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::models::firearm::{Firearm, FirearmInput};
/// Per-firearm insurance-warning flag surfaced in browse views, so
/// uninsured/under-insured firearms are always visibly flagged (001 SC-004).
/// The actual uninsured/under-insured/blanket-exceeded/expired-override
/// decision lives in `services::insurance_status` (shared with
/// `get_value_summary` so the browse view and value summary never
/// disagree).
pub use crate::services::insurance_status::InsuranceWarning;
use crate::services::mounts::{self};

pub use hoplodex_core::commands::firearms::*;

#[tauri::command]
pub async fn create_firearm(
    input: FirearmInput,
    confirmed_warnings: Option<bool>,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session
        .write(|conn| ops::create_firearm(conn, &input, confirmed_warnings.unwrap_or(false), None))
}

#[tauri::command]
pub async fn update_firearm(
    id: i64,
    input: FirearmInput,
    confirmed_warnings: Option<bool>,
    mount_changes: Option<Vec<mounts::MountChange>>,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| {
        ops::update_firearm_with_mounted(
            conn,
            id,
            &input,
            confirmed_warnings.unwrap_or(false),
            mount_changes.as_deref().unwrap_or_default(),
        )
    })
}

#[tauri::command]
pub async fn dispose_firearm(
    id: i64,
    input: DisposeInput,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| ops::dispose_firearm(conn, id, &input))
}

#[tauri::command]
pub async fn reverse_disposition(
    id: i64,
    input: ReverseDispositionInput,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| ops::reverse_disposition(conn, id, &input))
}

#[tauri::command]
pub async fn delete_firearm(
    id: i64,
    confirmed: bool,
    session: ScopedSession,
) -> Result<DeleteResult, CommandError> {
    session.write(|conn| ops::delete_firearm(conn, id, confirmed))
}

#[tauri::command]
pub async fn get_firearm(id: i64, session: ScopedSession) -> Result<FirearmDetail, CommandError> {
    session.read(|conn| ops::get_firearm_detail(conn, id))
}

#[tauri::command]
pub async fn list_firearms(
    input: ListFirearmsInput,
    session: ScopedSession,
) -> Result<ListFirearmsOutput, CommandError> {
    session.read(|conn| ops::list_firearms(conn, &input))
}
