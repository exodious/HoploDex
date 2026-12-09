use std::collections::HashMap;

use rusqlite::Row;
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::models::rules::{
    MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS, check_optional_text_length, check_text_length,
    checked_amount, thousands,
};
use crate::services::review_dates::parse_day;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InsurancePolicy {
    pub id: i64,
    pub name: String,
    pub policy_number: String,
    pub insurance_company: String,
    pub company_contact: Option<String>,
    pub agent_name: Option<String>,
    pub agent_contact: Option<String>,
    pub notes: Option<String>,
    /// Set for a blanket policy (001 FR-036), absent for a schedule-only one.
    pub blanket_coverage_limit: Option<i64>,
    /// 026 FR-001: the most unscheduled coverage pays for each record. `None`
    /// without that coverage, or on a policy from before the field.
    pub limit_per_record: Option<i64>,
    /// 026 FR-002: whether a firearm and its mounted accessories share it.
    pub mounted_accessories_share_limit: Option<bool>,
    /// 026 FR-002: whether it covers accessories not mounted on a firearm.
    pub covers_unattached_accessories: Option<bool>,
    /// 029 FR-007: `Some(true)` unscheduled coverage applies at every location,
    /// `Some(false)` only at `storage_location_ids`, `None` without it, or
    /// on a policy from before storage locations (not recorded).
    pub covers_every_storage_location: Option<bool>,
    /// The locations it is limited to, by id; empty unless the choice above is `false`.
    /// Filled in by the commands that return a policy, not by `from_row`.
    pub storage_location_ids: Vec<i64>,
    pub effective_start_date: String,
    pub effective_end_date: String,
    pub created_at: String,
    pub updated_at: String,
}

impl InsurancePolicy {
    pub fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            name: row.get("name")?,
            policy_number: row.get("policy_number")?,
            insurance_company: row.get("insurance_company")?,
            company_contact: row.get("company_contact")?,
            agent_name: row.get("agent_name")?,
            agent_contact: row.get("agent_contact")?,
            notes: row.get("notes")?,
            blanket_coverage_limit: row.get("blanket_coverage_limit")?,
            limit_per_record: row.get("limit_per_record")?,
            mounted_accessories_share_limit: row.get("mounted_accessories_share_limit")?,
            covers_unattached_accessories: row.get("covers_unattached_accessories")?,
            covers_every_storage_location: row.get("covers_every_storage_location")?,
            storage_location_ids: Vec::new(),
            effective_start_date: row.get("effective_start_date")?,
            effective_end_date: row.get("effective_end_date")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

/// All `InsurancePolicy` fields except `id`, `createdAt`, `updatedAt`, per
/// 001 contracts/tauri-commands.md's `InsurancePolicyInput`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsurancePolicyInput {
    pub name: String,
    pub policy_number: String,
    pub insurance_company: String,
    pub company_contact: Option<String>,
    pub agent_name: Option<String>,
    pub agent_contact: Option<String>,
    pub notes: Option<String>,
    /// Set for a blanket policy (001 FR-036), absent for a schedule-only one.
    pub blanket_coverage_limit: Option<i64>,
    /// 026 FR-001: the most unscheduled coverage pays for each record. `None`
    /// without that coverage, or on a policy from before the field.
    pub limit_per_record: Option<i64>,
    /// 026 FR-002: whether a firearm and its mounted accessories share it.
    pub mounted_accessories_share_limit: Option<bool>,
    /// 026 FR-002: whether it covers accessories not mounted on a firearm.
    pub covers_unattached_accessories: Option<bool>,
    /// 029 FR-007: required with unscheduled coverage, absent without it.
    #[serde(default)]
    pub covers_every_storage_location: Option<bool>,
    /// The locations when the choice above is `false`; empty otherwise.
    #[serde(default)]
    pub storage_location_ids: Vec<i64>,
    pub effective_start_date: String,
    pub effective_end_date: String,
}

impl InsurancePolicyInput {
    /// Notes as stored: trimmed, and a blank or whitespace-only entry is no
    /// notes at all (001 FR-027).
    pub fn normalized_notes(&self) -> Option<&str> {
        self.notes.as_deref().map(str::trim).filter(|notes| !notes.is_empty())
    }
}

/// 026 FR-001, FR-002 (026 data-model.md "Validation"): the settings that go
/// with unscheduled coverage are all there with it and all absent without it.
fn check_unscheduled_settings(input: &InsurancePolicyInput, errors: &mut HashMap<String, String>) {
    let mut refuse = |field: &str, message: String| {
        errors.entry(field.into()).or_insert(message);
    };
    let Some(coverage) = input.blanket_coverage_limit else {
        for (field, given) in [
            ("limitPerRecord", input.limit_per_record.is_some()),
            ("mountedAccessoriesShareLimit", input.mounted_accessories_share_limit.is_some()),
            ("coversUnattachedAccessories", input.covers_unattached_accessories.is_some()),
            ("coversEveryStorageLocation", input.covers_every_storage_location.is_some()),
            ("storageLocationIds", !input.storage_location_ids.is_empty()),
        ] {
            if given {
                refuse(field, "Leave this out of a policy with no unscheduled coverage.".into());
            }
        }
        return;
    };
    match input.limit_per_record {
        None => refuse("limitPerRecord", "Enter the limit per firearm or accessory.".into()),
        Some(limit) if limit > coverage && coverage >= 0 => refuse(
            "limitPerRecord",
            format!(
                "This can't be more than the unscheduled coverage limit (${}).",
                thousands(coverage.unsigned_abs())
            ),
        ),
        Some(_) => {}
    }
    let mut limit_errors = HashMap::new();
    checked_amount(
        "limitPerRecord",
        "Limit per firearm or accessory",
        input.limit_per_record,
        &mut limit_errors,
    );
    for (field, message) in limit_errors {
        errors.insert(field, message);
    }
    if input.mounted_accessories_share_limit.is_none() {
        errors.insert(
            "mountedAccessoriesShareLimit".into(),
            "Choose how a firearm and its mounted accessories count.".into(),
        );
    }
    if input.covers_unattached_accessories.is_none() {
        errors.insert(
            "coversUnattachedAccessories".into(),
            "Choose whether accessories not mounted on a firearm are covered.".into(),
        );
    }
    // 029 FR-007 (029 data-model.md "Validation"): where it applies. That each
    // location exists is checked against the database, with the policy saved.
    match input.covers_every_storage_location {
        None => {
            errors.insert(
                "coversEveryStorageLocation".into(),
                "Choose where the unscheduled coverage applies.".into(),
            );
        }
        Some(true) if !input.storage_location_ids.is_empty() => {
            errors.insert(
                "storageLocationIds".into(),
                "Leave the locations out when the coverage applies at every location.".into(),
            );
        }
        Some(false) if input.storage_location_ids.is_empty() => {
            errors.insert("storageLocationIds".into(), "Choose at least one location.".into());
        }
        Some(false) if input.storage_location_ids.len() > MAX_POLICY_LOCATIONS => {
            errors.insert(
                "storageLocationIds".into(),
                format!("Choose at most {MAX_POLICY_LOCATIONS} locations."),
            );
        }
        Some(_) => {}
    }
}

/// The most locations one policy can be limited to (the owner's limit, 029
/// FR-007): far past any collection's places, and a bound on what the page can
/// send.
pub const MAX_POLICY_LOCATIONS: usize = 100;

/// Validation rules from 001 data-model.md's InsurancePolicy section.
pub fn validate_insurance_policy_input(input: &InsurancePolicyInput) -> Result<(), CommandError> {
    let mut errors: HashMap<String, String> = HashMap::new();

    if input.name.trim().is_empty() {
        errors.insert("name".into(), "Name is required.".into());
    }
    if input.policy_number.trim().is_empty() {
        errors.insert("policyNumber".into(), "Policy number is required.".into());
    }
    if input.insurance_company.trim().is_empty() {
        errors.insert("insuranceCompany".into(), "Insurance company is required.".into());
    }
    // 008 research.md §10: the free-text maximums.
    for (field, label, value, max) in [
        ("name", "Policy name", &input.name, MAX_SHORT_TEXT_CHARS),
        ("policyNumber", "Policy number", &input.policy_number, MAX_SHORT_TEXT_CHARS),
        ("insuranceCompany", "Insurance company", &input.insurance_company, MAX_SHORT_TEXT_CHARS),
    ] {
        if let Err(message) = check_text_length(label, value, max) {
            errors.entry(field.into()).or_insert(message);
        }
    }
    for (field, label, value, max) in [
        ("companyContact", "Company contact", &input.company_contact, MAX_SHORT_TEXT_CHARS),
        ("agentName", "Agent name", &input.agent_name, MAX_SHORT_TEXT_CHARS),
        ("agentContact", "Agent contact", &input.agent_contact, MAX_SHORT_TEXT_CHARS),
        ("notes", "Notes", &input.notes, MAX_LONG_TEXT_CHARS),
    ] {
        check_optional_text_length(field, label, value, max, &mut errors);
    }
    checked_amount(
        "blanketCoverageLimit",
        "Unscheduled coverage limit",
        input.blanket_coverage_limit,
        &mut errors,
    );
    check_unscheduled_settings(input, &mut errors);

    match (
        parse_day(&input.effective_start_date, "%Y-%m-%d"),
        parse_day(&input.effective_end_date, "%Y-%m-%d"),
    ) {
        (Some(start), Some(end)) if end <= start => {
            errors
                .insert("effectiveEndDate".into(), "End date must be after the start date.".into());
        }
        (Some(_), Some(_)) => {}
        _ => {
            errors
                .insert("effectiveStartDate".into(), "Dates must be in YYYY-MM-DD format.".into());
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(CommandError::validation("The insurance policy has validation errors.", errors))
    }
}
