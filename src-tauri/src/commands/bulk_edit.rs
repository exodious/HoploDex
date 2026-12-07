//! 035: edit the selected records from the selection bar. Each ticked field's
//! value is set on every selected record the form would accept it for; the
//! rest are left out and counted (035 FR-007, FR-008). The checks are the edit
//! form's own (`check_firearm_save`, `check_accessory_save`), so a bulk edit
//! can't do what the form refuses (035 research.md §1); only the write differs:
//! it sets the ticked columns and what a Type change clears (035 FR-011), so it
//! never touches a record's mounts, location or other fields (035 FR-006).
//!
//! The records are checked and written one at a time in the order sent, as
//! editing them one after another would be, so a later record is checked
//! against an earlier one's new values (two firearms given the same make,
//! model and serial number can't both pass). The preview runs the same pass and
//! rolls it back, so its counts are what apply does (035 research.md §2).

use std::collections::HashMap;

use rusqlite::types::Value;
use rusqlite::{Connection, named_params};
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::commands::accessories::ops as accessory_ops;
use crate::commands::firearms::ops as firearm_ops;
use crate::commands::review::MAX_RECORDS;
use crate::models::accessory::{Accessory, AccessoryInput};
use crate::models::firearm::{AcquisitionType, Condition, Firearm, FirearmInput, FirearmStatus};
use crate::models::record::RecordRef;
use crate::session::scoped::ScopedSession;

/// One field and the value to set it to (035 data-model.md). A `null` clears
/// the fields that can be cleared. `value` is always present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "camelCase")]
pub enum FieldChange {
    Make(String),
    Model(String),
    FirearmTypeId(i64),
    ActionTypeId(Option<i64>),
    Caliber(Option<String>),
    Cartridge(Option<String>),
    BarrelLengthHundredths(Option<i64>),
    Capacity(Option<i64>),
    Finish(Option<String>),
    Condition(Option<Condition>),
    AccessoryKindId(i64),
    AcquisitionType(Option<AcquisitionType>),
    AcquisitionSource(Option<String>),
    AcquisitionDate(Option<String>),
}

impl FieldChange {
    /// The field's name over IPC.
    fn key(&self) -> &'static str {
        match self {
            Self::Make(_) => "make",
            Self::Model(_) => "model",
            Self::FirearmTypeId(_) => "firearmTypeId",
            Self::ActionTypeId(_) => "actionTypeId",
            Self::Caliber(_) => "caliber",
            Self::Cartridge(_) => "cartridge",
            Self::BarrelLengthHundredths(_) => "barrelLengthHundredths",
            Self::Capacity(_) => "capacity",
            Self::Finish(_) => "finish",
            Self::Condition(_) => "condition",
            Self::AccessoryKindId(_) => "accessoryKindId",
            Self::AcquisitionType(_) => "acquisitionType",
            Self::AcquisitionSource(_) => "acquisitionSource",
            Self::AcquisitionDate(_) => "acquisitionDate",
        }
    }

    /// The column, a literal: it is put in a statement.
    fn column(&self) -> &'static str {
        match self {
            Self::Make(_) => "make",
            Self::Model(_) => "model",
            Self::FirearmTypeId(_) => "firearm_type_id",
            Self::ActionTypeId(_) => "action_type_id",
            Self::Caliber(_) => "caliber",
            Self::Cartridge(_) => "cartridge",
            Self::BarrelLengthHundredths(_) => "barrel_length_hundredths",
            Self::Capacity(_) => "capacity",
            Self::Finish(_) => "finish",
            Self::Condition(_) => "condition",
            Self::AccessoryKindId(_) => "accessory_kind_id",
            Self::AcquisitionType(_) => "acquisition_type",
            Self::AcquisitionSource(_) => "acquisition_source",
            Self::AcquisitionDate(_) => "acquisition_date",
        }
    }

    /// Whether a record of this kind has the field (035 FR-003, FR-005).
    fn applies_to(&self, record: RecordRef) -> bool {
        match self {
            Self::FirearmTypeId(_)
            | Self::ActionTypeId(_)
            | Self::BarrelLengthHundredths(_)
            | Self::Capacity(_)
            | Self::Finish(_)
            | Self::Condition(_) => matches!(record, RecordRef::Firearm(_)),
            Self::AccessoryKindId(_) => matches!(record, RecordRef::Accessory(_)),
            _ => true,
        }
    }

    /// Whether the value is "Not recorded".
    fn is_empty(&self) -> bool {
        match self {
            Self::Make(_) | Self::Model(_) | Self::FirearmTypeId(_) | Self::AccessoryKindId(_) => {
                false
            }
            Self::ActionTypeId(v) | Self::BarrelLengthHundredths(v) | Self::Capacity(v) => {
                v.is_none()
            }
            Self::Caliber(v)
            | Self::Cartridge(v)
            | Self::Finish(v)
            | Self::AcquisitionSource(v)
            | Self::AcquisitionDate(v) => v.as_deref().is_none_or(str::is_empty),
            Self::Condition(v) => v.is_none(),
            Self::AcquisitionType(v) => v.is_none(),
        }
    }

    fn sql_value(&self) -> Value {
        let text = |v: &Option<String>| v.clone().map_or(Value::Null, Value::Text);
        let int = |v: &Option<i64>| v.map_or(Value::Null, Value::Integer);
        match self {
            Self::Make(v) | Self::Model(v) => Value::Text(v.clone()),
            Self::FirearmTypeId(v) | Self::AccessoryKindId(v) => Value::Integer(*v),
            Self::ActionTypeId(v) | Self::BarrelLengthHundredths(v) | Self::Capacity(v) => int(v),
            Self::Caliber(v)
            | Self::Cartridge(v)
            | Self::Finish(v)
            | Self::AcquisitionSource(v)
            | Self::AcquisitionDate(v) => text(v),
            Self::Condition(v) => v.map_or(Value::Null, |c| Value::Text(c.as_str().into())),
            Self::AcquisitionType(v) => v.map_or(Value::Null, |t| Value::Text(t.as_str().into())),
        }
    }
}

/// A firearm's input with `change` set.
fn set_on_firearm(input: &mut FirearmInput, change: &FieldChange) {
    match change {
        FieldChange::Make(v) => input.make.clone_from(v),
        FieldChange::Model(v) => input.model.clone_from(v),
        FieldChange::FirearmTypeId(v) => input.firearm_type_id = *v,
        FieldChange::ActionTypeId(v) => input.action_type_id = *v,
        FieldChange::Caliber(v) => input.caliber = v.clone().unwrap_or_default(),
        FieldChange::Cartridge(v) => input.cartridge.clone_from(v),
        FieldChange::BarrelLengthHundredths(v) => input.barrel_length_hundredths = *v,
        FieldChange::Capacity(v) => input.capacity = *v,
        FieldChange::Finish(v) => input.finish.clone_from(v),
        FieldChange::Condition(v) => input.condition = *v,
        FieldChange::AcquisitionType(v) => input.acquisition_type = *v,
        FieldChange::AcquisitionSource(v) => input.acquisition_source.clone_from(v),
        FieldChange::AcquisitionDate(v) => input.acquisition_date.clone_from(v),
        FieldChange::AccessoryKindId(_) => {}
    }
}

/// What the firearm's input holds for the field `like` names.
fn firearm_value(input: &FirearmInput, like: &FieldChange) -> FieldChange {
    match like {
        FieldChange::Make(_) => FieldChange::Make(input.make.clone()),
        FieldChange::Model(_) => FieldChange::Model(input.model.clone()),
        FieldChange::FirearmTypeId(_) => FieldChange::FirearmTypeId(input.firearm_type_id),
        FieldChange::ActionTypeId(_) => FieldChange::ActionTypeId(input.action_type_id),
        FieldChange::Caliber(_) => FieldChange::Caliber(Some(input.caliber.clone())),
        FieldChange::Cartridge(_) => FieldChange::Cartridge(input.cartridge.clone()),
        FieldChange::BarrelLengthHundredths(_) => {
            FieldChange::BarrelLengthHundredths(input.barrel_length_hundredths)
        }
        FieldChange::Capacity(_) => FieldChange::Capacity(input.capacity),
        FieldChange::Finish(_) => FieldChange::Finish(input.finish.clone()),
        FieldChange::Condition(_) => FieldChange::Condition(input.condition),
        FieldChange::AcquisitionType(_) => FieldChange::AcquisitionType(input.acquisition_type),
        FieldChange::AcquisitionSource(_) => {
            FieldChange::AcquisitionSource(input.acquisition_source.clone())
        }
        FieldChange::AcquisitionDate(_) => {
            FieldChange::AcquisitionDate(input.acquisition_date.clone())
        }
        FieldChange::AccessoryKindId(_) => like.clone(),
    }
}

fn set_on_accessory(input: &mut AccessoryInput, change: &FieldChange) {
    match change {
        FieldChange::Make(v) => input.make.clone_from(v),
        FieldChange::Model(v) => input.model.clone_from(v),
        FieldChange::AccessoryKindId(v) => input.accessory_kind_id = *v,
        FieldChange::Caliber(v) => input.caliber.clone_from(v),
        FieldChange::Cartridge(v) => input.cartridge.clone_from(v),
        FieldChange::AcquisitionType(v) => input.acquisition_type = *v,
        FieldChange::AcquisitionSource(v) => input.acquisition_source.clone_from(v),
        FieldChange::AcquisitionDate(v) => input.acquisition_date.clone_from(v),
        _ => {}
    }
}

fn accessory_value(input: &AccessoryInput, like: &FieldChange) -> FieldChange {
    match like {
        FieldChange::Make(_) => FieldChange::Make(input.make.clone()),
        FieldChange::Model(_) => FieldChange::Model(input.model.clone()),
        FieldChange::AccessoryKindId(_) => FieldChange::AccessoryKindId(input.accessory_kind_id),
        FieldChange::Caliber(_) => FieldChange::Caliber(input.caliber.clone()),
        FieldChange::Cartridge(_) => FieldChange::Cartridge(input.cartridge.clone()),
        FieldChange::AcquisitionType(_) => FieldChange::AcquisitionType(input.acquisition_type),
        FieldChange::AcquisitionSource(_) => {
            FieldChange::AcquisitionSource(input.acquisition_source.clone())
        }
        FieldChange::AcquisitionDate(_) => {
            FieldChange::AcquisitionDate(input.acquisition_date.clone())
        }
        _ => like.clone(),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkEditInput {
    pub records: Vec<RecordRef>,
    pub fields: Vec<FieldChange>,
}

/// Why records were left out.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum LeftOutKind {
    Disposed,
    LacksFields,
    Refused,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub kind: LeftOutKind,
    /// The form's message, for `Refused`.
    pub reason: Option<String>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FieldCount {
    pub field: &'static str,
    pub count: usize,
}

/// What an edit does, or would do (035 contracts/tauri-commands.md).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BulkEditCounts {
    pub changing: usize,
    pub unchanged: usize,
    pub left_out: Vec<LeftOut>,
    /// Active records that lack a ticked field, per field.
    pub not_applicable: Vec<FieldCount>,
    /// Changing records that have a value a clear removes, per field.
    pub clearing: Vec<FieldCount>,
}

/// A record's values before an edit, for the fields the edit set on it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BulkChange {
    pub record: RecordRef,
    pub previous: Vec<FieldChange>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BulkEditOutput {
    #[serde(flatten)]
    pub counts: BulkEditCounts,
    pub changes: Vec<BulkChange>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBulkEditInput {
    pub changes: Vec<BulkChange>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBulkEditOutput {
    pub restored_count: usize,
}

pub mod ops {
    use super::*;

    fn check_count(count: usize) -> Result<(), CommandError> {
        if count == 0 || count > MAX_RECORDS {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                format!("Choose from 1 to {MAX_RECORDS} records."),
            ));
        }
        Ok(())
    }

    /// 035 contracts/tauri-commands.md: the records and the fields as sent.
    fn check_input(conn: &Connection, input: &BulkEditInput) -> Result<(), CommandError> {
        check_count(input.records.len())?;
        if input.fields.is_empty() {
            return Err(CommandError::new("VALIDATION_ERROR", "Choose a field to change."));
        }
        let mut seen = std::collections::HashSet::new();
        if let Some(repeated) = input.fields.iter().find(|f| !seen.insert(f.key())) {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                format!("The field {} is named twice.", repeated.key()),
            ));
        }
        for change in &input.fields {
            if let FieldChange::FirearmTypeId(id) = change {
                let known: bool = conn
                    .query_row(
                        "SELECT EXISTS (SELECT 1 FROM firearm_types WHERE id = :id)",
                        named_params! { ":id": id },
                        |row| row.get(0),
                    )
                    .map_err(CommandError::from_db)?;
                if !known {
                    return Err(CommandError::new(
                        "VALIDATION_ERROR",
                        "Choose a type from the list.",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Each record, in the order sent and once, or `NOT_FOUND`.
    fn load(conn: &Connection, records: &[RecordRef]) -> Result<Vec<Row>, CommandError> {
        let mut seen = std::collections::HashSet::new();
        let ordered: Vec<RecordRef> = records.iter().copied().filter(|r| seen.insert(*r)).collect();
        let mut found: HashMap<RecordRef, Row> = HashMap::new();
        for (table, wrap) in [
            ("firearms", (|id| RecordRef::Firearm(id)) as fn(i64) -> RecordRef),
            ("accessories", |id| RecordRef::Accessory(id)),
        ] {
            let ids: Vec<i64> =
                ordered.iter().filter(|r| r.table() == table).map(|r| r.id()).collect();
            if ids.is_empty() {
                continue;
            }
            let json = serde_json::to_string(&ids).map_err(|_| {
                CommandError::new("INTERNAL_ERROR", "An unexpected error occurred.")
            })?;
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT * FROM {table} WHERE id IN (SELECT value FROM json_each(:ids))"
                ))
                .map_err(CommandError::from_db)?;
            if table == "firearms" {
                let rows = stmt
                    .query_map(named_params! { ":ids": json }, Firearm::from_row)
                    .map_err(CommandError::from_db)?;
                for row in rows {
                    let firearm = row.map_err(CommandError::from_db)?;
                    found.insert(wrap(firearm.id), Row::Firearm(Box::new(firearm)));
                }
            } else {
                let rows = stmt
                    .query_map(named_params! { ":ids": json }, Accessory::from_row)
                    .map_err(CommandError::from_db)?;
                for row in rows {
                    let accessory = row.map_err(CommandError::from_db)?;
                    found.insert(wrap(accessory.id), Row::Accessory(Box::new(accessory)));
                }
            }
        }
        ordered
            .into_iter()
            .map(|record| {
                found.remove(&record).ok_or_else(|| {
                    CommandError::not_found(format!("No {} was found with that id.", record.noun()))
                })
            })
            .collect()
    }

    enum Row {
        Firearm(Box<Firearm>),
        Accessory(Box<Accessory>),
    }

    impl Row {
        fn record(&self) -> RecordRef {
            match self {
                Self::Firearm(f) => RecordRef::Firearm(f.id),
                Self::Accessory(a) => RecordRef::Accessory(a.id),
            }
        }

        fn active(&self) -> bool {
            match self {
                Self::Firearm(f) => f.status == FirearmStatus::Active,
                Self::Accessory(a) => a.status == FirearmStatus::Active,
            }
        }
    }

    /// What one record's turn comes to.
    enum Outcome {
        Disposed,
        LacksFields,
        Unchanged,
        Refused(String),
        Changing { previous: Vec<FieldChange>, next: Vec<FieldChange>, clears: Vec<&'static str> },
    }

    /// 035 FR-011 (the owner's answer 13 A): what the form clears at save when
    /// the type changes, as the fields to clear on `next`: an Action the new
    /// type doesn't use or doesn't allow, and a Barrel length or Capacity it
    /// doesn't use, each only when the edit doesn't set it itself and a value
    /// is recorded.
    fn cleared_by_type(
        conn: &Connection,
        next: &FirearmInput,
        ticked: &[&FieldChange],
    ) -> Result<Vec<FieldChange>, CommandError> {
        let (action_applies, barrel_applies, capacity_applies): (bool, bool, bool) = conn
            .query_row(
                "SELECT action_type_applies, barrel_length_applies, capacity_applies
                 FROM firearm_types WHERE id = :id",
                named_params! { ":id": next.firearm_type_id },
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(CommandError::from_db)?;
        let sets = |key: &str| ticked.iter().any(|c| c.key() == key);
        let mut cleared = Vec::new();
        if let Some(action) = next.action_type_id
            && !sets("actionTypeId")
        {
            let allowed = action_applies && {
                let (mapped, allowed): (bool, bool) = conn
                    .query_row(
                        "SELECT COUNT(*) > 0, COALESCE(SUM(action_type_id = :action), 0) > 0
                         FROM firearm_type_actions WHERE firearm_type_id = :type",
                        named_params! { ":action": action, ":type": next.firearm_type_id },
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .map_err(CommandError::from_db)?;
                !mapped || allowed
            };
            if !allowed {
                cleared.push(FieldChange::ActionTypeId(None));
            }
        }
        if !barrel_applies
            && next.barrel_length_hundredths.is_some()
            && !sets("barrelLengthHundredths")
        {
            cleared.push(FieldChange::BarrelLengthHundredths(None));
        }
        if !capacity_applies && next.capacity.is_some() && !sets("capacity") {
            cleared.push(FieldChange::Capacity(None));
        }
        Ok(cleared)
    }

    /// Checks one record against the new values, without writing.
    fn judge(
        conn: &Connection,
        row: &Row,
        fields: &[FieldChange],
    ) -> Result<(Outcome, Vec<&'static str>), CommandError> {
        let record = row.record();
        let lacks: Vec<&'static str> =
            fields.iter().filter(|f| !f.applies_to(record)).map(FieldChange::key).collect();
        if !row.active() {
            return Ok((Outcome::Disposed, Vec::new()));
        }
        let applicable: Vec<&FieldChange> =
            fields.iter().filter(|f| f.applies_to(record)).collect();
        if applicable.is_empty() {
            return Ok((Outcome::LacksFields, lacks));
        }
        let (previous, before, after, verdict) = match row {
            Row::Firearm(f) => {
                let stored = FirearmInput::from(f.as_ref());
                let mut next = stored.clone();
                for change in &applicable {
                    set_on_firearm(&mut next, change);
                }
                // A changed type clears what it doesn't use (035 FR-011).
                let extras =
                    if applicable.iter().any(|c| matches!(c, FieldChange::FirearmTypeId(_)))
                        && next.firearm_type_id != stored.firearm_type_id
                    {
                        cleared_by_type(conn, &next, &applicable)?
                    } else {
                        Vec::new()
                    };
                for change in &extras {
                    set_on_firearm(&mut next, change);
                }
                let all: Vec<&FieldChange> =
                    applicable.iter().copied().chain(extras.iter()).collect();
                let (before, next) = (stored.normalized(), next.normalized());
                let verdict =
                    if all.iter().any(|c| firearm_value(&before, c) != firearm_value(&next, c)) {
                        firearm_ops::check_firearm_save(conn, f.id, &next, Some(f), true)
                    } else {
                        Ok(())
                    };
                let get = |input: &FirearmInput| -> Vec<FieldChange> {
                    all.iter().map(|c| firearm_value(input, c)).collect()
                };
                (get(&stored), get(&before), get(&next), verdict)
            }
            Row::Accessory(a) => {
                let stored = AccessoryInput::from(a.as_ref());
                let mut next = stored.clone();
                for change in &applicable {
                    set_on_accessory(&mut next, change);
                }
                let (before, next) = (stored.normalized(), next.normalized());
                let verdict = if applicable
                    .iter()
                    .any(|c| accessory_value(&before, c) != accessory_value(&next, c))
                {
                    accessory_ops::check_accessory_save(conn, &next, Some(a))
                } else {
                    Ok(())
                };
                let get = |input: &AccessoryInput| -> Vec<FieldChange> {
                    applicable.iter().map(|c| accessory_value(input, c)).collect()
                };
                (get(&stored), get(&before), get(&next), verdict)
            }
        };
        if before == after {
            return Ok((Outcome::Unchanged, lacks));
        }
        match verdict {
            Ok(()) => {}
            Err(err) if err.code == "VALIDATION_ERROR" => {
                return Ok((Outcome::Refused(err.message), lacks));
            }
            Err(err) => return Err(err),
        }
        let clears = before
            .iter()
            .zip(&after)
            .filter(|(b, a)| a.is_empty() && !b.is_empty())
            .map(|(b, _)| b.key())
            .collect();
        Ok((Outcome::Changing { previous, next: after, clears }, lacks))
    }

    /// Sets `values` on the record, and nothing else but when it changed.
    fn write(
        conn: &Connection,
        record: RecordRef,
        values: &[FieldChange],
    ) -> Result<(), CommandError> {
        if values.is_empty() {
            return Ok(());
        }
        let sets: Vec<String> = values.iter().map(|v| format!("{} = ?", v.column())).collect();
        let mut params: Vec<Value> = values.iter().map(FieldChange::sql_value).collect();
        params.push(Value::Integer(record.id()));
        // `table()` is one of two literals and each column a literal above.
        // Cached: the same statement runs once per record.
        let updated = conn
            .prepare_cached(&format!(
                "UPDATE {} SET {}, updated_at = datetime('now') WHERE id = ?",
                record.table(),
                sets.join(", ")
            ))
            .and_then(|mut stmt| stmt.execute(rusqlite::params_from_iter(params)))
            .map_err(CommandError::from_db)?;
        if updated == 0 {
            return Err(CommandError::not_found(format!(
                "No {} was found with that id.",
                record.noun()
            )));
        }
        Ok(())
    }

    /// The pass behind both commands: judges and writes each record in turn.
    /// With `keep` false it rolls the writes back, so a later record is judged against an earlier one's new
    /// values either way.
    fn run(
        conn: &Connection,
        input: &BulkEditInput,
        keep: bool,
    ) -> Result<BulkEditOutput, CommandError> {
        check_input(conn, input)?;
        let rows = load(conn, &input.records)?;
        conn.execute_batch("SAVEPOINT hd_bulk_edit").map_err(CommandError::from_db)?;
        let done = (|| {
            let mut unchanged = 0;
            let mut left_out: Vec<(LeftOutKind, Option<String>, usize)> = Vec::new();
            let mut leave_out = |kind: LeftOutKind, reason: Option<String>| match left_out
                .iter_mut()
                .find(|(k, r, _)| *k == kind && *r == reason)
            {
                Some(entry) => entry.2 += 1,
                None => left_out.push((kind, reason, 1)),
            };
            let mut lacking: HashMap<&'static str, usize> = HashMap::new();
            let mut clearing: HashMap<&'static str, usize> = HashMap::new();
            let mut changes = Vec::new();
            for row in &rows {
                let (outcome, lacks) = judge(conn, row, &input.fields)?;
                for key in lacks {
                    *lacking.entry(key).or_default() += 1;
                }
                match outcome {
                    Outcome::Disposed => leave_out(LeftOutKind::Disposed, None),
                    Outcome::LacksFields => leave_out(LeftOutKind::LacksFields, None),
                    Outcome::Refused(message) => leave_out(LeftOutKind::Refused, Some(message)),
                    Outcome::Unchanged => unchanged += 1,
                    Outcome::Changing { previous, next, clears } => {
                        write(conn, row.record(), &next)?;
                        for key in clears {
                            *clearing.entry(key).or_default() += 1;
                        }
                        changes.push(BulkChange { record: row.record(), previous });
                    }
                }
            }
            left_out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
            // The request's fields in its order, then any the edit cleared
            // beside them (a type's dependents).
            let by_request = |counts: HashMap<&'static str, usize>| -> Vec<FieldCount> {
                let mut keys: Vec<&'static str> =
                    input.fields.iter().map(FieldChange::key).collect();
                let mut extra: Vec<&'static str> =
                    counts.keys().copied().filter(|k| !keys.contains(k)).collect();
                extra.sort_unstable();
                keys.extend(extra);
                keys.into_iter()
                    .filter_map(|key| {
                        counts.get(key).map(|&count| FieldCount { field: key, count })
                    })
                    .collect()
            };
            Ok(BulkEditOutput {
                counts: BulkEditCounts {
                    changing: changes.len(),
                    unchanged,
                    left_out: left_out
                        .into_iter()
                        .map(|(kind, reason, count)| LeftOut { kind, reason, count })
                        .collect(),
                    not_applicable: by_request(lacking),
                    clearing: by_request(clearing),
                },
                changes,
            })
        })();
        let finish = match (&done, keep) {
            (Ok(_), true) => "RELEASE hd_bulk_edit",
            _ => "ROLLBACK TO hd_bulk_edit; RELEASE hd_bulk_edit",
        };
        conn.execute_batch(finish).map_err(CommandError::from_db)?;
        done
    }

    /// 035 FR-008: what an edit would do, written nowhere.
    pub fn preview_bulk_edit(
        conn: &Connection,
        input: &BulkEditInput,
    ) -> Result<BulkEditCounts, CommandError> {
        run(conn, input, false).map(|out| out.counts)
    }

    /// 035 FR-009: the edit, all or none of it.
    pub fn apply_bulk_edit(
        conn: &Connection,
        input: &BulkEditInput,
    ) -> Result<BulkEditOutput, CommandError> {
        // A failure partway rolls every written record back: the pass keeps
        // its savepoint only when it ends well.
        let out = run(conn, input, true)?;
        if out.counts.changing == 0 {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "None of the selected records can be changed.",
            ));
        }
        Ok(out)
    }

    /// 035 FR-010's Undo: each change's previous values, set again. A page
    /// names them, so each record is checked as the form would save it with
    /// those values (a stored value the record already holds is excused, as in
    /// an edit), and one that fails refuses the whole Undo.
    pub fn restore_bulk_edit(
        conn: &Connection,
        changes: &[BulkChange],
    ) -> Result<RestoreBulkEditOutput, CommandError> {
        check_count(changes.len())?;
        let mut named = std::collections::HashSet::new();
        if changes.iter().any(|c| !named.insert(c.record)) {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "A record is named twice.".to_string(),
            ));
        }
        let records: Vec<RecordRef> = changes.iter().map(|c| c.record).collect();
        let rows = load(conn, &records)?;
        crate::services::mounts::atomically(conn, || {
            for (change, row) in changes.iter().zip(&rows) {
                let mut keys = std::collections::HashSet::new();
                if change.previous.iter().any(|v| !keys.insert(v.key())) {
                    return Err(CommandError::new(
                        "VALIDATION_ERROR",
                        "A field is named twice.".to_string(),
                    ));
                }
                let values: Vec<&FieldChange> =
                    change.previous.iter().filter(|v| v.applies_to(change.record)).collect();
                let settled: Vec<FieldChange> = match row {
                    Row::Firearm(f) => {
                        let mut next = FirearmInput::from(f.as_ref());
                        for value in &values {
                            set_on_firearm(&mut next, value);
                        }
                        let next = next.normalized();
                        firearm_ops::check_firearm_save(conn, f.id, &next, Some(f), true)?;
                        values.iter().map(|v| firearm_value(&next, v)).collect()
                    }
                    Row::Accessory(a) => {
                        let mut next = AccessoryInput::from(a.as_ref());
                        for value in &values {
                            set_on_accessory(&mut next, value);
                        }
                        let next = next.normalized();
                        accessory_ops::check_accessory_save(conn, &next, Some(a))?;
                        values.iter().map(|v| accessory_value(&next, v)).collect()
                    }
                };
                write(conn, change.record, &settled)?;
            }
            Ok(())
        })?;
        Ok(RestoreBulkEditOutput { restored_count: changes.len() })
    }
}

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
