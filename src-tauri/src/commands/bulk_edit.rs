//! `commands::bulk_edit`'s Tauri commands. The logic is
//! `hoplodex_core::commands::bulk_edit`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;

pub use hoplodex_core::commands::bulk_edit::*;

#[tauri::command]
pub async fn preview_bulk_edit(
    input: BulkEditInput,
    session: ScopedSession,
) -> Result<BulkEditCounts, CommandError> {
    // A trial run: it writes and rolls back, so the file may be touched.
    session.session.trial_open(session.id, |open| ops::preview_bulk_edit(&open.conn, &input))
}

#[tauri::command]
pub async fn apply_bulk_edit(
    input: BulkEditInput,
    session: ScopedSession,
) -> Result<BulkEditOutput, CommandError> {
    session.write(|conn| ops::apply_bulk_edit(conn, &input))
}

#[tauri::command]
pub async fn restore_bulk_edit(
    input: RestoreBulkEditInput,
    session: ScopedSession,
) -> Result<RestoreBulkEditOutput, CommandError> {
    session.write(|conn| ops::restore_bulk_edit(conn, &input.changes))
}
