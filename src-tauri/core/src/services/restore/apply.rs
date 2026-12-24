//! Writing what the user chose back (031 FR-014 to FR-016, FR-021, FR-024,
//! 031 FR-025; 031 research.md §5). Everything runs in one savepoint through the same
//! functions that save a record, a policy, a photo's or document's limits and a
//! mount, so a restore can't save what the form would refuse, and a refusal or
//! a stop leaves nothing of it.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, named_params};
use serde_json::Value;

use super::compare::{
    Action, Plan, Resolve, Standing, id_by_uid, locations_by_id, mark_locations_unrecorded,
    record_map, table, uid_of,
};
use crate::commands::{CommandError, accessories, firearms, insurance};
use crate::db::Cached;
use crate::models::accessory::AccessoryInput;
use crate::models::database::OperationKind;
use crate::models::firearm::FirearmInput;
use crate::models::insurance_policy::InsurancePolicyInput;
use crate::models::record::{DocumentOwner, RecordRef};
use crate::models::restore::{Answers, InsuranceAnswer, Kind, Mode, RestoreResult};
use crate::models::rules::{
    MAX_DOCUMENT_BYTES, MAX_DOCUMENTS_PER_RECORD, MAX_PHOTO_BYTES, MAX_PHOTOS_PER_RECORD,
};
use crate::services::attachments::{require_room, require_size, require_total_room};
use crate::services::mounts;

/// Applies the chosen keys of `plan`, after checking the choices.
pub fn apply(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
    answers: &Answers,
    cancel: &dyn Fn() -> bool,
) -> Result<RestoreResult, CommandError> {
    apply_with(conn, source, plan, chosen, answers, cancel, &|kind, uid| id_by_uid(conn, kind, uid))
}

/// [`apply`] with the way a source record's identifier is found here, as
/// [`super::compare::compare_with`] takes it (032 research.md §6).
pub fn apply_with(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
    answers: &Answers,
    cancel: &dyn Fn() -> bool,
    resolve: Resolve,
) -> Result<RestoreResult, CommandError> {
    check_choices(plan, chosen, answers)?;
    mounts::atomically(conn, || run(conn, source, plan, chosen, answers, cancel, resolve))
}

fn invalid(message: &str) -> CommandError {
    CommandError::validation(message, Default::default())
}

fn check_choices(
    plan: &Plan,
    chosen: &HashSet<String>,
    answers: &Answers,
) -> Result<(), CommandError> {
    if !plan.public.held_in_backup {
        return Err(CommandError::not_found("The backup doesn't hold that record."));
    }
    if let Some(reason) = &plan.public.refusal {
        return Err(invalid(reason));
    }
    let known: HashSet<&str> = plan.actions.iter().map(|(key, _)| key.as_str()).collect();
    if chosen.iter().any(|key| !known.contains(key.as_str())) {
        return Err(invalid("Choose from what the comparison shows, then try again."));
    }
    if plan.mode == Mode::Changed && chosen.is_empty() {
        return Err(invalid("Choose something to restore."));
    }
    if let Some(question) = &plan.public.insurance_question {
        let applies = plan.mode == Mode::Deleted || chosen.contains("coverage");
        if applies {
            match answers.insurance {
                None => return Err(invalid("Choose what to do about the insurance policy.")),
                Some(InsuranceAnswer::AlsoRestorePolicy) if !question.can_restore_policy => {
                    return Err(invalid(
                        question.reason.as_deref().unwrap_or("That policy can't be restored."),
                    ));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

fn record_ref(kind: Kind, id: i64) -> RecordRef {
    match kind {
        Kind::Accessory => RecordRef::Accessory(id),
        _ => RecordRef::Firearm(id),
    }
}

fn stopped() -> CommandError {
    CommandError::operation_stopped(OperationKind::RestoreRecords, None, None)
}

fn bump(counts: &mut BTreeMap<String, u64>, what: &str) {
    *counts.entry(what.to_owned()).or_default() += 1;
}

fn run(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
    answers: &Answers,
    cancel: &dyn Fn() -> bool,
    resolve: Resolve,
) -> Result<RestoreResult, CommandError> {
    let mut counts = BTreeMap::new();
    let deleted = plan.mode == Mode::Deleted;
    // The policy a coverage points at, made again first when the user said so.
    let coverage = if deleted || chosen.contains("coverage") {
        Some(coverage_target(conn, source, plan, answers, &mut counts)?)
    } else {
        None
    };
    let (id, owner) = match (plan.kind, plan.current_id) {
        (Kind::Policy, None) => {
            let id = restore_policy(conn, source, plan.backup_id, false, plan.by_name)?;
            bump(&mut counts, "policy");
            (id, DocumentOwner::Policy(id))
        }
        (Kind::Policy, Some(id)) => {
            change_policy(conn, source, plan, chosen, id)?;
            (id, DocumentOwner::Policy(id))
        }
        (kind, None) => {
            let id = bring_back(conn, source, plan, answers, coverage)?;
            (id, DocumentOwner::from(record_ref(kind, id)))
        }
        (kind, Some(id)) => {
            change_record(conn, source, plan, chosen, coverage, id)?;
            (id, DocumentOwner::from(record_ref(kind, id)))
        }
    };
    if chosen.iter().any(|key| key.starts_with("field:")) {
        bump(&mut counts, "fields");
    }
    let mut copied: HashMap<String, String> = HashMap::new();
    for (key, action) in &plan.actions {
        if !chosen.contains(key) {
            continue;
        }
        if cancel() {
            return Err(stopped());
        }
        match action {
            Action::Photo(photo) => {
                let (from, stored) = copy_photo(conn, source, *photo, owner, plan.fresh_uid)?;
                copied.insert(from, stored);
                bump(&mut counts, "photos");
            }
            Action::Document(document) => {
                copy_document(conn, source, *document, owner, plan.fresh_uid)?;
                bump(&mut counts, "documents");
            }
            Action::MountedItem(kind, uid) => {
                if let Some(item) = id_by_uid(conn, *kind, uid)? {
                    mounts::save_form_mount(
                        conn,
                        record_ref(*kind, item),
                        crate::models::firearm::FirearmStatus::Active,
                        Some(record_ref(plan.kind, id)),
                    )?;
                    bump(&mut counts, "mountedItems");
                }
            }
            Action::PolicyRecord(kind, record, amount) => {
                match kind {
                    Kind::Accessory => {
                        insurance::ops::assign_accessory_coverage(
                            conn,
                            *record,
                            Some(id),
                            *amount,
                        )?;
                    }
                    _ => {
                        insurance::ops::assign_firearm_coverage(conn, *record, Some(id), *amount)?;
                    }
                }
                bump(&mut counts, "policyRecords");
            }
            Action::Mount(_) if deleted => {
                // A deleted record's mount: the host is resolved now.
                if let Action::Mount(Some((kind, uid))) = action
                    && let Some(host) = resolve(*kind, uid)?
                    && mounts::is_active(conn, record_ref(*kind, host))?
                {
                    mounts::save_form_mount(
                        conn,
                        record_ref(plan.kind, id),
                        crate::models::firearm::FirearmStatus::Active,
                        Some(record_ref(*kind, host)),
                    )?;
                    bump(&mut counts, "mounts");
                }
            }
            Action::Mount(_) => bump(&mut counts, "mounts"),
            Action::Coverage => bump(&mut counts, "coverage"),
            Action::MainPhoto(_) | Action::Group(_) => {}
        }
    }
    if plan.kind != Kind::Policy {
        set_main_photo(conn, source, plan, chosen, &copied, id)?;
    }
    Ok(RestoreResult { record_id: id, kind: plan.kind, restored: counts })
}

/// The policy and amount a restored coverage takes (031 FR-021, FR-022).
fn coverage_target(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    answers: &Answers,
    counts: &mut BTreeMap<String, u64>,
) -> Result<(Option<i64>, Option<i64>), CommandError> {
    let Some(coverage) = &plan.coverage else { return Ok((None, None)) };
    Ok(match coverage.standing {
        Standing::Exists(policy) => (Some(policy), coverage.amount),
        Standing::GoneEnded => (None, None),
        Standing::GoneActive => match answers.insurance {
            Some(InsuranceAnswer::AlsoRestorePolicy) => {
                let policy =
                    restore_policy(conn, source, coverage.backup_policy, true, plan.by_name)?;
                bump(counts, "policy");
                (Some(policy), coverage.amount)
            }
            _ => (None, None),
        },
    })
}

/// Makes a policy that is gone again, as the same policy with its documents
/// (031 FR-016, FR-024).
pub(crate) fn restore_policy(
    conn: &Connection,
    source: &Connection,
    backup_policy: i64,
    with_documents: bool,
    by_name: bool,
) -> Result<i64, CommandError> {
    let mut map = record_map(source, Kind::Policy, backup_policy)?;
    let unrecorded = locations_by_id(conn, by_name.then_some(source), Kind::Policy, &mut map)?;
    let uid = uid_of(source, Kind::Policy, backup_policy)?.unwrap_or_default();
    let created_at = map.get("createdAt").cloned();
    let input: InsurancePolicyInput = serde_json::from_value(Value::Object(map)).map_err(|_| {
        CommandError::new("INTERNAL_ERROR", "A policy couldn't be read from the backup.")
    })?;
    let policy = insurance::ops::create_policy_with_uid(conn, &input, Some(&uid))?;
    if unrecorded {
        mark_locations_unrecorded(conn, policy.id)?;
    }
    if let Some(Value::String(created_at)) = created_at {
        conn.cached_execute(
            "UPDATE insurance_policies SET created_at = :at WHERE id = :id",
            named_params! { ":at": created_at, ":id": policy.id },
        )
        .map_err(CommandError::from_db)?;
    }
    // Restored along with a record, its documents come back with it; on its
    // own, the user chooses them.
    if with_documents {
        let documents: Vec<i64> = source
            .prepare_cached("SELECT id FROM document_attachments WHERE policy_id = :id ORDER BY id")
            .and_then(|mut stmt| {
                stmt.query_map(named_params! { ":id": backup_policy }, |row| row.get(0))?.collect()
            })
            .map_err(CommandError::from_db)?;
        for document in documents {
            copy_document(conn, source, document, DocumentOwner::Policy(policy.id), false)?;
        }
    }
    Ok(policy.id)
}

/// The columns of the changed groups, copied onto the current record.
fn overlay(plan: &Plan, chosen: &HashSet<String>) -> serde_json::Map<String, Value> {
    let mut map = plan.current.clone().unwrap_or_default();
    for (key, action) in &plan.actions {
        if let Action::Group(group) = action
            && chosen.contains(key)
        {
            for col in group.cols {
                map.insert(
                    (*col).to_owned(),
                    plan.backup.get(*col).cloned().unwrap_or(Value::Null),
                );
            }
        }
    }
    map
}

fn parse<T: serde::de::DeserializeOwned>(
    map: serde_json::Map<String, Value>,
) -> Result<T, CommandError> {
    serde_json::from_value(Value::Object(map)).map_err(|_| {
        CommandError::new("INTERNAL_ERROR", "A record couldn't be read from the backup.")
    })
}

fn set_coverage(
    map: &mut serde_json::Map<String, Value>,
    coverage: Option<(Option<i64>, Option<i64>)>,
) {
    if let Some((policy, amount)) = coverage {
        map.insert("insurancePolicyId".into(), policy.map_or(Value::Null, Value::from));
        map.insert("scheduledCoverageAmount".into(), amount.map_or(Value::Null, Value::from));
    }
}

/// A host to mount on, from a `Mount` action chosen.
fn chosen_mount(
    conn: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
) -> Result<Option<Option<RecordRef>>, CommandError> {
    for (key, action) in &plan.actions {
        if let Action::Mount(host) = action
            && chosen.contains(key)
        {
            return Ok(Some(match host {
                Some((kind, uid)) => id_by_uid(conn, *kind, uid)?.map(|id| record_ref(*kind, id)),
                None => None,
            }));
        }
    }
    Ok(None)
}

/// A deleted firearm or accessory, as the same record with its history.
fn bring_back(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    answers: &Answers,
    coverage: Option<(Option<i64>, Option<i64>)>,
) -> Result<i64, CommandError> {
    let mut map = plan.backup.clone();
    // Its storage location is the one here with the backup's uid, else none
    // (029 FR-016).
    locations_by_id(conn, plan.by_name.then_some(source), plan.kind, &mut map)?;
    set_coverage(&mut map, coverage);
    map.insert("mountedOn".into(), Value::Null);
    if let Some(nickname) = &answers.nickname {
        let nickname = nickname.trim();
        map.insert(
            "nickname".into(),
            if nickname.is_empty() { Value::Null } else { nickname.into() },
        );
    }
    let created_at = map.get("createdAt").and_then(Value::as_str).map(str::to_owned);
    let valued_on = map.get("valueUpdatedOn").and_then(Value::as_str).map(str::to_owned);
    let id = match plan.kind {
        Kind::Firearm => {
            let input: FirearmInput = parse(map)?;
            let uid = (!plan.fresh_uid).then_some(plan.uid.as_str());
            let excuse = firearms::ops::get_firearm(source, plan.backup_id)?;
            firearms::ops::create_firearm_excusing(conn, &input, true, uid, Some(&excuse))?.id
        }
        _ => {
            let input: AccessoryInput = parse(map)?;
            let uid = (!plan.fresh_uid).then_some(plan.uid.as_str());
            let excuse = accessories::ops::get_accessory(source, plan.backup_id)?.accessory;
            accessories::ops::create_accessory_excusing(conn, &input, uid, Some(&excuse))?.id
        }
    };
    // Its dates are the backup's, a value never dated included, though a new
    // record's save dates both (037 FR-007).
    conn.execute(
        &format!(
            "UPDATE {} SET created_at = coalesce(:at, created_at), value_updated_on = :valued
             WHERE id = :id",
            table(plan.kind)
        ),
        named_params! { ":at": created_at, ":valued": valued_on, ":id": id },
    )
    .map_err(CommandError::from_db)?;
    // Past dispositions come back with it (031 FR-016).
    let column = if plan.kind == Kind::Accessory { "accessory_id" } else { "firearm_id" };
    let history: Vec<(String, String, String, Option<i64>, String)> = source
        .prepare(&format!(
            "SELECT disposition_type, disposition_recipient, disposition_date, disposition_price,
                    reversed_at
             FROM disposition_history WHERE {column} = :id ORDER BY id"
        ))
        .and_then(|mut stmt| {
            stmt.query_map(named_params! { ":id": plan.backup_id }, |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
            })?
            .collect()
        })
        .map_err(CommandError::from_db)?;
    for (kind, recipient, date, price, reversed) in history {
        conn.execute(
            &format!(
                "INSERT INTO disposition_history (
                    {column}, disposition_type, disposition_recipient, disposition_date,
                    disposition_price, reversed_at
                ) VALUES (:id, :kind, :recipient, :date, :price, :reversed)"
            ),
            named_params! {
                ":id": id, ":kind": kind, ":recipient": recipient, ":date": date,
                ":price": price, ":reversed": reversed,
            },
        )
        .map_err(CommandError::from_db)?;
    }
    Ok(id)
}

/// A record that is there, with the chosen groups, coverage and mount of the
/// backup's.
fn change_record(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
    coverage: Option<(Option<i64>, Option<i64>)>,
    id: i64,
) -> Result<(), CommandError> {
    let mut map = overlay(plan, chosen);
    locations_by_id(conn, plan.by_name.then_some(source), plan.kind, &mut map)?;
    set_coverage(&mut map, coverage);
    if let Some(host) = chosen_mount(conn, plan, chosen)? {
        map.insert(
            "mountedOn".into(),
            host.map_or(Value::Null, |host| serde_json::to_value(host).unwrap_or(Value::Null)),
        );
    }
    // Turning a disposed record active keeps the disposition in its history,
    // as reversing it does.
    let current = plan.current.as_ref();
    let reversing = chosen.contains("field:status")
        && current.and_then(|c| c.get("status")).and_then(Value::as_str) == Some("disposed")
        && plan.backup.get("status").and_then(Value::as_str) == Some("active");
    if reversing && let Some(current) = current {
        keep_disposition(conn, plan.kind, id, current)?;
    }
    match plan.kind {
        Kind::Firearm => {
            let input: FirearmInput = parse(map)?;
            let mut excuse = firearms::ops::get_firearm(conn, id)?;
            let backup = firearms::ops::get_firearm(source, plan.backup_id)?;
            macro_rules! excuse {
                ($($field:ident),*) => {$(
                    if input.$field == backup.$field { excuse.$field = backup.$field.clone(); }
                )*};
            }
            excuse!(
                make,
                model,
                caliber,
                cartridge,
                registration_form,
                registered_to,
                acquisition_source
            );
            firearms::ops::update_firearm_excusing(conn, id, &input, true, Some(&excuse))?;
        }
        _ => {
            let input: AccessoryInput = parse(map)?;
            let mut excuse = accessories::ops::get_accessory(conn, id)?.accessory;
            let backup = accessories::ops::get_accessory(source, plan.backup_id)?.accessory;
            macro_rules! excuse {
                ($($field:ident),*) => {$(
                    if input.$field == backup.$field { excuse.$field = backup.$field.clone(); }
                )*};
            }
            excuse!(make, model, caliber, cartridge, acquisition_source);
            accessories::ops::update_accessory_excusing(conn, id, &input, Some(&excuse))?;
        }
    }
    Ok(())
}

fn keep_disposition(
    conn: &Connection,
    kind: Kind,
    id: i64,
    current: &serde_json::Map<String, Value>,
) -> Result<(), CommandError> {
    let text = |key: &str| current.get(key).and_then(Value::as_str).map(str::to_owned);
    let (Some(disposition), Some(recipient), Some(date)) =
        (text("dispositionType"), text("dispositionRecipient"), text("dispositionDate"))
    else {
        return Ok(());
    };
    let column = if kind == Kind::Accessory { "accessory_id" } else { "firearm_id" };
    conn.execute(
        &format!(
            "INSERT INTO disposition_history (
                {column}, disposition_type, disposition_recipient, disposition_date,
                disposition_price, reversed_at
            ) VALUES (:id, :kind, :recipient, :date, :price, datetime('now'))"
        ),
        named_params! {
            ":id": id, ":kind": disposition, ":recipient": recipient, ":date": date,
            ":price": current.get("dispositionPrice").and_then(Value::as_i64),
        },
    )
    .map_err(CommandError::from_db)?;
    Ok(())
}

fn change_policy(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
    id: i64,
) -> Result<(), CommandError> {
    let mut map = overlay(plan, chosen);
    let unrecorded = locations_by_id(conn, plan.by_name.then_some(source), Kind::Policy, &mut map)?;
    let input: InsurancePolicyInput = parse(map)?;
    insurance::ops::update_policy(conn, id, &input)?;
    if unrecorded {
        mark_locations_unrecorded(conn, id)?;
    }
    Ok(())
}

pub(crate) fn copy_photo(
    conn: &Connection,
    source: &Connection,
    backup_photo: i64,
    owner: DocumentOwner,
    fresh_uid: bool,
) -> Result<(String, String), CommandError> {
    let row = source
        .cached_row(
            "SELECT uid, original_bytes, original_filename, mime_type, thumbnail_bytes,
                    sort_order, created_at FROM photos WHERE id = :id",
            named_params! { ":id": backup_photo },
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Vec<u8>>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .map_err(CommandError::from_db)?;
    let (uid, bytes, name, mime, thumbnail, sort_order, created_at) = row;
    // A copy of a record that is here already can't take its photos' identifiers.
    let source_uid = uid.clone();
    let uid = if fresh_uid { crate::services::record_id::generate() } else { uid };
    require_room(conn, owner, "photos", "photos", MAX_PHOTOS_PER_RECORD)?;
    require_size("photo", bytes.len() as u64, MAX_PHOTO_BYTES)?;
    require_total_room(conn, owner, bytes.len() as u64)?;
    let (firearm, accessory, _) = owner.owner_columns();
    conn.cached_execute(
        "INSERT INTO photos (
            uid, firearm_id, accessory_id, original_bytes, original_filename, mime_type,
            thumbnail_bytes, sort_order, created_at
        ) VALUES (:uid, :firearm, :accessory, :bytes, :name, :mime, :thumbnail, :sort, :created)",
        named_params! {
            ":uid": uid, ":firearm": firearm, ":accessory": accessory, ":bytes": bytes,
            ":name": name, ":mime": mime, ":thumbnail": thumbnail, ":sort": sort_order,
            ":created": created_at,
        },
    )
    .map_err(CommandError::from_db)?;
    Ok((source_uid, uid))
}

pub(crate) fn copy_document(
    conn: &Connection,
    source: &Connection,
    backup_document: i64,
    owner: DocumentOwner,
    fresh_uid: bool,
) -> Result<(), CommandError> {
    let (uid, bytes, name, mime, created_at): (String, Vec<u8>, String, String, String) = source
        .cached_row(
            "SELECT uid, file_bytes, original_filename, mime_type, created_at
             FROM document_attachments WHERE id = :id",
            named_params! { ":id": backup_document },
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .map_err(CommandError::from_db)?;
    let uid = if fresh_uid { crate::services::record_id::generate() } else { uid };
    require_room(conn, owner, "document_attachments", "documents", MAX_DOCUMENTS_PER_RECORD)?;
    require_size("document", bytes.len() as u64, MAX_DOCUMENT_BYTES)?;
    require_total_room(conn, owner, bytes.len() as u64)?;
    let (firearm, accessory, policy) = owner.owner_columns();
    conn.cached_execute(
        "INSERT INTO document_attachments (
            uid, firearm_id, accessory_id, policy_id, file_bytes, original_filename, mime_type,
            created_at
        ) VALUES (:uid, :firearm, :accessory, :policy, :bytes, :name, :mime, :created)",
        named_params! {
            ":uid": uid, ":firearm": firearm, ":accessory": accessory, ":policy": policy,
            ":bytes": bytes, ":name": name, ":mime": mime, ":created": created_at,
        },
    )
    .map_err(CommandError::from_db)?;
    Ok(())
}

/// The main photo: the backup's, when chosen or when a deleted record brings
/// it back, else the first photo if the record has none (as adding one does).
fn set_main_photo(
    conn: &Connection,
    source: &Connection,
    plan: &Plan,
    chosen: &HashSet<String>,
    copied: &HashMap<String, String>,
    id: i64,
) -> Result<(), CommandError> {
    let table = table(plan.kind);
    let column = if plan.kind == Kind::Accessory { "accessory_id" } else { "firearm_id" };
    let wanted: Option<String> = if plan.mode == Mode::Deleted {
        source
            .query_row(
                &format!(
                    "SELECT p.uid FROM photos p JOIN {table} r ON r.thumbnail_photo_id = p.id
                     WHERE r.id = :id"
                ),
                named_params! { ":id": plan.backup_id },
                |row| row.get(0),
            )
            .optional()
            .map_err(CommandError::from_db)?
    } else {
        plan.actions.iter().find_map(|(key, action)| match action {
            Action::MainPhoto(uid) if chosen.contains(key) => Some(uid.clone()),
            _ => None,
        })
    };
    if let Some(uid) = wanted {
        let uid = copied.get(&uid).unwrap_or(&uid);
        conn.execute(
            &format!(
                "UPDATE {table} SET thumbnail_photo_id = (
                     SELECT id FROM photos WHERE uid = :uid AND {column} = :id)
                 WHERE id = :id AND EXISTS (
                     SELECT 1 FROM photos WHERE uid = :uid AND {column} = :id)"
            ),
            named_params! { ":uid": uid, ":id": id },
        )
        .map_err(CommandError::from_db)?;
    }
    conn.execute(&first_photo_sql(table, column), named_params! { ":id": id })
        .map_err(CommandError::from_db)?;
    Ok(())
}

/// Makes a record's first photo its main one when it has none. The sort order comes
/// from the owner's index, never the row, where it follows the original
/// (0011_photo_list_indexes.sql; `query_plan_test`).
pub fn first_photo_sql(table: &str, column: &str) -> String {
    format!(
        "UPDATE {table} SET thumbnail_photo_id = (
             SELECT p.id FROM photos p WHERE p.{column} = {table}.id
             ORDER BY p.sort_order, p.id LIMIT 1)
         WHERE id = :id AND thumbnail_photo_id IS NULL"
    )
}
