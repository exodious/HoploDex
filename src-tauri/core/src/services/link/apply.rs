//! Taking what another copy says (041 FR-019, FR-021): through the same
//! functions that save a record, a policy, a place, a photo or a mount, so
//! nothing is saved that the app's own forms would refuse. The caller holds
//! the transaction.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, named_params, params};
use serde_json::{Map, Value};

use super::Result;
use super::compare::{Act, Item, brought, is_attachment, owner_of};
use super::folder::go_on;
use super::read::{File, Source};
use super::state::{Me, sql};
use super::values::{self, record_ref};
use crate::commands::insurance::ScheduledFirearmsAction;
use crate::commands::storage_locations::ops as locations;
use crate::commands::{CommandError, accessories, documents, firearms, insurance, photos};
use crate::db::Cached;
use crate::models::accessory::AccessoryInput;
use crate::models::firearm::{FirearmInput, FirearmStatus};
use crate::models::insurance_policy::InsurancePolicyInput;
use crate::models::record::DocumentOwner;
use crate::models::restore::Kind;
use crate::models::storage_location::StorageLocationInput;
use crate::services::mounts;
use crate::services::restore::apply::{copy_document, copy_photo, first_photo_sql, restore_policy};
use crate::services::restore::compare::{
    groups_of, id_by_uid, locations_by_id, mark_locations_unrecorded, record_map, uid_of,
};

fn is_record(kind: &str) -> bool {
    matches!(kind, "firearm" | "accessory")
}

fn kind_of(kind: &str) -> Kind {
    match kind {
        "firearm" => Kind::Firearm,
        "accessory" => Kind::Accessory,
        _ => Kind::Policy,
    }
}

fn internal() -> CommandError {
    super::damaged()
}

fn here(conn: &Connection, kind: &str, uid: &str) -> Result<i64> {
    values::id_of(conn, kind, uid)?.ok_or_else(internal)
}

/// Says which thing a save refused was for, with the keys of the items it was
/// for in the error's details (042 Clarification 2), so a screen can ask about
/// them like a conflict.
fn named_keys<T>(
    result: Result<T>,
    conn: &Connection,
    kind: &str,
    uid: &str,
    keys: &[String],
) -> Result<T> {
    result.map_err(|mut err| {
        if !keys.is_empty() {
            let mut details = match err.details.take().map(|d| *d) {
                Some(Value::Object(map)) => map,
                _ => Map::new(),
            };
            details.insert("key".into(), keys[0].clone().into());
            details.insert("keys".into(), keys.to_vec().into());
            err.details = Some(Box::new(Value::Object(details)));
        }
        let column = if is_record(kind) { "make || ' ' || model" } else { "name" };
        let name = match values::table(kind) {
            "photos" | "document_attachments" => None,
            table => conn
                .cached_row(&format!("SELECT {column} FROM {table} WHERE uid = ?1"), [uid], |r| {
                    r.get::<_, String>(0)
                })
                .ok(),
        };
        if let Some(name) = name {
            err.message = format!("{name}: {}", err.message);
        }
        err
    })
}

fn parse<T: serde::de::DeserializeOwned>(map: Map<String, Value>) -> Result<T> {
    serde_json::from_value(Value::Object(map)).map_err(|_| internal())
}

/// The id here of the policy a source's record names, with its amount.
fn set_coverage(
    conn: &Connection,
    source: &Connection,
    map: &mut Map<String, Value>,
) -> Result<()> {
    let policy = match map.get("insurancePolicyId").and_then(Value::as_i64) {
        Some(id) => match uid_of(source, Kind::Policy, id)? {
            Some(uid) => id_by_uid(conn, Kind::Policy, &uid)?,
            None => None,
        },
        None => None,
    };
    if policy.is_none() {
        map.insert("scheduledCoverageAmount".into(), Value::Null);
    }
    map.insert("insurancePolicyId".into(), policy.map_or(Value::Null, Value::from));
    Ok(())
}

fn valued_on(conn: &Connection, kind: &str, id: i64, map: &Map<String, Value>) -> Result<()> {
    sql(conn.cached_execute(
        &format!("UPDATE {} SET value_updated_on = ?1 WHERE id = ?2", values::table(kind)),
        params![map.get("valueUpdatedOn").and_then(Value::as_str), id],
    ))?;
    Ok(())
}

/// A record the other copy has and this one doesn't, under its identifier.
fn add_record(conn: &Connection, source: &Connection, kind: &str, uid: &str) -> Result<()> {
    let from = here(source, kind, uid)?;
    let mut map = record_map(source, kind_of(kind), from)?;
    locations_by_id(conn, None, kind_of(kind), &mut map)?;
    set_coverage(conn, source, &mut map)?;
    // Mounted once every record is here.
    map.insert("mountedOn".into(), Value::Null);
    let created_at = map.get("createdAt").and_then(Value::as_str).map(str::to_owned);
    let dated = map.clone();
    let id = if kind == "firearm" {
        let input: FirearmInput = parse(map)?;
        let excuse = firearms::ops::get_firearm(source, from)?;
        firearms::ops::create_firearm_excusing(conn, &input, true, Some(uid), Some(&excuse))?.id
    } else {
        let input: AccessoryInput = parse(map)?;
        let excuse = accessories::ops::get_accessory(source, from)?.accessory;
        accessories::ops::create_accessory_excusing(conn, &input, Some(uid), Some(&excuse))?.id
    };
    sql(conn.cached_execute(
        &format!(
            "UPDATE {} SET created_at = coalesce(?1, created_at) WHERE id = ?2",
            values::table(kind)
        ),
        params![created_at, id],
    ))?;
    valued_on(conn, kind, id, &dated)
}

/// Saves the taken groups of one record that is here.
fn change_record(
    conn: &Connection,
    sources: &Source,
    kind: &str,
    uid: &str,
    groups: &[&Item],
) -> Result<()> {
    let id = here(conn, kind, uid)?;
    let mut map = record_map(conn, kind_of(kind), id)?;
    let mut taken = Vec::new();
    for item in groups {
        let source = &*sources(item.source)?;
        let mut theirs = record_map(source, kind_of(kind), here(source, kind, uid)?)?;
        match item.group.as_str() {
            "storageLocation" => {
                let location = theirs.get("storageLocationUid").cloned().unwrap_or_default();
                map.insert("storageLocationUid".into(), location);
            }
            "coverage" => {
                set_coverage(conn, source, &mut theirs)?;
                for col in ["insurancePolicyId", "scheduledCoverageAmount"] {
                    map.insert(col.into(), theirs.get(col).cloned().unwrap_or_default());
                }
            }
            name => {
                let Some(group) = groups_of(kind_of(kind)).iter().find(|g| g.name == name) else {
                    continue;
                };
                for col in group.cols {
                    map.insert((*col).into(), theirs.get(*col).cloned().unwrap_or_default());
                }
                if name == "status"
                    && theirs.get("status").and_then(Value::as_str) == Some("disposed")
                {
                    map.insert("mountedOn".into(), Value::Null);
                }
            }
        }
        taken.push((item.group.as_str(), theirs));
    }
    locations_by_id(conn, None, kind_of(kind), &mut map)?;
    let value = taken.iter().find(|(group, _)| *group == "value");
    // Text another copy's record already holds is not refused here.
    macro_rules! excuse {
        ($input:ident, $excuse:ident, $get:expr, $($field:ident),*) => {
            for item in groups {
                let source = &*sources(item.source)?;
                let theirs = $get(source, here(source, kind, uid)?)?;
                $(if $input.$field == theirs.$field { $excuse.$field = theirs.$field.clone(); })*
            }
        };
    }
    if kind == "firearm" {
        let input: FirearmInput = parse(map)?;
        let mut excuse = firearms::ops::get_firearm(conn, id)?;
        excuse!(
            input,
            excuse,
            firearms::ops::get_firearm,
            make,
            model,
            caliber,
            cartridge,
            registration_form,
            registered_to,
            acquisition_source
        );
        firearms::ops::update_firearm_excusing(conn, id, &input, true, Some(&excuse))?;
    } else {
        let input: AccessoryInput = parse(map)?;
        let mut excuse = accessories::ops::get_accessory(conn, id)?.accessory;
        let get = |source: &Connection, id| {
            accessories::ops::get_accessory(source, id).map(|a| a.accessory)
        };
        excuse!(input, excuse, get, make, model, caliber, cartridge, acquisition_source);
        accessories::ops::update_accessory_excusing(conn, id, &input, Some(&excuse))?;
    }
    if let Some((_, theirs)) = value {
        valued_on(conn, kind, id, theirs)?;
    }
    Ok(())
}

fn change_policy(conn: &Connection, sources: &Source, uid: &str, groups: &[&Item]) -> Result<()> {
    let id = here(conn, "policy", uid)?;
    let mut map = record_map(conn, Kind::Policy, id)?;
    for item in groups {
        let source = &*sources(item.source)?;
        let theirs = record_map(source, Kind::Policy, here(source, "policy", uid)?)?;
        let Some(group) = groups_of(Kind::Policy).iter().find(|g| g.name == item.group) else {
            continue;
        };
        for col in group.cols {
            // A record's map holds the locations by their identifiers.
            map.insert((*col).into(), theirs.get(*col).cloned().unwrap_or_default());
        }
    }
    let unrecorded = locations_by_id(conn, None, Kind::Policy, &mut map)?;
    let input: InsurancePolicyInput = parse(map)?;
    insurance::ops::update_policy(conn, id, &input)?;
    if unrecorded {
        mark_locations_unrecorded(conn, id)?;
    }
    Ok(())
}

fn location_text(conn: &Connection, uid: &str) -> Result<(String, Option<String>)> {
    sql(conn.cached_row("SELECT name, notes FROM storage_locations WHERE uid = ?1", [uid], |r| {
        Ok((r.get(0)?, r.get(1)?))
    }))
}

fn save_location(
    conn: &Connection,
    sources: &Source,
    uid: &str,
    add: Option<&Item>,
    groups: &[&Item],
) -> Result<()> {
    if let Some(item) = add {
        let (name, notes) = location_text(&*sources(item.newest)?, uid)?;
        let input = StorageLocationInput { name, notes };
        locations::create_storage_location_with_uid(conn, &input, Some(uid))?;
    }
    if groups.is_empty() {
        return Ok(());
    }
    let (mut name, mut notes) = location_text(conn, uid)?;
    for item in groups {
        let theirs = location_text(&*sources(item.source)?, uid)?;
        if item.group == "name" {
            name = theirs.0;
        } else {
            notes = theirs.1;
        }
    }
    let id = here(conn, "location", uid)?;
    locations::update_storage_location(conn, id, &StorageLocationInput { name, notes })?;
    Ok(())
}

/// Puts an item where the source has it mounted, or with `off` only takes it
/// off what it is on.
fn mount(conn: &Connection, source: &Connection, kind: &str, uid: &str, off: bool) -> Result<()> {
    let id = here(conn, kind, uid)?;
    let host = match values::host(source, kind, here(source, kind, uid)?)? {
        Some((host_kind, host)) if !off => {
            values::id_of(conn, host_kind, &host)?.map(|host| record_ref(host_kind, host))
        }
        _ => None,
    };
    let status: String = sql(conn.cached_row(
        &format!("SELECT status FROM {} WHERE id = ?1", values::table(kind)),
        [id],
        |r| r.get(0),
    ))?;
    let status = if status == "disposed" { FirearmStatus::Disposed } else { FirearmStatus::Active };
    mounts::save_form_mount(conn, record_ref(kind, id), status, host)
}

/// Adds a photo or document to what owns it, under its identifier.
fn attach(conn: &Connection, source: &Connection, kind: &str, uid: &str) -> Result<()> {
    if values::id_of(conn, kind, uid)?.is_some() {
        return Ok(());
    }
    let Some((owner_kind, owner)) = owner_of(source, kind, uid)? else { return Ok(()) };
    let Some(owner) = values::id_of(conn, &owner_kind, &owner)? else { return Ok(()) };
    let owner = match owner_kind.as_str() {
        "firearm" => DocumentOwner::Firearm(owner),
        "accessory" => DocumentOwner::Accessory(owner),
        _ => DocumentOwner::Policy(owner),
    };
    let row = here(source, kind, uid)?;
    if kind == "photo" {
        copy_photo(conn, source, row, owner, false)?;
    } else {
        copy_document(conn, source, row, owner, false)?;
    }
    Ok(())
}

fn main_photo(conn: &Connection, source: &Connection, kind: &str, uid: &str) -> Result<()> {
    let id = here(conn, kind, uid)?;
    let table = values::table(kind);
    let column = if kind == "accessory" { "accessory_id" } else { "firearm_id" };
    if let Some(photo) = values::main_photo(source, kind, here(source, kind, uid)?)? {
        sql(conn.cached_execute(
            &format!(
                "UPDATE {table} SET thumbnail_photo_id = (
                     SELECT id FROM photos WHERE uid = :uid AND {column} = :id)
                 WHERE id = :id AND EXISTS (
                     SELECT 1 FROM photos WHERE uid = :uid AND {column} = :id)"
            ),
            named_params! { ":uid": photo, ":id": id },
        ))?;
    }
    first_photo(conn, kind, id)
}

fn first_photo(conn: &Connection, kind: &str, id: i64) -> Result<()> {
    let column = if kind == "accessory" { "accessory_id" } else { "firearm_id" };
    let query = first_photo_sql(values::table(kind), column);
    sql(conn.cached_execute(&query, named_params! { ":id": id }))?;
    Ok(())
}

/// Past dispositions as the source has them.
fn history(conn: &Connection, source: &Connection, kind: &str, uid: &str) -> Result<()> {
    let id = here(conn, kind, uid)?;
    let from = here(source, kind, uid)?;
    let column = if kind == "accessory" { "accessory_id" } else { "firearm_id" };
    let rows: Vec<(String, String, String, Option<i64>, String)> = sql(source
        .prepare_cached(&format!(
            "SELECT disposition_type, disposition_recipient, disposition_date, disposition_price,
                    reversed_at
             FROM disposition_history WHERE {column} = ?1 ORDER BY id"
        ))
        .and_then(|mut stmt| {
            stmt.query_map([from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .collect()
        }))?;
    sql(conn.cached_execute(&format!("DELETE FROM disposition_history WHERE {column} = ?1"), [id]))?;
    for (kind, recipient, date, price, reversed) in rows {
        sql(conn.cached_execute(
            &format!(
                "INSERT INTO disposition_history (
                    {column}, disposition_type, disposition_recipient, disposition_date,
                    disposition_price, reversed_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"
            ),
            params![id, kind, recipient, date, price, reversed],
        ))?;
    }
    Ok(())
}

/// Performs `items`, in an order each save's rules allow. True when something
/// was deleted. An interrupted or failed write can roll back the caller's whole
/// transaction, after which each later write would stand on its own: stops there,
/// and between records once a stop is asked for (041 FR-021).
pub fn perform(conn: &Connection, sources: &Source, items: &[&Item]) -> Result<bool> {
    let acts = |act: Act| items.iter().copied().filter(move |i| i.act == act);
    let added: BTreeSet<(&str, &str)> =
        acts(Act::Add).map(|i| (i.kind.as_str(), i.uid.as_str())).collect();
    // A thing that is neither here nor being added had its add turned down.
    let there = |item: &Item| -> Result<bool> {
        Ok(added.contains(&(item.kind.as_str(), item.uid.as_str()))
            || values::id_of(conn, &item.kind, &item.uid)?.is_some())
    };
    let mut groups: BTreeMap<(&str, &str), Vec<&Item>> = BTreeMap::new();
    for item in acts(Act::Group) {
        if there(item)? {
            groups.entry((item.kind.as_str(), item.uid.as_str())).or_default().push(item);
        }
    }
    let mut deleted = false;
    let delete = |item: &Item, kinds: &dyn Fn(&str) -> bool| -> Result<bool> {
        if !kinds(&item.kind) {
            return Ok(false);
        }
        let Some(id) = values::id_of(conn, &item.kind, &item.uid)? else { return Ok(false) };
        go_on()?;
        // What is still scheduled on a policy is moved by the saves below, or
        // was chosen over: it is unscheduled.
        let unschedule = ScheduledFirearmsAction::Unschedule { confirm_unschedule: Some(true) };
        let result = match item.kind.as_str() {
            "firearm" => firearms::ops::delete_firearm(conn, id, true).map(drop),
            "accessory" => accessories::ops::delete_accessory(conn, id, true).map(drop),
            "photo" => photos::ops::delete_photo(conn, id, true).map(drop),
            "document" => documents::ops::delete_document(conn, id, true).map(drop),
            "policy" => insurance::ops::delete_policy(conn, id, true, Some(&unschedule)).map(drop),
            _ => locations::delete_storage_location(conn, id, None).map(drop),
        };
        named_keys(result, conn, &item.kind, &item.uid, &[item.key()])?;
        // A delete's tidy-up ignores its errors, so success doesn't say the
        // transaction is still there.
        if conn.is_autocommit() {
            return Err(CommandError::new("INTERNAL_ERROR", "An unexpected error occurred."));
        }
        Ok(true)
    };
    for item in acts(Act::Delete) {
        deleted |= delete(item, &is_record)?;
    }
    for item in acts(Act::Delete) {
        deleted |= delete(item, &is_attachment)?;
    }

    for item in acts(Act::Delete) {
        deleted |= delete(item, &|kind| kind == "policy")?;
    }
    let renamed = groups.values().flatten().copied();
    for item in acts(Act::Delete).filter(|i| i.kind == "location").chain(renamed) {
        let aside = match (item.kind.as_str(), item.group.as_str()) {
            _ if item.act == Act::Delete => "name = name || char(1)",
            ("location" | "policy", "name") => "name = name || char(1)",
            ("firearm", "nickname") => "nickname = NULL",
            ("firearm", "serial") => "serial_number = serial_number || char(1)",
            _ => continue,
        };
        go_on()?;
        let table = values::table(&item.kind);
        sql(
            conn.cached_execute(&format!("UPDATE {table} SET {aside} WHERE uid = ?1"), [&item.uid])
        )?;
    }

    // Places, then policies, then records: each may point at the one before.
    for kind in ["location", "policy", "firearm", "accessory"] {
        let mut waiting: Vec<(&str, Option<&Item>, Vec<&Item>)> = acts(Act::Add)
            .filter(|i| i.kind == kind)
            .map(|i| (i.uid.as_str(), Some(i), Vec::new()))
            .collect();
        for ((_, uid), items) in groups.iter().filter(|((k, _), _)| *k == kind) {
            let saved: Vec<&Item> = items
                .iter()
                .copied()
                .filter(|i| {
                    !matches!(i.group.as_str(), "mount" | "mainPhoto" | "dispositionHistory")
                })
                .collect();
            if !saved.is_empty() {
                waiting.push((uid, None, saved));
            }
        }
        while !waiting.is_empty() {
            let tried = waiting.len();
            let mut refused = Vec::new();
            let mut first = None;
            for save in waiting {
                go_on()?;
                let (uid, add, saved) = &save;
                let result = mounts::atomically(conn, || match add {
                    Some(item) => {
                        if values::id_of(conn, kind, uid)?.is_some() {
                            return Ok(());
                        }
                        let source = &*sources(item.newest)?;
                        let result = match kind {
                            "location" => save_location(conn, sources, uid, Some(item), &[]),
                            "policy" => here(source, kind, uid).and_then(|from| {
                                restore_policy(conn, source, from, false, false).map(drop)
                            }),
                            _ => add_record(conn, source, kind, uid),
                        };
                        named_keys(result, source, kind, uid, &[item.key()])
                    }
                    None => {
                        let result = match kind {
                            "location" => save_location(conn, sources, uid, None, saved),
                            "policy" => change_policy(conn, sources, uid, saved),
                            _ => change_record(conn, sources, kind, uid, saved),
                        };
                        let keys: Vec<String> = saved.iter().map(|i| i.key()).collect();
                        named_keys(result, conn, kind, uid, &keys)
                    }
                });
                if let Err(err) = result {
                    if conn.is_autocommit() {
                        return Err(err);
                    }
                    first.get_or_insert(err);
                    refused.push(save);
                }
            }
            if let Some(err) = first
                && refused.len() == tried
            {
                return Err(err);
            }
            waiting = refused;
        }
    }

    let records = |group: &str| -> Vec<&Item> {
        let mut found: Vec<&Item> = acts(Act::Add).filter(|i| is_record(&i.kind)).collect();
        found.extend(groups.values().flatten().copied().filter(|i| i.group == group));
        found
    };
    for off in [true, false] {
        for item in records("mount") {
            go_on()?;
            let source = &*sources(item.source)?;
            // An added record that isn't mounted there has nothing to say.
            if item.act == Act::Add
                && values::host(source, &item.kind, here(source, &item.kind, &item.uid)?)?.is_none()
            {
                continue;
            }
            let result = mount(conn, source, &item.kind, &item.uid, off);
            named_keys(result, conn, &item.kind, &item.uid, &[item.key()])?;
        }
    }
    let mut photographed = BTreeSet::new();
    for item in acts(Act::Add).filter(|i| is_attachment(&i.kind)) {
        go_on()?;
        let source = &*sources(item.source)?;
        let owner = owner_of(source, &item.kind, &item.uid)?;
        let result = attach(conn, source, &item.kind, &item.uid);
        if let Some((kind, uid)) = owner {
            named_keys(result, conn, &kind, &uid, &[item.key()])?;
            if item.kind == "photo" {
                photographed.insert((kind, uid));
            }
        }
    }
    for item in records("mainPhoto") {
        go_on()?;
        let source = &*sources(item.source)?;
        if values::id_of(conn, &item.kind, &item.uid)?.is_some()
            && values::id_of(source, &item.kind, &item.uid)?.is_some()
        {
            main_photo(conn, source, &item.kind, &item.uid)?;
        }
    }
    // A photo taken on its own is the main one only where there was none.
    for (kind, uid) in photographed {
        go_on()?;
        if let Some(id) = values::id_of(conn, &kind, &uid)? {
            first_photo(conn, &kind, id)?;
        }
    }
    for item in records("dispositionHistory") {
        go_on()?;
        history(conn, &*sources(item.source)?, &item.kind, &item.uid)?;
    }
    for item in acts(Act::Delete) {
        deleted |= delete(item, &|kind| kind == "location")?;
    }
    Ok(deleted)
}

/// The keys of the changes to what is here that would point it at something
/// new and not taken: they aren't taken either (041 FR-019).
pub fn pointing_at_declined(
    conn: &Connection,
    sources: &Source,
    items: &[Item],
    taken: &dyn Fn(&Item) -> bool,
) -> Result<BTreeSet<String>> {
    let declined: BTreeSet<(&str, &str)> = items
        .iter()
        .filter(|i| i.act == Act::Add && i.status == Some(super::Status::Change) && !taken(i))
        .map(|i| (i.kind.as_str(), i.uid.as_str()))
        .collect();
    let mut keys = BTreeSet::new();
    for item in items.iter().filter(|i| i.act == Act::Group) {
        let source = &*sources(item.source)?;
        let targets = brought(source, items, item)?;
        let mut held =
            targets.iter().any(|(kind, uid, _)| declined.contains(&(kind.as_str(), uid.as_str())));
        // A main photo that isn't here and isn't being taken can't be set.
        if item.group == "mainPhoto"
            && let Some(id) = values::id_of(source, &item.kind, &item.uid)?
            && let Some(photo) = values::main_photo(source, &item.kind, id)?
        {
            held |= !exists(conn, "photo", &photo)?
                && !items
                    .iter()
                    .any(|i| i.act == Act::Add && i.kind == "photo" && i.uid == photo && taken(i));
        }
        if held && exists(conn, &item.kind, &item.uid)? {
            keys.insert(item.key());
        }
    }
    Ok(keys)
}

// -- Marks ---------------------------------------------------------------------

/// Marks a change of this copy's own, still to send.
pub fn mark_own(conn: &Connection, me: &Me, kind: &str, uid: &str, group: &str) -> Result<()> {
    sql(conn.cached_execute(
        "DELETE FROM link_change WHERE kind = ?1 AND uid = ?2 AND field_group = ?3",
        [kind, uid, group],
    ))?;
    sql(conn.cached_execute(
        "INSERT INTO link_change (kind, uid, field_group, copy_id) VALUES (?1, ?2, ?3, ?4)",
        [kind, uid, group, me.copy.as_str()],
    ))?;
    Ok(())
}

/// The other copy has less of a record than this one: send it what belongs to
/// it.
fn mark_belongings(conn: &Connection, me: &Me, kind: &str, uid: &str) -> Result<()> {
    if !matches!(kind, "firearm" | "accessory" | "policy") {
        return Ok(());
    }
    let id = here(conn, kind, uid)?;
    let column = match kind {
        "firearm" => "firearm_id",
        "accessory" => "accessory_id",
        _ => "policy_id",
    };
    let tables: &[(&str, &str)] = if kind == "policy" {
        &[("document", "document_attachments")]
    } else {
        &[("photo", "photos"), ("document", "document_attachments")]
    };
    for (attachment, table) in tables {
        let uids: Vec<String> = sql(conn
            .prepare_cached(&format!("SELECT uid FROM {table} WHERE {column} = ?1"))
            .and_then(|mut stmt| stmt.query_map([id], |r| r.get(0))?.collect()))?;
        for uid in uids {
            mark_own(conn, me, attachment, &uid, "added")?;
        }
    }
    if is_record(kind) && values::main_photo(conn, kind, id)?.is_some() {
        mark_own(conn, me, kind, uid, "mainPhoto")?;
    }
    Ok(())
}

/// "Keep mine" is itself a change: says what is here.
fn keep_mine(conn: &Connection, me: &Me, item: &Item) -> Result<()> {
    let (kind, uid) = (item.kind.as_str(), item.uid.as_str());
    if values::id_of(conn, kind, uid)?.is_none() {
        sql(conn
            .cached_execute("DELETE FROM link_change WHERE kind = ?1 AND uid = ?2", [kind, uid]))?;
        return mark_own(conn, me, kind, uid, "deleted");
    }
    if matches!(item.group.as_str(), "added" | "deleted") {
        mark_own(conn, me, kind, uid, "added")?;
        for (pointing_kind, pointing, group) in values::pointing_at(conn, kind, uid)? {
            mark_own(conn, me, &pointing_kind, &pointing, &group)?;
        }
        return mark_belongings(conn, me, kind, uid);
    }
    mark_own(conn, me, kind, uid, &item.group)
}

/// After [`perform`]: what was taken without a question keeps its writer's
/// mark, so it isn't sent back; a settled conflict is this copy's to tell.
pub fn mark(
    conn: &Connection,
    me: &Me,
    files: &[File],
    sources: &Source,
    items: &[Item],
    taken: &dyn Fn(&Item) -> bool,
) -> Result<()> {
    for item in items {
        if !taken(item) {
            keep_mine(conn, me, item)?;
            continue;
        }
        let (kind, uid) = (item.kind.as_str(), item.uid.as_str());
        let whole = matches!(item.act, Act::Add | Act::Delete);
        let found = &files[item.source].found;
        let (copy, number) = if item.status == Some(super::Status::Conflict) {
            (me.copy.as_str(), None)
        } else {
            (found.writer.as_str(), Some(found.position() as i64))
        };
        if item.act == Act::Kept {
            mark_belongings(conn, me, kind, uid)?;
            continue;
        }
        sql(conn.cached_execute(
            "UPDATE link_change SET copy_id = ?1, number = ?2
             WHERE kind = ?3 AND uid = ?4 AND (?5 OR field_group = ?6)",
            params![copy, number, kind, uid, whole, item.group],
        ))?;
    }
    // What pointed at a thing left gone is saved empty: the others are told.
    for item in items {
        let source = &*sources(item.source)?;
        for (kind, uid, group) in brought(source, items, item)? {
            if !exists(conn, &kind, &uid)? && exists(conn, &item.kind, &item.uid)? {
                mark_own(conn, me, &item.kind, &item.uid, &group)?;
            }
        }
    }
    Ok(())
}

/// Whether the thing with `uid` is here.
pub fn exists(conn: &Connection, kind: &str, uid: &str) -> Result<bool> {
    Ok(values::id_of(conn, kind, uid)?.is_some())
}
