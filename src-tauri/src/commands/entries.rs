//! `commands::entries`'s Tauri commands. The logic is
//! `hoplodex_core::commands::entries`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::models::accessory_kind::AccessoryKindsOutput;
use crate::models::action_type::ActionTypesOutput;
use crate::models::firearm_type::FirearmTypesOutput;
use crate::models::registration::RegistrationClassesOutput;

pub use hoplodex_core::commands::entries::*;

#[tauri::command]
pub async fn suggest_entries(
    input: SuggestEntriesInput,
    session: ScopedSession,
) -> Result<SuggestEntriesOutput, CommandError> {
    session.read(|conn| ops::suggest_entries(conn, &input))
}

#[tauri::command]
pub async fn settle_entry(
    input: SettleEntryInput,
    session: ScopedSession,
) -> Result<SettleEntryOutput, CommandError> {
    session.read(|conn| ops::settle_entry(conn, &input))
}

#[tauri::command]
pub async fn list_action_types(session: ScopedSession) -> Result<ActionTypesOutput, CommandError> {
    session.read(ops::list_action_types)
}

#[tauri::command]
pub async fn list_firearm_types(
    session: ScopedSession,
) -> Result<FirearmTypesOutput, CommandError> {
    session.read(ops::list_firearm_types)
}

#[tauri::command]
pub async fn list_registration_classes(
    session: ScopedSession,
) -> Result<RegistrationClassesOutput, CommandError> {
    session.read(ops::list_registration_classes)
}

#[tauri::command]
pub async fn list_accessory_kinds(
    session: ScopedSession,
) -> Result<AccessoryKindsOutput, CommandError> {
    session.read(ops::list_accessory_kinds)
}
