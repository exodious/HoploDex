//! `commands::review`'s Tauri commands. The logic is
//! `hoplodex_core::commands::review`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;

pub use hoplodex_core::commands::review::*;

#[tauri::command]
pub async fn confirm_value(
    input: ConfirmValueInput,
    session: ScopedSession,
) -> Result<ConfirmValueOutput, CommandError> {
    session.write(|conn| ops::confirm_value(conn, input.record))
}

#[tauri::command]
pub async fn restore_value_date(
    input: RestoreValueDateInput,
    session: ScopedSession,
) -> Result<RestoreValueDateOutput, CommandError> {
    session.write(|conn| ops::restore_value_date(conn, input.record, &input.previous))
}

#[tauri::command]
pub async fn mark_verified(
    input: MarkVerifiedInput,
    session: ScopedSession,
) -> Result<MarkVerifiedOutput, CommandError> {
    session.write(|conn| ops::mark_verified(conn, &input.records))
}

#[tauri::command]
pub async fn restore_verified(
    input: RestoreVerifiedInput,
    session: ScopedSession,
) -> Result<RestoreVerifiedOutput, CommandError> {
    session.write(|conn| ops::restore_verified(conn, &input.changes))
}
