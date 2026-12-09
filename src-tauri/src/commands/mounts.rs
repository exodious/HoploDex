//! `commands::mounts`'s Tauri commands. The logic is
//! `hoplodex_core::commands::mounts`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;

pub use hoplodex_core::commands::mounts::*;

#[tauri::command]
pub async fn mount_record(
    input: MountRecordInput,
    session: ScopedSession,
) -> Result<MountRecordOutput, CommandError> {
    session.write(|conn| ops::mount_record(conn, &input))
}

#[tauri::command]
pub async fn list_mount_candidates(
    input: ListMountCandidatesInput,
    session: ScopedSession,
) -> Result<ListMountCandidatesOutput, CommandError> {
    session.read(|conn| ops::list_mount_candidates(conn, &input))
}
