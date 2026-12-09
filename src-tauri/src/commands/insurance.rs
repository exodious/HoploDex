//! `commands::insurance`'s Tauri commands. The logic is
//! `hoplodex_core::commands::insurance`, re-exported here.

use crate::commands::CommandError;
use crate::commands::firearms;
use crate::ipc::ScopedSession;
use crate::models::accessory::Accessory;
use crate::models::firearm::Firearm;
use crate::models::insurance_policy::InsurancePolicyInput;
use crate::services::valuation::ValueSummary;

pub use hoplodex_core::commands::insurance::*;

#[tauri::command]
pub async fn list_insurance_policies(
    query: Option<String>,
    // 034 FR-014: `Any` when left out.
    documents: Option<firearms::DocumentFilter>,
    session: ScopedSession,
) -> Result<Vec<InsurancePolicyView>, CommandError> {
    session.read(|conn| {
        ops::list_policy_views_with(conn, query.as_deref(), documents.unwrap_or_default())
    })
}

#[tauri::command]
pub async fn create_insurance_policy(
    input: InsurancePolicyInput,
    session: ScopedSession,
) -> Result<InsurancePolicyView, CommandError> {
    session.write(|conn| {
        let policy = ops::create_policy(conn, &input)?;
        ops::policy_view(conn, policy)
    })
}

#[tauri::command]
pub async fn update_insurance_policy(
    id: i64,
    input: InsurancePolicyInput,
    session: ScopedSession,
) -> Result<InsurancePolicyView, CommandError> {
    session.write(|conn| {
        let policy = ops::update_policy(conn, id, &input)?;
        ops::policy_view(conn, policy)
    })
}

#[tauri::command]
pub async fn get_policy_deletion_impact(
    id: i64,
    session: ScopedSession,
) -> Result<PolicyDeletionImpact, CommandError> {
    session.read(|conn| ops::get_policy_deletion_impact(conn, id))
}

#[tauri::command]
pub async fn delete_insurance_policy(
    id: i64,
    confirmed: bool,
    scheduled_firearms: Option<ScheduledFirearmsAction>,
    session: ScopedSession,
) -> Result<DeletePolicyResult, CommandError> {
    session.write(|conn| ops::delete_policy(conn, id, confirmed, scheduled_firearms.as_ref()))
}

#[tauri::command]
pub async fn assign_firearm_coverage(
    firearm_id: i64,
    input: AssignCoverageInput,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| {
        ops::assign_firearm_coverage(
            conn,
            firearm_id,
            input.policy_id,
            input.scheduled_coverage_amount,
        )
    })
}

#[tauri::command]
pub async fn assign_accessory_coverage(
    accessory_id: i64,
    input: AssignCoverageInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| {
        ops::assign_accessory_coverage(
            conn,
            accessory_id,
            input.policy_id,
            input.scheduled_coverage_amount,
        )
    })
}

#[tauri::command]
pub async fn get_value_summary(session: ScopedSession) -> Result<ValueSummary, CommandError> {
    session.read(ops::get_value_summary)
}
