use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, named_params};
use serde::Deserialize;

use crate::commands::CommandError;
use crate::commands::search_terms::SearchTerms;
use crate::commands::{accessories, firearms};
use crate::models::accessory::Accessory;
use crate::models::firearm::{Firearm, FirearmStatus};
use crate::models::insurance_policy::{
    InsurancePolicy, InsurancePolicyInput, validate_insurance_policy_input,
};
use crate::models::record::{RecordCounts, RecordLabel, RecordRef};
use crate::services::insurance_status::{PolicyStatus, load_context};
use crate::services::valuation::{self, ValueSummary};
use crate::session::scoped::ScopedSession;

/// Input for `assign_firearm_coverage`, per 001 contracts/tauri-commands.md.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignCoverageInput {
    pub policy_id: Option<i64>,
    pub scheduled_coverage_amount: Option<i64>,
}

/// How the firearms and accessories scheduled under a policy being deleted are resolved
/// (001 FR-034): moved to another policy, keeping their scheduled amounts, or
/// left unscheduled — covered by the blanket policy in force, or uninsured.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ScheduledFirearmsAction {
    Move {
        #[serde(rename = "targetPolicyId")]
        target_policy_id: i64,
    },
    Unschedule {
        /// Required to unschedule the firearms of a policy that hasn't
        /// expired: they would lose coverage they are still relying on.
        #[serde(rename = "confirmUnschedule", default)]
        confirm_unschedule: Option<bool>,
    },
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePolicyResult {
    pub deleted: bool,
    pub moved_count: usize,
    pub unscheduled_count: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherPolicy {
    pub id: i64,
    pub name: String,
    pub is_expired: bool,
}

/// What deleting a policy would do, for the 001 FR-034 dialog to explain before
/// anything changes.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyDeletionImpact {
    pub is_expired: bool,
    pub is_blanket_in_force: bool,
    /// Active firearms and accessories (006 FR-009), by kind (issue #56).
    pub scheduled_counts: RecordCounts,
    pub scheduled_records: Vec<RecordLabel>,
    /// Active unscheduled firearms and accessories that lose blanket coverage
    /// because this is the blanket policy in force (none otherwise).
    pub blanket_counts: RecordCounts,
    /// What becomes of records left unscheduled: `"blanket"` if another
    /// blanket policy is in force once this one is gone, else `"uninsured"`.
    pub unschedule_outcome: &'static str,
    pub other_policies: Vec<OtherPolicy>,
    /// The policy's documents, deleted with it (019 FR-006).
    pub document_count: usize,
}

/// A policy as listed: its record plus derived status (in force, expiring,
/// expired, and the 001 FR-028 warnings), so the frontend never re-derives them.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InsurancePolicyView {
    #[serde(flatten)]
    pub policy: InsurancePolicy,
    #[serde(flatten)]
    pub status: PolicyStatus,
}

/// Pure, `Connection`-based business logic — mirrors `commands::firearms::ops`
/// (constitution: no mocks, integration tests call these directly against a
/// real temporary SQLCipher database).
pub mod ops {
    use super::*;

    pub fn get_policy(conn: &Connection, id: i64) -> Result<InsurancePolicy, CommandError> {
        let mut policy = conn
            .query_row(
                "SELECT * FROM insurance_policies WHERE id = :id",
                named_params! { ":id": id },
                InsurancePolicy::from_row,
            )
            .optional()
            .map_err(CommandError::from_db)?
            .ok_or_else(|| {
                CommandError::not_found("No insurance policy was found with that id.")
            })?;
        policy.storage_location_ids =
            policy_locations(conn, Some(id))?.remove(&id).unwrap_or_default();
        Ok(policy)
    }

    /// The locations each policy is limited to (029 FR-007), by policy id, in
    /// location order; one policy's when `only` names it.
    fn policy_locations(
        conn: &Connection,
        only: Option<i64>,
    ) -> Result<std::collections::HashMap<i64, Vec<i64>>, CommandError> {
        let mut stmt = conn
            .prepare(
                "SELECT policy_id, storage_location_id FROM insurance_policy_storage_locations
                 WHERE :only IS NULL OR policy_id = :only ORDER BY storage_location_id",
            )
            .map_err(CommandError::from_db)?;
        let mut found = std::collections::HashMap::<i64, Vec<i64>>::new();
        for pair in stmt
            .query_map(named_params! { ":only": only }, |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(CommandError::from_db)?
        {
            let (policy, location) = pair.map_err(CommandError::from_db)?;
            found.entry(policy).or_default().push(location);
        }
        Ok(found)
    }

    /// 029 FR-007: every chosen location exists. A policy limited to chosen
    /// locations is saved with its locations, or not at all.
    fn check_locations(
        conn: &Connection,
        input: &InsurancePolicyInput,
    ) -> Result<(), CommandError> {
        for id in &input.storage_location_ids {
            if !crate::services::storage_locations::exists(conn, *id)? {
                let message = "A chosen storage location no longer exists.";
                return Err(CommandError::validation(message, Default::default())
                    .on_field("storageLocationIds", message));
            }
        }
        Ok(())
    }

    /// Replaces the locations a policy is limited to with the input's.
    fn save_locations(
        conn: &Connection,
        policy_id: i64,
        input: &InsurancePolicyInput,
    ) -> Result<(), CommandError> {
        conn.execute(
            "DELETE FROM insurance_policy_storage_locations WHERE policy_id = :id",
            named_params! { ":id": policy_id },
        )
        .map_err(CommandError::from_db)?;
        if input.covers_every_storage_location != Some(false) {
            return Ok(());
        }
        for location in input.storage_location_ids.iter().collect::<std::collections::BTreeSet<_>>()
        {
            conn.execute(
                "INSERT INTO insurance_policy_storage_locations (policy_id, storage_location_id)
                 VALUES (:policy, :location)",
                named_params! { ":policy": policy_id, ":location": location },
            )
            .map_err(CommandError::from_db)?;
        }
        Ok(())
    }

    /// Not in 001 contracts/tauri-commands.md's original command list, but
    /// necessary to populate the coverage-assignment policy picker — the
    /// contract only documents commands for mutating/summarizing policies,
    /// not enumerating them.
    pub fn list_policies(conn: &Connection) -> Result<Vec<InsurancePolicy>, CommandError> {
        let mut stmt = conn
            .prepare("SELECT * FROM insurance_policies ORDER BY name")
            .map_err(CommandError::from_db)?;
        let rows = stmt.query_map([], InsurancePolicy::from_row).map_err(CommandError::from_db)?;
        let mut policies = rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)?;
        let mut listed = policy_locations(conn, None)?;
        for policy in &mut policies {
            policy.storage_location_ids = listed.remove(&policy.id).unwrap_or_default();
        }
        Ok(policies)
    }

    /// The policies a document is attached to, through
    /// `idx_document_attachments_policy` (034 research.md §1, `query_plan_test`).
    pub const POLICY_IDS_WITH_DOCUMENTS_SQL: &str =
        "SELECT DISTINCT policy_id FROM document_attachments WHERE policy_id IS NOT NULL";

    /// The ids a policy search matches. Its short-search lookup of a policy's
    /// document names reads only `idx_document_attachments_policy`
    /// (`query_plan_test`): a row's name is stored after its file, so reading
    /// the row would read the whole file first.
    pub const POLICY_MATCH_SQL: &str = "SELECT p.id FROM insurance_policies p
     WHERE (:short = 0 AND p.id IN
               (SELECT rowid FROM insurance_policies_fts WHERE insurance_policies_fts MATCH :query))
        OR (:short = 0 AND p.id IN (SELECT d.policy_id FROM document_attachments d WHERE d.id IN (SELECT rowid FROM document_names_fts WHERE document_names_fts MATCH :query)))
        OR (:short = 1 AND (
            p.name LIKE :like ESCAPE '\\'
            OR p.policy_number LIKE :like ESCAPE '\\'
            OR p.insurance_company LIKE :like ESCAPE '\\'
            OR p.company_contact LIKE :like ESCAPE '\\'
            OR p.agent_name LIKE :like ESCAPE '\\'
            OR p.agent_contact LIKE :like ESCAPE '\\'
            OR p.notes LIKE :like ESCAPE '\\'))
        OR (:short = 1 AND EXISTS (SELECT 1 FROM document_attachments d WHERE d.policy_id = p.id AND d.original_filename LIKE :like ESCAPE '\\'))";

    /// 024 FR-002 to FR-005 (024 research.md §2): the ids of the policies
    /// with the text in one of their seven text fields or in one of their own
    /// documents' names, never through a record they cover.
    fn matching_policy_ids(
        conn: &Connection,
        terms: &SearchTerms,
    ) -> Result<HashSet<i64>, CommandError> {
        // `:short` short-circuits each `MATCH`, which errors on the empty
        // string a short search binds.
        let mut stmt = conn.prepare(POLICY_MATCH_SQL).map_err(CommandError::from_db)?;
        let ids = stmt
            .query_map(
                named_params! { ":short": terms.short, ":query": terms.fts, ":like": terms.like },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        ids.collect::<Result<_, _>>().map_err(CommandError::from_db)
    }

    /// [`list_policies`] with each policy's derived status as of today; with
    /// a `query` that isn't blank, only those it matches (024 FR-007: in the
    /// same order and shape).
    pub fn list_policy_views(
        conn: &Connection,
        query: Option<&str>,
    ) -> Result<Vec<InsurancePolicyView>, CommandError> {
        list_policy_views_with(conn, query, firearms::DocumentFilter::Any)
    }

    /// [`list_policy_views`] that also keeps only the policies with, or
    /// without, a document attached to them (034 FR-014, research.md §5).
    pub fn list_policy_views_with(
        conn: &Connection,
        query: Option<&str>,
        documents: firearms::DocumentFilter,
    ) -> Result<Vec<InsurancePolicyView>, CommandError> {
        let terms = SearchTerms::new(query);
        let matching = terms.has_query.then(|| matching_policy_ids(conn, &terms)).transpose()?;
        let with_documents = match documents {
            firearms::DocumentFilter::Any => None,
            _ => Some(policy_ids_with_documents(conn)?),
        };
        let wanted = documents == firearms::DocumentFilter::With;
        let context = load_context(conn)?;
        Ok(list_policies(conn)?
            .into_iter()
            .filter(|policy| matching.as_ref().is_none_or(|ids| ids.contains(&policy.id)))
            .filter(|policy| {
                with_documents.as_ref().is_none_or(|ids| ids.contains(&policy.id) == wanted)
            })
            .filter_map(|policy| {
                let status = context.policies.get(&policy.id)?.clone();
                Some(InsurancePolicyView { policy, status })
            })
            .collect())
    }

    fn policy_ids_with_documents(conn: &Connection) -> Result<HashSet<i64>, CommandError> {
        let mut stmt =
            conn.prepare(POLICY_IDS_WITH_DOCUMENTS_SQL).map_err(CommandError::from_db)?;
        let ids = stmt.query_map([], |row| row.get(0)).map_err(CommandError::from_db)?;
        ids.collect::<Result<HashSet<_>, _>>().map_err(CommandError::from_db)
    }

    /// One policy with its derived status as of today.
    pub fn policy_view(
        conn: &Connection,
        policy: InsurancePolicy,
    ) -> Result<InsurancePolicyView, CommandError> {
        let status = load_context(conn)?
            .policies
            .remove(&policy.id)
            .ok_or_else(|| CommandError::new("INTERNAL_ERROR", "An unexpected error occurred."))?;
        Ok(InsurancePolicyView { policy, status })
    }

    /// 001 FR-036, 029 FR-008: at most one unscheduled policy in force at a
    /// storage location on any date. Two unscheduled policies conflict when
    /// their dates overlap by more than a single shared boundary day
    /// (`A.start < B.end AND B.start < A.end`) and they apply at a place in
    /// common: either applies at every location (or has no choice recorded,
    /// which is worked out as every location), or their locations share one.
    /// The message names the other policy and the place. Schedule-only
    /// policies never conflict. `exclude_id` is the policy being edited, which
    /// never clashes with itself.
    pub(crate) fn check_blanket_overlap(
        conn: &Connection,
        exclude_id: Option<i64>,
        input: &InsurancePolicyInput,
    ) -> Result<(), CommandError> {
        if input.blanket_coverage_limit.is_none() {
            return Ok(());
        }
        let mut stmt = conn
            .prepare(
                "SELECT id, name, effective_start_date, effective_end_date,
                        covers_every_storage_location
                 FROM insurance_policies
                 WHERE blanket_coverage_limit IS NOT NULL AND id IS NOT :exclude
                   AND effective_start_date < :end AND :start < effective_end_date
                 ORDER BY effective_start_date, id",
            )
            .map_err(CommandError::from_db)?;
        let others = stmt
            .query_map(
                named_params! {
                    ":exclude": exclude_id,
                    ":start": input.effective_start_date,
                    ":end": input.effective_end_date,
                },
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<bool>>(4)?,
                    ))
                },
            )
            .map_err(CommandError::from_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(CommandError::from_db)?;
        let mut listed = policy_locations(conn, None)?;
        let mine: std::collections::BTreeSet<i64> =
            input.storage_location_ids.iter().copied().collect();
        let mine_everywhere = input.covers_every_storage_location != Some(false);
        for (id, name, start, end, every) in others {
            let theirs = listed.remove(&id).unwrap_or_default();
            let place = match (mine_everywhere, every != Some(false)) {
                (true, true) => Some("every location".to_string()),
                (true, false) => theirs.first().map(|l| location_name(conn, *l)).transpose()?,
                (false, true) => mine.first().map(|l| location_name(conn, *l)).transpose()?,
                (false, false) => theirs
                    .iter()
                    .find(|l| mine.contains(l))
                    .map(|l| location_name(conn, *l))
                    .transpose()?,
            };
            let Some(place) = place else { continue };
            let message = format!(
                "These dates overlap the unscheduled coverage of {name} ({start} to {end}) at \
                 {place}. Only one policy with unscheduled coverage can be in force at a \
                 storage location on any day, though one may start on the day another ends."
            );
            return Err(CommandError::validation(
                message.clone(),
                [("effectiveStartDate".to_string(), message)].into(),
            ));
        }
        Ok(())
    }

    fn location_name(conn: &Connection, id: i64) -> Result<String, CommandError> {
        conn.query_row(
            "SELECT name FROM storage_locations WHERE id = :id",
            named_params! { ":id": id },
            |row| row.get(0),
        )
        .map_err(CommandError::from_db)
    }

    /// 009 FR-007, FR-008 (009 contracts/tauri-commands.md): the policy that
    /// already has this name, ignoring A-Z letter case and surrounding
    /// spaces; `?2` is the policy being edited (NULL on create), which never
    /// clashes with itself. It matches `idx_insurance_policies_name`'s
    /// expression, so the lookup uses that index (`query_plan_test`).
    pub const NAME_CLASH_SQL: &str = "SELECT name FROM insurance_policies
        WHERE trim(name) = trim(?1) COLLATE NOCASE AND id IS NOT ?2";

    /// Refuses a name another policy already has (009 FR-008). The caller
    /// holds the session's write lock, so nothing can add one between this
    /// check and the write; the unique index is only the backstop.
    pub(crate) fn check_name_unique(
        conn: &Connection,
        exclude_id: Option<i64>,
        name: &str,
    ) -> Result<(), CommandError> {
        let other: Option<String> = conn
            .query_row(NAME_CLASH_SQL, rusqlite::params![name, exclude_id], |row| row.get(0))
            .optional()
            .map_err(CommandError::from_db)?;
        match other {
            None => Ok(()),
            Some(other) => {
                let message = format!(
                    "\u{201c}{other}\u{201d} is already the name of another policy. Give this \
                     one a different name, such as \u{201c}{other} {}\u{201d}.",
                    crate::services::review_dates::today().year()
                );
                Err(CommandError::validation(
                    message.clone(),
                    [("name".to_string(), message)].into(),
                ))
            }
        }
    }

    pub fn create_policy(
        conn: &Connection,
        input: &InsurancePolicyInput,
    ) -> Result<InsurancePolicy, CommandError> {
        create_policy_with_uid(conn, input, None)
    }

    /// [`create_policy`] keeping `uid` as the policy's identifier (an
    /// imported row's, 016 FR-009), or a new one when it is `None`. The same
    /// rules apply, so an import can't save a policy the form would refuse
    /// (016 FR-008). The caller has checked that no record holds `uid`.
    pub fn create_policy_with_uid(
        conn: &Connection,
        input: &InsurancePolicyInput,
        uid: Option<&str>,
    ) -> Result<InsurancePolicy, CommandError> {
        validate_insurance_policy_input(input)?;
        check_name_unique(conn, None, &input.name)?;
        check_locations(conn, input)?;
        check_blanket_overlap(conn, None, input)?;
        // The policy and its locations stand or fall together.
        crate::services::mounts::atomically(conn, || {
        conn.execute(
            "INSERT INTO insurance_policies (
                uid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact,
                notes, blanket_coverage_limit, limit_per_record, mounted_accessories_share_limit,
                covers_unattached_accessories, covers_every_storage_location,
                effective_start_date, effective_end_date, created_at, updated_at
            ) VALUES (
                :uid, :name, :policy_number, :insurance_company, :company_contact, :agent_name, :agent_contact,
                :notes, :blanket_coverage_limit, :limit_per_record, :mounted_accessories_share_limit,
                :covers_unattached_accessories, :covers_every_storage_location,
                :effective_start_date, :effective_end_date,
                datetime('now'), datetime('now')
            )",
            named_params! {
                // 009 FR-001: the record's identifier, never sent over IPC.
                ":uid": uid.map_or_else(crate::services::record_id::generate, str::to_owned),
                ":name": input.name,
                ":policy_number": input.policy_number,
                ":insurance_company": input.insurance_company,
                ":company_contact": input.company_contact,
                ":agent_name": input.agent_name,
                ":agent_contact": input.agent_contact,
                ":notes": input.normalized_notes(),
                ":blanket_coverage_limit": input.blanket_coverage_limit,
                ":limit_per_record": input.limit_per_record,
                ":mounted_accessories_share_limit": input.mounted_accessories_share_limit,
                ":covers_unattached_accessories": input.covers_unattached_accessories,
                ":covers_every_storage_location": input.covers_every_storage_location,
                ":effective_start_date": input.effective_start_date,
                ":effective_end_date": input.effective_end_date,
            },
        )
        .map_err(CommandError::from_db)?;
        let id = conn.last_insert_rowid();
        save_locations(conn, id, input)?;
        Ok(id)
        })
        .and_then(|id| get_policy(conn, id))
    }

    pub fn update_policy(
        conn: &Connection,
        id: i64,
        input: &InsurancePolicyInput,
    ) -> Result<InsurancePolicy, CommandError> {
        validate_insurance_policy_input(input)?;
        check_name_unique(conn, Some(id), &input.name)?;
        check_locations(conn, input)?;
        check_blanket_overlap(conn, Some(id), input)?;
        // The policy and its locations stand or fall together.
        crate::services::mounts::atomically(conn, || {
            let updated = conn
                .execute(
                    "UPDATE insurance_policies SET
                    name = :name,
                    policy_number = :policy_number,
                    insurance_company = :insurance_company,
                    company_contact = :company_contact,
                    agent_name = :agent_name,
                    agent_contact = :agent_contact,
                    notes = :notes,
                    blanket_coverage_limit = :blanket_coverage_limit,
                    limit_per_record = :limit_per_record,
                    mounted_accessories_share_limit = :mounted_accessories_share_limit,
                    covers_unattached_accessories = :covers_unattached_accessories,
                    covers_every_storage_location = :covers_every_storage_location,
                    effective_start_date = :effective_start_date,
                    effective_end_date = :effective_end_date,
                    updated_at = datetime('now')
                WHERE id = :id",
                    named_params! {
                        ":id": id,
                        ":name": input.name,
                        ":policy_number": input.policy_number,
                        ":insurance_company": input.insurance_company,
                        ":company_contact": input.company_contact,
                        ":agent_name": input.agent_name,
                        ":agent_contact": input.agent_contact,
                        ":notes": input.normalized_notes(),
                        ":blanket_coverage_limit": input.blanket_coverage_limit,
                        ":limit_per_record": input.limit_per_record,
                        ":mounted_accessories_share_limit": input.mounted_accessories_share_limit,
                        ":covers_unattached_accessories": input.covers_unattached_accessories,
                        ":covers_every_storage_location": input.covers_every_storage_location,
                        ":effective_start_date": input.effective_start_date,
                        ":effective_end_date": input.effective_end_date,
                    },
                )
                .map_err(CommandError::from_db)?;

            if updated == 0 {
                return Err(CommandError::not_found("No insurance policy was found with that id."));
            }
            save_locations(conn, id, input)
        })?;
        get_policy(conn, id)
    }

    pub fn get_policy_deletion_impact(
        conn: &Connection,
        id: i64,
    ) -> Result<PolicyDeletionImpact, CommandError> {
        get_policy(conn, id)?;
        let context = load_context(conn)?;
        let status = context
            .policies
            .get(&id)
            .ok_or_else(|| CommandError::new("INTERNAL_ERROR", "An unexpected error occurred."))?;

        let mut stmt = conn
            .prepare(
                "SELECT 0, f.id, f.make, f.model, f.nickname, t.name, f.serial_number, f.status,
                        f.storage_location_id
                 FROM firearms f JOIN firearm_types t ON t.id = f.firearm_type_id
                 WHERE f.insurance_policy_id = :id AND f.status = 'active'
                 UNION ALL
                 SELECT 1, a.id, a.make, a.model, NULL, k.name, a.serial_number, a.status,
                        a.storage_location_id
                 FROM accessories a JOIN accessory_kinds k ON k.id = a.accessory_kind_id
                 WHERE a.insurance_policy_id = :id AND a.status = 'active'
                 ORDER BY 3, 4, 1, 2",
            )
            .map_err(CommandError::from_db)?;
        let (scheduled_records, scheduled_places): (Vec<RecordLabel>, Vec<Option<i64>>) = stmt
            .query_map(named_params! { ":id": id }, |row| {
                let record_id = row.get(1)?;
                Ok((
                    RecordLabel {
                        record: match row.get::<_, i64>(0)? {
                            0 => RecordRef::Firearm(record_id),
                            _ => RecordRef::Accessory(record_id),
                        },
                        make: row.get(2)?,
                        model: row.get(3)?,
                        nickname: row.get(4)?,
                        type_name: row.get(5)?,
                        serial_number: row.get(6)?,
                        status: row.get::<_, FirearmStatus>(7)?,
                    },
                    row.get::<_, Option<i64>>(8)?,
                ))
            })
            .map_err(CommandError::from_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(CommandError::from_db)?
            .into_iter()
            .unzip();

        let in_force = context.blanket_of(id);
        // 029 FR-010: what becomes of the records left unscheduled depends on
        // whether another unscheduled policy in force applies at each one's place.
        let elsewhere = |place: Option<i64>| {
            context
                .in_force
                .iter()
                .any(|(policy, applies)| *policy != id && applies.applies_at(place))
        };
        let outcome = if scheduled_places.is_empty() {
            if context.in_force.keys().any(|policy| *policy != id) {
                "blanket"
            } else {
                "uninsured"
            }
        } else {
            match scheduled_places.iter().filter(|place| elsewhere(**place)).count() {
                0 => "uninsured",
                n if n == scheduled_places.len() => "blanket",
                _ => "mixed",
            }
        };
        let mut other_policies: Vec<OtherPolicy> = context
            .policies
            .values()
            .filter(|p| p.id != id)
            .map(|p| OtherPolicy { id: p.id, name: p.name.clone(), is_expired: p.is_expired })
            .collect();
        other_policies.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let document_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM document_attachments WHERE policy_id = :id",
                named_params! { ":id": id },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;

        Ok(PolicyDeletionImpact {
            is_expired: status.is_expired,
            is_blanket_in_force: context.in_force.contains_key(&id),
            scheduled_counts: RecordCounts::of(scheduled_records.iter().map(|label| label.record)),
            scheduled_records,
            blanket_counts: in_force.map_or_else(RecordCounts::default, |b| RecordCounts {
                firearms: b.firearm_count as usize,
                accessories: b.accessory_count as usize,
            }),
            unschedule_outcome: outcome,
            other_policies,
            document_count: document_count as usize,
        })
    }

    /// Deletes a policy, first resolving the firearms scheduled under it
    /// (001 FR-034), all in one transaction: an error anywhere leaves everything
    /// as it was. A deletion that leaves active scheduled firearms unresolved
    /// is refused, so no firearm is ever silently un-insured; the foreign key
    /// stays `ON DELETE RESTRICT` as a backstop. Disposed firearms aren't
    /// insured, so they never block a deletion and are cleared along with it.
    pub fn delete_policy(
        conn: &Connection,
        id: i64,
        confirmed: bool,
        resolution: Option<&ScheduledFirearmsAction>,
    ) -> Result<DeletePolicyResult, CommandError> {
        if !confirmed {
            return Err(CommandError::new(
                "CONFIRMATION_REQUIRED",
                "Deletion must be explicitly confirmed.",
            ));
        }
        let impact = get_policy_deletion_impact(conn, id)?;
        let active = impact.scheduled_counts;

        let tx = conn.unchecked_transaction().map_err(CommandError::from_db)?;
        let (mut moved_count, mut unscheduled_count) = (0, 0);
        match resolution {
            None if active.total() > 0 => {
                return Err(CommandError::new(
                    "POLICY_HAS_FIREARMS",
                    format!(
                        "This policy still covers {}. Move them to another policy, or leave \
                         them unscheduled, before deleting it.",
                        active.describe()
                    ),
                ));
            }
            Some(ScheduledFirearmsAction::Move { target_policy_id }) => {
                if *target_policy_id == id || get_policy(conn, *target_policy_id).is_err() {
                    return Err(CommandError::new(
                        "VALIDATION_ERROR",
                        format!("Choose another existing policy to move the {} to.", active.noun()),
                    ));
                }
                for table in ["firearms", "accessories"] {
                    moved_count += conn
                        .execute(
                            &format!(
                                "UPDATE {table} SET insurance_policy_id = :target,
                                    updated_at = datetime('now')
                                 WHERE insurance_policy_id = :id"
                            ),
                            named_params! { ":target": target_policy_id, ":id": id },
                        )
                        .map_err(CommandError::from_db)?;
                }
            }
            resolution => {
                if let Some(ScheduledFirearmsAction::Unschedule { confirm_unschedule }) = resolution
                    && !impact.is_expired
                    && active.total() > 0
                    && *confirm_unschedule != Some(true)
                {
                    let outcome = match impact.unschedule_outcome {
                        "blanket" => "left to the unscheduled coverage in force",
                        "mixed" => {
                            "left to the unscheduled coverage in force where it applies, and \
                             otherwise uninsured"
                        }
                        _ => "uninsured",
                    };
                    return Err(CommandError::new(
                        "VALIDATION_ERROR",
                        format!(
                            "Leaving {} unscheduled removes their scheduled coverage; they \
                             would be {outcome}. Confirm to continue.",
                            active.describe()
                        ),
                    ));
                }
                for table in ["firearms", "accessories"] {
                    unscheduled_count += conn
                        .execute(
                            &format!(
                                "UPDATE {table} SET insurance_policy_id = NULL,
                                    scheduled_coverage_amount = NULL, updated_at = datetime('now')
                                 WHERE insurance_policy_id = :id"
                            ),
                            named_params! { ":id": id },
                        )
                        .map_err(CommandError::from_db)?;
                }
            }
        }

        // ON DELETE CASCADE takes the policy's documents with it (019 FR-005).
        conn.execute("DELETE FROM insurance_policies WHERE id = :id", named_params! { ":id": id })
            .map_err(CommandError::from_db)?;
        tx.commit().map_err(CommandError::from_db)?;
        // Its words were in the policy search index, and its documents' names
        // in the document-names index: merge them and return the space,
        // leaving none of them behind, as deleting a firearm does
        // (019 research.md §4; 024 FR-012).
        crate::db::reclaim_deleted_record(conn);
        Ok(DeletePolicyResult { deleted: true, moved_count, unscheduled_count })
    }

    /// Schedules a firearm under `policy_id` with its own amount, or, with
    /// `None`, unschedules it: it is then covered by the blanket policy in
    /// force (001 FR-036). There is no per-firearm blanket assignment.
    pub fn assign_firearm_coverage(
        conn: &Connection,
        firearm_id: i64,
        policy_id: Option<i64>,
        scheduled_coverage_amount: Option<i64>,
    ) -> Result<Firearm, CommandError> {
        let current = firearms::ops::get_firearm(conn, firearm_id)?;
        if let Some(policy_id) = policy_id {
            get_policy(conn, policy_id)?;
        }
        let input = crate::models::firearm::FirearmInput {
            insurance_policy_id: policy_id,
            // Unscheduling clears the amount along with the policy.
            scheduled_coverage_amount: policy_id.and(scheduled_coverage_amount),
            ..crate::models::firearm::FirearmInput::from(&current)
        };
        // Never touches an identifying field, so 002 FR-009's warning never
        // applies here (002 research.md §5); `confirmed_warnings: true` skips it.
        firearms::ops::update_firearm(conn, firearm_id, &input, true)
    }

    /// [`assign_firearm_coverage`] for an accessory (006 FR-009).
    pub fn assign_accessory_coverage(
        conn: &Connection,
        accessory_id: i64,
        policy_id: Option<i64>,
        scheduled_coverage_amount: Option<i64>,
    ) -> Result<Accessory, CommandError> {
        let current = accessories::ops::get_accessory(conn, accessory_id)?.accessory;
        if let Some(policy_id) = policy_id {
            get_policy(conn, policy_id)?;
        }
        let input = crate::models::accessory::AccessoryInput {
            insurance_policy_id: policy_id,
            // Unscheduling clears the amount along with the policy.
            scheduled_coverage_amount: policy_id.and(scheduled_coverage_amount),
            ..crate::models::accessory::AccessoryInput::from(&current)
        };
        accessories::ops::update_accessory(conn, accessory_id, &input)
    }

    pub fn get_value_summary(conn: &Connection) -> Result<ValueSummary, CommandError> {
        valuation::get_value_summary(conn)
    }
}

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
