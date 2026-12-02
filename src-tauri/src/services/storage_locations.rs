//! 029 research.md §1: a record's `storage_location_id` is always its
//! effective location, and a mounted record's is its host's (029 FR-004). The
//! writers that can break that call [`settle`] afterwards; an unmount writes
//! nothing, so the record keeps what it had.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, named_params};

use crate::commands::CommandError;
use crate::models::record::RecordRef;
use crate::services::mounts::{self, MAX_MOUNT_DEPTH};

fn table(record: RecordRef) -> &'static str {
    match record {
        RecordRef::Firearm(_) => "firearms",
        RecordRef::Accessory(_) => "accessories",
    }
}

/// Whether a location with this id exists.
pub fn exists(conn: &Connection, id: i64) -> Result<bool, CommandError> {
    conn.query_row(
        "SELECT 1 FROM storage_locations WHERE id = :id",
        named_params! { ":id": id },
        |_| Ok(()),
    )
    .optional()
    .map(|found| found.is_some())
    .map_err(CommandError::from_db)
}

/// The location a record is saved with; `None` when it has none or doesn't exist.
pub fn location_of(conn: &Connection, record: RecordRef) -> Result<Option<i64>, CommandError> {
    conn.query_row(
        &format!("SELECT storage_location_id FROM {} WHERE id = :id", table(record)),
        named_params! { ":id": record.id() },
        |row| row.get(0),
    )
    .optional()
    .map(Option::flatten)
    .map_err(CommandError::from_db)
}

/// Writes `location` on the record alone.
pub fn set_location(
    conn: &Connection,
    record: RecordRef,
    location: Option<i64>,
) -> Result<(), CommandError> {
    conn.prepare_cached(&format!(
        "UPDATE {} SET storage_location_id = :location WHERE id = :id AND storage_location_id IS NOT :location",
        table(record)
    ))
    .and_then(|mut stmt| stmt.execute(named_params! { ":location": location, ":id": record.id() }))
    .map_err(CommandError::from_db)?;
    Ok(())
}

/// Every record mounted below `host`, at any depth: one indexed query per
/// host, bounded by the depth limit.
pub fn below(conn: &Connection, host: RecordRef) -> Result<Vec<RecordRef>, CommandError> {
    let mut found: Vec<RecordRef> = Vec::new();
    let mut seen: HashSet<RecordRef> = HashSet::from([host]);
    let mut level = vec![host];
    for _ in 0..=MAX_MOUNT_DEPTH {
        let mut next = Vec::new();
        for parent in level {
            let column = match parent {
                RecordRef::Firearm(_) => "host_firearm_id",
                RecordRef::Accessory(_) => "host_accessory_id",
            };
            let mut stmt = conn
                .prepare_cached(&format!(
                    "SELECT item_firearm_id, item_accessory_id FROM mounts WHERE {column} = :id"
                ))
                .map_err(CommandError::from_db)?;
            let items = stmt
                .query_map(named_params! { ":id": parent.id() }, |row| {
                    let firearm: Option<i64> = row.get(0)?;
                    let accessory: Option<i64> = row.get(1)?;
                    Ok(firearm.map(RecordRef::Firearm).or(accessory.map(RecordRef::Accessory)))
                })
                .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
                .map_err(CommandError::from_db)?;
            for item in items.into_iter().flatten() {
                if seen.insert(item) {
                    found.push(item);
                    next.push(item);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    Ok(found)
}

/// Gives everything mounted below `record` the record's location.
pub fn spread(conn: &Connection, record: RecordRef) -> Result<(), CommandError> {
    let location = location_of(conn, record)?;
    for item in below(conn, record)? {
        set_location(conn, item, location)?;
    }
    Ok(())
}

/// After a record was saved or mounted: if it is mounted it takes its host's
/// location, then what is mounted on it takes its own (029 FR-004).
pub fn settle(conn: &Connection, record: RecordRef) -> Result<(), CommandError> {
    if let Some(host) = mounts::host_of_record(conn, record)? {
        let location = location_of(conn, host)?;
        set_location(conn, record, location)?;
    }
    spread(conn, record)
}

/// A record's input names a location that exists (029 data-model.md "Validation").
pub fn check_input(conn: &Connection, location: Option<i64>) -> Result<(), CommandError> {
    match location {
        Some(id) if !exists(conn, id)? => {
            let message = "That storage location no longer exists.";
            Err(CommandError::validation(message, Default::default())
                .on_field("storageLocationId", message))
        }
        _ => Ok(()),
    }
}
