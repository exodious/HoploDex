//! Pure business logic behind 001 FR-016/017/024/028/036's under/uninsured and
//! policy-expiry rules. Coverage is implicit: a firearm is either
//! individually scheduled under a policy (with its own amount) or covered by
//! the blanket policy in force on the day, which is computed from policy dates
//! and never stored per firearm (001 research.md §9: no direct SQL beyond the
//! loads below; the warning decision is a plain function over the loaded
//! [`InsuranceContext`], testable without the IPC layer).

use std::collections::{BTreeSet, HashMap, HashSet};

use jiff::civil::Date;
use rusqlite::Connection;
use serde::Serialize;

use crate::commands::CommandError;
use crate::models::record::RecordRef;
use crate::models::rules::{MAX_TOTAL_DOLLARS, saturating_add, saturating_total};
use crate::services::mounts::MountGraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InsuranceWarning {
    None,
    Uninsured,
    UnderInsured,
    /// 026 FR-018: under unscheduled coverage whose limit per record isn't
    /// recorded, so it can't be called covered.
    LimitNotRecorded,
    /// 029 FR-014: under unscheduled coverage that doesn't say where it
    /// applies (a policy from before storage locations), so it can't be
    /// called covered. It comes after [`InsuranceWarning::LimitNotRecorded`].
    LocationsNotRecorded,
}

/// One policy's derived status as of a day (001 data-model.md, "Derived
/// status"). `is_*` are facts about the dates; the `*_warning` flags are what
/// the user is warned about, which 001 FR-028 suppresses for a blanket policy
/// that has been renewed or replaced.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyStatus {
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub is_blanket: bool,
    pub is_in_force: bool,
    pub is_expired: bool,
    pub is_expiring_soon: bool,
    pub expiring_warning: bool,
    pub expired_warning: bool,
}

/// 029 FR-007: where a policy's unscheduled coverage applies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Where {
    /// `Some(true)` every location, `Some(false)` only `locations`, `None` not
    /// recorded, which is worked out as every location (029 FR-014).
    pub every: Option<bool>,
    pub locations: BTreeSet<i64>,
}

impl Where {
    /// Whether it applies at a location, `None` being no location.
    pub fn applies_at(&self, location: Option<i64>) -> bool {
        match self.every {
            Some(false) => location.is_some_and(|id| self.locations.contains(&id)),
            _ => true,
        }
    }

    /// Whether it applies at every location, and at records with none.
    pub fn is_everywhere(&self) -> bool {
        self.every != Some(false)
    }
}

/// The blanket policy in force on the day, with what its unscheduled coverage
/// covers: every active firearm and accessory that is not individually
/// scheduled (006 FR-009), less the unattached accessories when it doesn't
/// cover those (026 FR-006).
#[derive(Debug, Clone)]
pub struct BlanketInForce {
    pub policy_id: i64,
    pub policy_name: String,
    pub limit: i64,
    /// The covered records' combined value.
    pub total: i64,
    /// 026 FR-005: the same, with each record or group counted only up to the
    /// limit per record.
    pub counted: i64,
    pub firearm_count: i64,
    pub accessory_count: i64,
    /// 026 FR-001: `None` when it isn't recorded.
    pub limit_per_record: Option<i64>,
    pub mounted_accessories_share_limit: bool,
    pub covers_unattached_accessories: bool,
    /// 029 FR-007: where it applies; every record at one of those places is
    /// counted here, and no other.
    pub applies: Where,
    /// What is worth more than the limit per record, largest shortfall first.
    pub over: Vec<OverLimit>,
    /// Every record in `over`.
    over_records: HashSet<RecordRef>,
    /// The unscheduled accessories it doesn't cover (026 FR-006).
    pub excluded: HashSet<RecordRef>,
}

impl BlanketInForce {
    /// 026 FR-005: what it leaves missing, no dollar counted twice.
    pub fn shortfall(&self) -> i64 {
        self.total - self.limit.min(self.counted)
    }

    /// Whether what counts toward its limit is more than the limit.
    pub fn is_over_limit(&self) -> bool {
        self.counted > self.limit
    }
}

/// A record, or under **Together** a firearm and the accessories mounted on
/// it, worth more than the limit per record (026 FR-004).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverLimit {
    /// The group's firearm, or the record itself.
    pub record: RecordRef,
    /// Every record in it with a value above 0, `record` first if it has one.
    pub members: Vec<RecordRef>,
    pub value: i64,
    pub short: i64,
}

/// Everything needed to evaluate any firearm's coverage, loaded once per
/// `list_firearms`/`get_value_summary` call rather than per firearm, to stay
/// within the 500ms/10k-record budget (Principle IV).
#[derive(Debug, Clone)]
pub struct InsuranceContext {
    pub policies: HashMap<i64, PolicyStatus>,
    /// 029 FR-009: the unscheduled policies that cover something today, by
    /// name. Each covers the records at the places `covering` gives it.
    pub blankets: Vec<BlanketInForce>,
    /// 029 FR-009: for each location, and `None` for no location, the index in
    /// `blankets` of the policy covering it. A place with no entry has none.
    pub covering: HashMap<Option<i64>, usize>,
    /// Where each unscheduled policy in force today applies, covering or not.
    pub in_force: HashMap<i64, Where>,
}

impl InsuranceContext {
    /// The unscheduled policy covering records at `location` today.
    pub fn blanket_at(&self, location: Option<i64>) -> Option<&BlanketInForce> {
        self.covering.get(&location).map(|&index| &self.blankets[index])
    }

    /// The covering entry for a policy, when it covers anything today.
    pub fn blanket_of(&self, policy_id: i64) -> Option<&BlanketInForce> {
        self.blankets.iter().find(|b| b.policy_id == policy_id)
    }
}

struct PolicyDates {
    id: i64,
    name: String,
    blanket_limit: Option<i64>,
    terms: UnscheduledTerms,
    applies: Where,
    start: Date,
    end: Date,
}

/// 026 FR-001, FR-002: what goes with a policy's unscheduled coverage.
#[derive(Debug, Clone, Copy)]
struct UnscheduledTerms {
    limit_per_record: Option<i64>,
    share: bool,
    covers_unattached: bool,
}

fn parse_date(text: &str) -> Option<Date> {
    use crate::services::review_dates::parse_day;
    parse_day(text, "%Y-%m-%d").or_else(|| {
        // A signed year of five digits or more, which chrono let in before
        // #197, is past jiff's ±9999: it reads as the last or first day, so
        // the policy keeps its status and its place in the list.
        let (sign, rest) = text.split_at_checked(1)?;
        let year = rest.split('-').next()?;
        let month_and_day = parse_day(&format!("2000{}", &rest[year.len()..]), "%Y-%m-%d");
        let far = year.len() > 4 && year.bytes().all(|b| b.is_ascii_digit());
        match sign {
            "+" if far && month_and_day.is_some() => Some(Date::MAX),
            "-" if far && month_and_day.is_some() => Some(Date::MIN),
            _ => None,
        }
    })
}

pub fn load_context(conn: &Connection) -> Result<InsuranceContext, CommandError> {
    load_context_as_of(conn, crate::services::review_dates::today())
}

/// [`load_context`] for an explicit "today", so boundary days and expiry
/// can be exercised exactly.
pub fn load_context_as_of(
    conn: &Connection,
    today: Date,
) -> Result<InsuranceContext, CommandError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, blanket_coverage_limit, effective_start_date, effective_end_date,
                    limit_per_record, mounted_accessories_share_limit, covers_unattached_accessories,
                    covers_every_storage_location
             FROM insurance_policies",
        )
        .map_err(CommandError::from_db)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                UnscheduledTerms {
                    limit_per_record: row.get(5)?,
                    share: row.get::<_, Option<bool>>(6)? == Some(true),
                    // Only the upgrade's own value, "not covered", can be
                    // read as missing.
                    covers_unattached: row.get::<_, Option<bool>>(7)? == Some(true),
                },
                row.get::<_, Option<bool>>(8)?,
            ))
        })
        .map_err(CommandError::from_db)?;

    let mut listed = HashMap::<i64, BTreeSet<i64>>::new();
    let mut stmt = conn
        .prepare("SELECT policy_id, storage_location_id FROM insurance_policy_storage_locations")
        .map_err(CommandError::from_db)?;
    for pair in stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))
        .map_err(CommandError::from_db)?
    {
        let (policy, location) = pair.map_err(CommandError::from_db)?;
        listed.entry(policy).or_default().insert(location);
    }

    let mut policies = Vec::new();
    for row in rows {
        let (id, name, blanket_limit, start, end, terms, every) =
            row.map_err(CommandError::from_db)?;
        // Dates are validated on write; a row that somehow isn't parseable
        // can't be placed in time, so it takes no part in coverage.
        if let (Some(start), Some(end)) = (parse_date(&start), parse_date(&end)) {
            let applies = Where { every, locations: listed.remove(&id).unwrap_or_default() };
            policies.push(PolicyDates { id, name, blanket_limit, terms, applies, start, end });
        }
    }

    let statuses: HashMap<i64, PolicyStatus> =
        policies.iter().map(|p| (p.id, status_of(p, &policies, today))).collect();

    // 029 FR-009: for each place, the unscheduled policy in force that applies
    // there. On a shared boundary day the later-starting one is in force.
    let in_force: Vec<&PolicyDates> = policies
        .iter()
        .filter(|p| p.blanket_limit.is_some() && p.start <= today && today <= p.end)
        .collect();
    let mut places: Vec<Option<i64>> = vec![None];
    let mut stmt = conn
        .prepare("SELECT id FROM storage_locations ORDER BY id")
        .map_err(CommandError::from_db)?;
    for id in stmt.query_map([], |row| row.get::<_, i64>(0)).map_err(CommandError::from_db)? {
        places.push(Some(id.map_err(CommandError::from_db)?));
    }
    let mut covering_policy: HashMap<Option<i64>, i64> = HashMap::new();
    for place in &places {
        if let Some(policy) =
            in_force.iter().filter(|p| p.applies.applies_at(*place)).max_by_key(|p| (p.start, p.id))
        {
            covering_policy.insert(*place, policy.id);
        }
    }

    // The covering policies, by name, each worked out over its own records.
    let mut covering_ids: Vec<&PolicyDates> = in_force
        .iter()
        .copied()
        .filter(|p| covering_policy.values().any(|id| *id == p.id))
        .collect();
    covering_ids.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut blankets = Vec::new();
    let mut covering = HashMap::new();
    if !covering_ids.is_empty() {
        let firearms = unscheduled_active(conn, "firearms")?;
        let accessories = unscheduled_active(conn, "accessories")?;
        // One scan of the mounts, only when an answer depends on them.
        let graph = covering_ids
            .iter()
            .any(|p| {
                (p.terms.share && p.terms.limit_per_record.is_some()) || !p.terms.covers_unattached
            })
            .then(|| MountGraph::load(conn))
            .transpose()?;
        for policy in covering_ids {
            let mine = |records: &[(i64, i64, Option<i64>)]| -> Vec<(i64, i64)> {
                records
                    .iter()
                    .filter(|(_, _, place)| covering_policy.get(place) == Some(&policy.id))
                    .map(|(id, value, _)| (*id, *value))
                    .collect()
            };
            let index = blankets.len();
            for (place, id) in &covering_policy {
                if *id == policy.id {
                    covering.insert(*place, index);
                }
            }
            blankets.push(unscheduled_coverage(
                policy,
                policy.blanket_limit.unwrap_or(0).min(MAX_TOTAL_DOLLARS),
                mine(&firearms),
                mine(&accessories),
                graph.as_ref(),
            ));
        }
    }

    Ok(InsuranceContext {
        policies: statuses,
        blankets,
        covering,
        in_force: in_force.iter().map(|p| (p.id, p.applies.clone())).collect(),
    })
}

/// 026 FR-003 to FR-007: what `policy`'s unscheduled coverage covers of the
/// records at the places it covers, and what is over its two limits. `firearms`
/// and `accessories` are those records' ids and values; `graph` is the mounts,
/// when the terms need them.
fn unscheduled_coverage(
    policy: &PolicyDates,
    limit: i64,
    firearms: Vec<(i64, i64)>,
    accessories: Vec<(i64, i64)>,
    graph: Option<&MountGraph>,
) -> BlanketInForce {
    let terms = policy.terms;
    let firearms = firearms.into_iter().map(|(id, value)| (RecordRef::Firearm(id), value));
    let accessories = accessories.into_iter().map(|(id, value)| (RecordRef::Accessory(id), value));
    let shared = terms.share && terms.limit_per_record.is_some();
    // 026 FR-007: the nearest firearm up an accessory's chain of mounts, which
    // is at most `MAX_MOUNT_DEPTH` long.
    let firearm_under = |record: RecordRef| {
        graph.and_then(|graph| {
            graph.chain(record).into_iter().find(|host| matches!(host, RecordRef::Firearm(_)))
        })
    };

    // The covered records in units, each under the record that heads it: the
    // record itself, or under Together an accessory's covered firearm.
    let mut covered: Vec<(RecordRef, i64)> = firearms.collect();
    let covered_firearms: HashSet<RecordRef> = covered.iter().map(|(record, _)| *record).collect();
    let firearm_count = covered.len();
    let mut excluded = HashSet::new();
    let mut hosts: HashMap<RecordRef, RecordRef> = HashMap::new();
    for (record, value) in accessories {
        let firearm = firearm_under(record);
        if !terms.covers_unattached && firearm.is_none() {
            excluded.insert(record);
            continue;
        }
        if shared && let Some(firearm) = firearm.filter(|f| covered_firearms.contains(f)) {
            hosts.insert(record, firearm);
        }
        covered.push((record, value));
    }

    let total = saturating_total(covered.iter().map(|(_, value)| *value));
    // Firearms come first in `covered`, so a group's firearm opens it.
    let mut units: Vec<(RecordRef, Vec<(RecordRef, i64)>)> = Vec::new();
    let mut unit_of: HashMap<RecordRef, usize> = HashMap::new();
    for &(record, value) in &covered {
        let head = hosts.get(&record).copied().unwrap_or(record);
        let at = *unit_of.entry(head).or_insert_with(|| {
            units.push((head, Vec::new()));
            units.len() - 1
        });
        units[at].1.push((record, value));
    }

    let mut counted = 0i64;
    let mut over = Vec::new();
    let mut over_records = HashSet::new();
    for (record, members) in units {
        let value = saturating_total(members.iter().map(|(_, value)| *value));
        let cap = terms.limit_per_record.unwrap_or(i64::MAX);
        counted = saturating_add(counted, value.min(cap));
        if value > cap {
            let members: Vec<RecordRef> = members
                .into_iter()
                .filter(|(_, value)| *value > 0)
                .map(|(member, _)| member)
                .collect();
            over_records.extend(members.iter().copied());
            over.push(OverLimit { record, members, value, short: value - cap });
        }
    }
    // Stable, so equal shortfalls keep the records' order.
    over.sort_by_key(|unit| std::cmp::Reverse(unit.short));

    BlanketInForce {
        policy_id: policy.id,
        policy_name: policy.name.clone(),
        limit,
        total,
        counted,
        firearm_count: count(firearm_count),
        accessory_count: count(covered.len() - firearm_count),
        limit_per_record: terms.limit_per_record,
        mounted_accessories_share_limit: terms.share,
        covers_unattached_accessories: terms.covers_unattached,
        applies: policy.applies.clone(),
        over,
        over_records,
        excluded,
    }
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The id, value and storage location of each of a table's active records that
/// no policy schedules. `table` is one of the two fixed table names, never user input.
///
/// The values are added here, not with SQL's `SUM`: SQLite raises an integer
/// overflow error when a sum leaves 64 bits, which would fail every listing
/// that needs the blanket total (#67). [`saturating_total`] cannot fail, so
/// oversized rows from an older database only make the total saturate.
fn unscheduled_active(
    conn: &Connection,
    table: &str,
) -> Result<Vec<(i64, i64, Option<i64>)>, CommandError> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT id, COALESCE(estimated_value, 0), storage_location_id
             FROM {table} WHERE status = 'active' AND insurance_policy_id IS NULL ORDER BY id"
        ))
        .map_err(CommandError::from_db)?;
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(CommandError::from_db)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(CommandError::from_db)
}

fn status_of(policy: &PolicyDates, all: &[PolicyDates], today: Date) -> PolicyStatus {
    let is_in_force = policy.start <= today && today <= policy.end;
    let is_expired = policy.end < today;
    let is_expiring_soon = !is_expired && (policy.end - today).get_days() <= 30;

    // 001 FR-028: a blanket policy's lapse doesn't warrant a warning when others
    // take over. An expiring warning is suppressed while successors start no
    // later than the day after this one ends (no gap); an expired one once any
    // later-starting policies exist (history). 029 research.md §3: the
    // successors must take over every place it applies at. One that applies at
    // every location is taken over only by another that does, since only that
    // covers records with no location; one limited to chosen locations, when
    // each of them has a successor applying there.
    let is_blanket = policy.blanket_limit.is_some();
    let taken_over = |latest_start: Option<Date>| {
        is_blanket && {
            let successors = || {
                all.iter().filter(move |other| {
                    other.blanket_limit.is_some()
                        && other.id != policy.id
                        && other.start > policy.start
                        && latest_start.is_none_or(|day| other.start <= day)
                })
            };
            if policy.applies.is_everywhere() {
                successors().any(|s| s.applies.is_everywhere())
            } else {
                policy
                    .applies
                    .locations
                    .iter()
                    .all(|place| successors().any(|s| s.applies.applies_at(Some(*place))))
            }
        }
    };
    // A policy ending on jiff's last day, 9999-12-31, has no day after it:
    // every successor then starts by then.
    let seamless_successor = taken_over(policy.end.tomorrow().ok());
    let any_successor = taken_over(None);

    PolicyStatus {
        id: policy.id,
        name: policy.name.clone(),
        is_blanket,
        is_in_force,
        is_expired,
        is_expiring_soon,
        expiring_warning: is_expiring_soon && !seamless_successor,
        expired_warning: is_expired && !any_successor,
    }
}

/// The single source of truth for a record's insurance-warning flag (a
/// firearm's or an accessory's), shared by `list_firearms`, `list_accessories`
/// and `get_value_summary` so the browse views and the value summary never
/// disagree.
pub fn record_warning(
    record: RecordRef,
    estimated_value: Option<i64>,
    insurance_policy_id: Option<i64>,
    scheduled_coverage_amount: Option<i64>,
    storage_location_id: Option<i64>,
    ctx: &InsuranceContext,
) -> InsuranceWarning {
    // Edge Case: no value set is not itself a warning condition.
    let value = match estimated_value {
        Some(v) if v > 0 => v,
        _ => return InsuranceWarning::None,
    };

    match insurance_policy_id {
        // Individually scheduled (001 FR-024): its own amount against its value.
        // An expired policy overrides otherwise-sufficient coverage
        // (001 US3-8).
        Some(policy_id) => match ctx.policies.get(&policy_id) {
            None => InsuranceWarning::Uninsured,
            Some(policy) if policy.is_expired => InsuranceWarning::Uninsured,
            Some(_) if scheduled_coverage_amount.unwrap_or(0) < value => {
                InsuranceWarning::UnderInsured
            }
            Some(_) => InsuranceWarning::None,
        },
        // Unscheduled: covered by the blanket policy in force (001 FR-036),
        // unless it doesn't cover this accessory (026 FR-006). Over the limit
        // per record, or with the counted total over the shared limit (026
        // FR-003, FR-005; 001 FR-017), it is under-insured whatever else is
        // unknown; with the limit per record unrecorded it can't be called
        // covered (026 FR-018). Uninsured when no policy is in force.
        // 029 FR-009: the policy covering the record's location; none covers a
        // location no policy in force applies at, nor a record with no
        // location unless a policy applies at every location.
        None => match ctx.blanket_at(storage_location_id) {
            None => InsuranceWarning::Uninsured,
            Some(blanket) if blanket.excluded.contains(&record) => InsuranceWarning::Uninsured,
            Some(blanket) if blanket.over_records.contains(&record) || blanket.is_over_limit() => {
                InsuranceWarning::UnderInsured
            }
            Some(blanket) if blanket.limit_per_record.is_none() => {
                InsuranceWarning::LimitNotRecorded
            }
            // 029 FR-014: worked out as every location, never called covered.
            Some(blanket) if blanket.applies.every.is_none() => {
                InsuranceWarning::LocationsNotRecorded
            }
            Some(_) => InsuranceWarning::None,
        },
    }
}
