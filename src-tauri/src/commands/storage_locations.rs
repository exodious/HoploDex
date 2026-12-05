//! 029 contracts/tauri-commands.md: the places a collection is kept, and
//! moving records between them. A record's location is its `storage_location_id`
//! (029 research.md §1), which `services::storage_locations` keeps the same
//! for a mounted record and its host.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, named_params};
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::commands::review::MAX_RECORDS;
use crate::models::record::{RecordCounts, RecordRef};
use crate::models::storage_location::{
    StorageLocation, StorageLocationInput, validate_storage_location_input,
};
use crate::services::mounts::{self, MountGraph};
use crate::services::storage_locations;
use crate::session::scoped::ScopedSession;

/// 029 FR-003: a delete refused because a policy applies only there.
pub const ONLY_FOR_POLICY: &str = "STORAGE_LOCATION_ONLY_FOR_POLICY";

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocationTotals {
    pub firearm_count: usize,
    pub accessory_count: usize,
    pub value: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocationSummary {
    #[serde(flatten)]
    pub location: StorageLocation,
    #[serde(flatten)]
    pub totals: LocationTotals,
    /// Disposed records still kept there (they are in no count or value).
    pub disposed_count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ListStorageLocationsOutput {
    pub locations: Vec<LocationSummary>,
    /// Active records with no location.
    pub unassigned: LocationTotals,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PolicyName {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeletionImpact {
    pub counts: RecordCounts,
    pub disposed_counts: RecordCounts,
    /// Policies limited to chosen locations that list this one.
    pub policies: Vec<PolicyName>,
    /// Those of them for which it is the only one listed.
    pub only_location_of: Vec<PolicyName>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveInput {
    pub records: Vec<RecordRef>,
    pub storage_location_id: Option<i64>,
}

/// A record's location before a move.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocationChange {
    pub record: RecordRef,
    pub previous: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoveOutput {
    pub changes: Vec<LocationChange>,
    /// The chosen records that moved.
    pub moved_count: usize,
    /// Records that went along because they are mounted below a moved one.
    pub mounted_count: usize,
    /// Chosen records left out because they are mounted on something not moving.
    pub mounted_left_out: usize,
    pub disposed_left_out: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreInput {
    pub changes: Vec<LocationChange>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutput {
    pub restored_count: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteOutput {
    pub moved_count: usize,
}

pub mod ops {
    use super::*;

    const NOT_FOUND: &str = "No storage location was found with that id.";

    fn totals(
        conn: &Connection,
        filter: &str,
        id: Option<i64>,
    ) -> Result<LocationTotals, CommandError> {
        let mut out = LocationTotals::default();
        for (table, is_firearm) in [("firearms", true), ("accessories", false)] {
            let (count, value): (i64, i64) = conn
                .query_row(
                    &format!(
                        "SELECT COUNT(*), COALESCE(SUM(estimated_value), 0) FROM {table}
                         WHERE status = 'active' AND {filter}"
                    ),
                    named_params! { ":id": id },
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(CommandError::from_db)?;
            if is_firearm {
                out.firearm_count = count as usize;
            } else {
                out.accessory_count = count as usize;
            }
            out.value = out.value.saturating_add(value);
        }
        Ok(out)
    }

    fn disposed(conn: &Connection, id: i64) -> Result<RecordCounts, CommandError> {
        let count = |table: &str| -> Result<usize, CommandError> {
            conn.query_row::<i64, _, _>(
                &format!(
                    "SELECT COUNT(*) FROM {table}
                     WHERE status = 'disposed' AND storage_location_id = :id"
                ),
                named_params! { ":id": id },
                |row| row.get(0),
            )
            .map(|n| n as usize)
            .map_err(CommandError::from_db)
        };
        Ok(RecordCounts { firearms: count("firearms")?, accessories: count("accessories")? })
    }

    /// 029 FR-002: every location by name, with what is kept there.
    pub fn list_storage_locations(
        conn: &Connection,
    ) -> Result<ListStorageLocationsOutput, CommandError> {
        let locations = conn
            .prepare(
                "SELECT id, name, notes FROM storage_locations
                 ORDER BY name COLLATE NOCASE, id",
            )
            .and_then(|mut stmt| {
                stmt.query_map([], StorageLocation::from_row)?.collect::<Result<Vec<_>, _>>()
            })
            .map_err(CommandError::from_db)?;
        let mut summaries = Vec::with_capacity(locations.len());
        for location in locations {
            let id = location.id;
            let counts = disposed(conn, id)?;
            summaries.push(LocationSummary {
                totals: totals(conn, "storage_location_id = :id", Some(id))?,
                disposed_count: counts.total(),
                location,
            });
        }
        Ok(ListStorageLocationsOutput {
            locations: summaries,
            unassigned: totals(conn, "storage_location_id IS NULL AND :id IS NULL", None)?,
        })
    }

    fn get(conn: &Connection, id: i64) -> Result<StorageLocation, CommandError> {
        conn.query_row(
            "SELECT id, name, notes FROM storage_locations WHERE id = :id",
            named_params! { ":id": id },
            StorageLocation::from_row,
        )
        .optional()
        .map_err(CommandError::from_db)?
        .ok_or_else(|| CommandError::not_found(NOT_FOUND))
    }

    /// The name is taken by another location, ignoring case and surrounding
    /// space (029 FR-001).
    fn check_name_free(
        conn: &Connection,
        name: &str,
        except: Option<i64>,
    ) -> Result<(), CommandError> {
        let taken: bool = conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM storage_locations
                                WHERE trim(name) = :name COLLATE NOCASE AND id IS NOT :except)",
                named_params! { ":name": name, ":except": except },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        if taken {
            let message = "A storage location with this name already exists.";
            return Err(
                CommandError::validation(message, Default::default()).on_field("name", message)
            );
        }
        Ok(())
    }

    pub fn create_storage_location(
        conn: &Connection,
        input: &StorageLocationInput,
    ) -> Result<StorageLocation, CommandError> {
        validate_storage_location_input(input)?;
        let input = input.normalized();
        check_name_free(conn, &input.name, None)?;
        conn.execute(
            "INSERT INTO storage_locations (uid, name, notes, created_at, updated_at)
             VALUES (:uid, :name, :notes, datetime('now'), datetime('now'))",
            named_params! {
                ":uid": crate::services::record_id::generate(),
                ":name": input.name,
                ":notes": input.notes,
            },
        )
        .map_err(CommandError::from_db)?;
        get(conn, conn.last_insert_rowid())
    }

    pub fn update_storage_location(
        conn: &Connection,
        id: i64,
        input: &StorageLocationInput,
    ) -> Result<StorageLocation, CommandError> {
        validate_storage_location_input(input)?;
        let input = input.normalized();
        get(conn, id)?;
        check_name_free(conn, &input.name, Some(id))?;
        conn.execute(
            "UPDATE storage_locations SET name = :name, notes = :notes,
                updated_at = datetime('now') WHERE id = :id",
            named_params! { ":id": id, ":name": input.name, ":notes": input.notes },
        )
        .map_err(CommandError::from_db)?;
        get(conn, id)
    }

    pub fn get_deletion_impact(conn: &Connection, id: i64) -> Result<DeletionImpact, CommandError> {
        get(conn, id)?;
        let totals = totals(conn, "storage_location_id = :id", Some(id))?;
        let mut stmt = conn
            .prepare(
                "SELECT p.id, p.name,
                        (SELECT COUNT(*) FROM insurance_policy_storage_locations o
                          WHERE o.policy_id = p.id) = 1
                 FROM insurance_policy_storage_locations l
                 JOIN insurance_policies p ON p.id = l.policy_id
                 WHERE l.storage_location_id = :id
                 ORDER BY p.name COLLATE NOCASE, p.id",
            )
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(named_params! { ":id": id }, |row| {
                Ok((PolicyName { id: row.get(0)?, name: row.get(1)? }, row.get::<_, bool>(2)?))
            })
            .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
            .map_err(CommandError::from_db)?;
        Ok(DeletionImpact {
            counts: RecordCounts {
                firearms: totals.firearm_count,
                accessories: totals.accessory_count,
            },
            disposed_counts: disposed(conn, id)?,
            only_location_of: rows
                .iter()
                .filter(|(_, only)| *only)
                .map(|(p, _)| p.clone())
                .collect(),
            policies: rows.into_iter().map(|(p, _)| p).collect(),
        })
    }

    /// 029 FR-003: moves every record there (disposed ones too) to
    /// `move_records_to`, takes the location off the policies that list it, and
    /// deletes it, in one transaction. Refused while it is the only location
    /// a policy lists.
    pub fn delete_storage_location(
        conn: &Connection,
        id: i64,
        move_records_to: Option<i64>,
    ) -> Result<DeleteOutput, CommandError> {
        let impact = get_deletion_impact(conn, id)?;
        if !impact.only_location_of.is_empty() {
            let names: Vec<String> =
                impact.only_location_of.iter().map(|p| p.name.clone()).collect();
            return Err(CommandError::new(
                ONLY_FOR_POLICY,
                format!(
                    "{} applies only at this storage location. Choose another location for it, \
                     or let it apply at every location, before deleting this one.",
                    names.join(", ")
                ),
            ));
        }
        if move_records_to == Some(id) {
            return Err(CommandError::validation(
                "Choose another storage location.",
                Default::default(),
            )
            .on_field("moveRecordsTo", "Choose another storage location."));
        }
        storage_locations::check_input(conn, move_records_to)
            .map_err(|e| e.on_field("moveRecordsTo", "That storage location no longer exists."))?;
        let tx = conn.unchecked_transaction().map_err(CommandError::from_db)?;
        let mut moved_count = 0;
        for table in ["firearms", "accessories"] {
            moved_count += conn
                .execute(
                    &format!(
                        "UPDATE {table} SET storage_location_id = :to WHERE storage_location_id = :id"
                    ),
                    named_params! { ":to": move_records_to, ":id": id },
                )
                .map_err(CommandError::from_db)?;
        }
        conn.execute(
            "DELETE FROM insurance_policy_storage_locations WHERE storage_location_id = :id",
            named_params! { ":id": id },
        )
        .map_err(CommandError::from_db)?;
        conn.execute("DELETE FROM storage_locations WHERE id = :id", named_params! { ":id": id })
            .map_err(CommandError::from_db)?;
        tx.commit().map_err(CommandError::from_db)?;
        // Its name and notes are user text: return the space, leaving none of
        // it behind, as deleting a record does (#366).
        crate::db::reclaim_freed_space(conn);
        Ok(DeleteOutput { moved_count })
    }

    fn check_count(count: usize) -> Result<(), CommandError> {
        if count == 0 || count > MAX_RECORDS {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                format!("Choose from 1 to {MAX_RECORDS} records."),
            ));
        }
        Ok(())
    }

    /// Each record's status (`true` = active) and location, `NOT_FOUND` when one is gone.
    fn current(
        conn: &Connection,
        records: &[RecordRef],
    ) -> Result<HashMap<RecordRef, (bool, Option<i64>)>, CommandError> {
        let mut found = HashMap::with_capacity(records.len());
        for (table, wrap) in [
            ("firearms", RecordRef::Firearm as fn(i64) -> RecordRef),
            ("accessories", RecordRef::Accessory as fn(i64) -> RecordRef),
        ] {
            let ids: Vec<i64> =
                records.iter().filter(|r| r.table() == table).map(|r| r.id()).collect();
            if ids.is_empty() {
                continue;
            }
            let json = serde_json::to_string(&ids).map_err(|_| {
                CommandError::new("INTERNAL_ERROR", "An unexpected error occurred.")
            })?;
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT id, status = 'active', storage_location_id FROM {table}
                     WHERE id IN (SELECT value FROM json_each(:ids))"
                ))
                .map_err(CommandError::from_db)?;
            let rows = stmt
                .query_map(named_params! { ":ids": json }, |row| {
                    Ok((wrap(row.get(0)?), (row.get(1)?, row.get(2)?)))
                })
                .map_err(CommandError::from_db)?;
            for row in rows {
                let (record, state) = row.map_err(CommandError::from_db)?;
                found.insert(record, state);
            }
        }
        if let Some(missing) = records.iter().find(|r| !found.contains_key(r)) {
            return Err(CommandError::not_found(format!(
                "No {} was found with that id.",
                missing.noun()
            )));
        }
        Ok(found)
    }

    /// Writes each record's location, one statement per kind.
    fn write(conn: &Connection, places: &[(RecordRef, Option<i64>)]) -> Result<(), CommandError> {
        for table in ["firearms", "accessories"] {
            let rows: Vec<(i64, Option<i64>)> = places
                .iter()
                .filter(|(r, _)| r.table() == table)
                .map(|(r, l)| (r.id(), *l))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let json = serde_json::to_string(&rows).map_err(|_| {
                CommandError::new("INTERNAL_ERROR", "An unexpected error occurred.")
            })?;
            conn.execute(
                &format!(
                    "UPDATE {table} SET storage_location_id = changed.value ->> 1
                     FROM json_each(:rows) AS changed
                     WHERE {table}.id = changed.value ->> 0"
                ),
                named_params! { ":rows": json },
            )
            .map_err(CommandError::from_db)?;
        }
        Ok(())
    }

    /// 029 FR-005: moves the chosen records, and what is mounted below them,
    /// to `location`. A disposed record, and a mounted one whose host isn't
    /// moving, are left out and counted.
    pub fn move_to_storage_location(
        conn: &Connection,
        records: &[RecordRef],
        location: Option<i64>,
    ) -> Result<MoveOutput, CommandError> {
        check_count(records.len())?;
        storage_locations::check_input(conn, location)?;
        let mut seen = HashSet::new();
        let chosen: Vec<RecordRef> = records.iter().copied().filter(|r| seen.insert(*r)).collect();
        let states = current(conn, &chosen)?;
        let active: Vec<RecordRef> = chosen.iter().copied().filter(|r| states[r].0).collect();
        let disposed_left_out = chosen.len() - active.len();
        let graph = MountGraph::load(conn)?;
        // What moves: the active records that aren't mounted, and everything
        // mounted below them at any depth (a disposed record is in no mount).
        let tops: Vec<RecordRef> =
            active.iter().copied().filter(|r| graph.host_of(*r).is_none()).collect();
        let mut moving: Vec<RecordRef> = tops.clone();
        let mut in_moving: HashSet<RecordRef> = tops.iter().copied().collect();
        for top in &tops {
            for (below, _, _) in graph.below(*top) {
                if in_moving.insert(below) {
                    moving.push(below);
                }
            }
        }
        let moved_count = chosen.iter().filter(|r| in_moving.contains(r)).count();
        if moved_count == 0 {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "None of the chosen records can be moved. A disposed record can't be, and one \
                 mounted on something goes where that goes.",
            ));
        }
        let mounted_left_out =
            active.len() - active.iter().filter(|r| in_moving.contains(r)).count();
        let others: Vec<RecordRef> =
            moving.iter().copied().filter(|r| !states.contains_key(r)).collect();
        let other_states = current(conn, &others)?;
        let previous = |r: &RecordRef| states.get(r).or_else(|| other_states.get(r)).map(|s| s.1);
        let changes: Vec<LocationChange> = moving
            .iter()
            .map(|r| LocationChange { record: *r, previous: previous(r).flatten() })
            .collect();
        let places: Vec<(RecordRef, Option<i64>)> = moving.iter().map(|r| (*r, location)).collect();
        mounts::atomically(conn, || write(conn, &places))?;
        Ok(MoveOutput {
            moved_count,
            mounted_count: moving.len() - moved_count,
            mounted_left_out,
            disposed_left_out,
            changes,
        })
    }

    /// 029 FR-005's Undo: each record back where [`move_to_storage_location`]
    /// found it. A record that is mounted now goes where its host is, so is
    /// skipped; what is mounted below a restored one follows it.
    pub fn restore_storage_locations(
        conn: &Connection,
        changes: &[LocationChange],
    ) -> Result<RestoreOutput, CommandError> {
        check_count(changes.len())?;
        for location in changes.iter().filter_map(|c| c.previous).collect::<HashSet<_>>() {
            if !storage_locations::exists(conn, location)? {
                return Err(CommandError::not_found(NOT_FOUND));
            }
        }
        let records: Vec<RecordRef> = changes.iter().map(|c| c.record).collect();
        current(conn, &records)?;
        let graph = MountGraph::load(conn)?;
        let restoring: Vec<&LocationChange> =
            changes.iter().filter(|c| graph.host_of(c.record).is_none()).collect();
        mounts::atomically(conn, || {
            let places: Vec<(RecordRef, Option<i64>)> =
                restoring.iter().map(|c| (c.record, c.previous)).collect();
            write(conn, &places)?;
            for change in &restoring {
                storage_locations::spread(conn, change.record)?;
            }
            Ok(())
        })?;
        Ok(RestoreOutput { restored_count: restoring.len() })
    }
}

#[tauri::command]
pub async fn list_storage_locations(
    session: ScopedSession,
) -> Result<ListStorageLocationsOutput, CommandError> {
    session.read(ops::list_storage_locations)
}

#[tauri::command]
pub async fn create_storage_location(
    input: StorageLocationInput,
    session: ScopedSession,
) -> Result<StorageLocation, CommandError> {
    session.write(|conn| ops::create_storage_location(conn, &input))
}

#[tauri::command]
pub async fn update_storage_location(
    id: i64,
    input: StorageLocationInput,
    session: ScopedSession,
) -> Result<StorageLocation, CommandError> {
    session.write(|conn| ops::update_storage_location(conn, id, &input))
}

#[tauri::command]
pub async fn get_storage_location_deletion_impact(
    id: i64,
    session: ScopedSession,
) -> Result<DeletionImpact, CommandError> {
    session.read(|conn| ops::get_deletion_impact(conn, id))
}

#[tauri::command]
pub async fn delete_storage_location(
    id: i64,
    move_records_to: Option<i64>,
    session: ScopedSession,
) -> Result<DeleteOutput, CommandError> {
    session.write(|conn| ops::delete_storage_location(conn, id, move_records_to))
}

#[tauri::command]
pub async fn move_to_storage_location(
    input: MoveInput,
    session: ScopedSession,
) -> Result<MoveOutput, CommandError> {
    session.write(|conn| {
        ops::move_to_storage_location(conn, &input.records, input.storage_location_id)
    })
}

#[tauri::command]
pub async fn restore_storage_locations(
    input: RestoreInput,
    session: ScopedSession,
) -> Result<RestoreOutput, CommandError> {
    session.write(|conn| ops::restore_storage_locations(conn, &input.changes))
}
