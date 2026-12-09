//! Value-summary computation (001 FR-015; 006 FR-008/FR-009): the collection
//! total with its firearms and accessories subtotals, the blanket policy in
//! force against its limit, each policy's individually scheduled records, and
//! the records nothing covers — always recomputed fresh from the current
//! active firearms and accessories, so there is no cached total to go stale.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::Connection;
use serde::Serialize;

use crate::commands::CommandError;
use crate::models::record::RecordRef;
use crate::models::rules::saturating_add;
use crate::services::insurance_status::{InsuranceContext, OverLimit, load_context_as_of};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndividualCoverage {
    pub record: RecordRef,
    pub estimated_value: i64,
    pub scheduled_amount: i64,
    pub under_insured: bool,
}

/// A policy that has records scheduled under it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicySummary {
    pub policy_id: i64,
    pub policy_name: String,
    pub is_expired: bool,
    pub is_expiring_soon: bool,
    pub individually_scheduled: Vec<IndividualCoverage>,
}

/// An unscheduled policy in force today, against the combined value of every
/// active record (firearm or accessory) at the places it covers that isn't
/// individually scheduled (029 FR-010).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlanketSummary {
    pub policy_id: i64,
    pub policy_name: String,
    pub limit: i64,
    /// The combined value of the records it covers.
    pub total: i64,
    /// 026 FR-005: with each counted only up to the limit per record.
    pub counted_total: i64,
    /// What it leaves missing, no dollar counted twice (026 FR-005).
    pub shortfall: i64,
    pub firearm_count: i64,
    pub accessory_count: i64,
    pub under_insured: bool,
    /// `None` when it isn't recorded (026 FR-018).
    pub limit_per_record: Option<i64>,
    pub mounted_accessories_share_limit: bool,
    pub covers_unattached_accessories: bool,
    pub over_limit_per_record: Vec<OverLimit>,
    /// 029 FR-007: `Some(true)` every location, `Some(false)` only those in
    /// `storage_location_ids`, `None` not recorded (worked out as every location).
    pub covers_every_storage_location: Option<bool>,
    pub storage_location_ids: Vec<i64>,
}

/// A place the unscheduled coverage in force reaches, and the policy that
/// covers it (029 FR-009, FR-011): `None` is records with no storage location.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoveringPlace {
    pub storage_location_id: Option<i64>,
    pub policy_id: i64,
}

/// An unscheduled record with no blanket policy in force to cover it, or one
/// the policy in force doesn't (026 FR-006).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninsuredRecord {
    pub record: RecordRef,
    pub estimated_value: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueSummary {
    pub collection_total: i64,
    pub firearms_total: i64,
    pub accessories_total: i64,
    /// 029 FR-010: each unscheduled policy covering something today, by name.
    pub unscheduled: Vec<BlanketSummary>,
    /// 029 FR-011: which of them covers each place.
    pub covering_by_location: Vec<CoveringPlace>,
    pub by_policy: Vec<PolicySummary>,
    pub uninsured: Vec<UninsuredRecord>,
}

/// Input is always "current active, non-disposed firearms and accessories" (001 FR-025) — the
/// frontend re-invokes this after every mutating command rather than
/// maintaining its own running total (001 contracts/tauri-commands.md).
pub fn get_value_summary(conn: &Connection) -> Result<ValueSummary, CommandError> {
    get_value_summary_as_of(conn, crate::services::review_dates::today())
}

/// [`get_value_summary`] as of an explicit "today".
pub fn get_value_summary_as_of(
    conn: &Connection,
    today: Date,
) -> Result<ValueSummary, CommandError> {
    let ctx = load_context_as_of(conn, today)?;

    // The two tables, one pass each, in one shape.
    let mut stmt = conn
        .prepare(
            "SELECT 0, id, estimated_value, insurance_policy_id, scheduled_coverage_amount,
                    storage_location_id
             FROM firearms WHERE status = 'active'
             UNION ALL
             SELECT 1, id, estimated_value, insurance_policy_id, scheduled_coverage_amount,
                    storage_location_id
             FROM accessories WHERE status = 'active'",
        )
        .map_err(CommandError::from_db)?;
    let rows = stmt
        .query_map([], |row| {
            let id: i64 = row.get(1)?;
            let record = match row.get::<_, i64>(0)? {
                0 => RecordRef::Firearm(id),
                _ => RecordRef::Accessory(id),
            };
            Ok((
                record,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
            ))
        })
        .map_err(CommandError::from_db)?;

    let (mut firearms_total, mut accessories_total) = (0i64, 0i64);
    let mut by_policy: HashMap<i64, PolicySummary> = HashMap::new();
    let mut uninsured = Vec::new();

    for row in rows {
        let (record, estimated_value, policy_id, scheduled_amount, location) =
            row.map_err(CommandError::from_db)?;
        let value = estimated_value.unwrap_or(0);
        match record {
            RecordRef::Firearm(_) => firearms_total = saturating_add(firearms_total, value),
            RecordRef::Accessory(_) => accessories_total = saturating_add(accessories_total, value),
        }

        match policy_id {
            Some(policy_id) => {
                let entry =
                    by_policy.entry(policy_id).or_insert_with(|| policy_summary(policy_id, &ctx));
                let scheduled = scheduled_amount.unwrap_or(0);
                entry.individually_scheduled.push(IndividualCoverage {
                    record,
                    estimated_value: value,
                    scheduled_amount: scheduled,
                    under_insured: entry.is_expired || scheduled < value,
                });
            }
            // A record with no value is not listed: no value set is not a
            // warning condition (001 Edge Cases), as for the record's own warning.
            None if value > 0
                && ctx.blanket_at(location).is_none_or(|b| b.excluded.contains(&record)) =>
            {
                uninsured.push(UninsuredRecord { record, estimated_value: value });
            }
            None => {}
        }
    }

    let mut by_policy: Vec<PolicySummary> = by_policy.into_values().collect();
    by_policy.sort_by(|a, b| a.policy_name.cmp(&b.policy_name).then(a.policy_id.cmp(&b.policy_id)));

    let mut covering_by_location: Vec<CoveringPlace> = ctx
        .covering
        .iter()
        .map(|(place, index)| CoveringPlace {
            storage_location_id: *place,
            policy_id: ctx.blankets[*index].policy_id,
        })
        .collect();
    covering_by_location.sort_by_key(|c| c.storage_location_id);
    let unscheduled = ctx.blankets.into_iter().map(|b| BlanketSummary {
        under_insured: b.is_over_limit(),
        covers_every_storage_location: b.applies.every,
        storage_location_ids: b.applies.locations.iter().copied().collect(),
        counted_total: b.counted,
        shortfall: b.shortfall(),
        limit_per_record: b.limit_per_record,
        mounted_accessories_share_limit: b.mounted_accessories_share_limit,
        covers_unattached_accessories: b.covers_unattached_accessories,
        over_limit_per_record: b.over,
        policy_id: b.policy_id,
        policy_name: b.policy_name,
        limit: b.limit,
        total: b.total,
        firearm_count: b.firearm_count,
        accessory_count: b.accessory_count,
    });

    Ok(ValueSummary {
        collection_total: saturating_add(firearms_total, accessories_total),
        firearms_total,
        accessories_total,
        unscheduled: unscheduled.collect(),
        covering_by_location,
        by_policy,
        uninsured,
    })
}

fn policy_summary(policy_id: i64, ctx: &InsuranceContext) -> PolicySummary {
    let status = ctx.policies.get(&policy_id);
    PolicySummary {
        policy_id,
        policy_name: status.map(|s| s.name.clone()).unwrap_or_default(),
        is_expired: status.is_some_and(|s| s.is_expired),
        is_expiring_soon: status.is_some_and(|s| s.is_expiring_soon),
        individually_scheduled: Vec::new(),
    }
}
