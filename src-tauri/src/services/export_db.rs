//! Copying a scope of the open database into a new, empty one (037). The records
//! go through 032's copy, written the other way round: the open database is
//! the one read and the new database the one saved, as one record at a time
//! of a batch that is all or nothing. Storage locations are made first, with
//! their own identifiers, so the copy finds each record's place there.

use std::cell::Cell;

use rusqlite::{Connection, named_params};

use crate::commands::CommandError;
use crate::commands::import_export::ExportRecords;
use crate::models::database::OperationKind;
use crate::models::import_database::{How, ImportAnswers, ImportChoice};
use crate::models::restore::Kind;
use crate::services::import_db::apply::{RunMode, run};
use crate::services::mounts;

/// What a copy wrote (037 FR-012).
#[derive(Debug, Clone, Default)]
pub struct Copied {
    pub firearms: u64,
    pub accessories: u64,
    pub policies: u64,
    pub storage_locations: u64,
    pub photos: u64,
    pub documents: u64,
    /// Each item that arrived unmounted, with why (037 FR-009).
    pub unmounted: Vec<String>,
}

fn json_ids(ids: &[i64]) -> String {
    serde_json::to_string(ids).expect("integers serialize")
}

/// Makes the scope's storage locations in `target`, with their identifiers,
/// names, notes and dates as they are in `source` (037 FR-007).
fn copy_locations(
    source: &Connection,
    target: &Connection,
    ids: &[i64],
) -> Result<u64, CommandError> {
    type Row = (String, String, Option<String>, String, String);
    let rows: Vec<Row> = source
        .prepare(
            "SELECT uid, name, notes, created_at, updated_at FROM storage_locations
             WHERE id IN (SELECT value FROM json_each(:ids)) ORDER BY id",
        )
        .and_then(|mut stmt| {
            stmt.query_map(named_params! { ":ids": json_ids(ids) }, |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
            })?
            .collect()
        })
        .map_err(CommandError::from_db)?;
    mounts::atomically(target, || {
        for (uid, name, notes, created, updated) in &rows {
            target
                .execute(
                    "INSERT INTO storage_locations (uid, name, notes, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![uid, name, notes, created, updated],
                )
                .map_err(CommandError::from_db)?;
        }
        Ok(())
    })?;
    Ok(rows.len() as u64)
}

/// Copies `records` of `source` into the empty `target`, all or nothing.
/// `progress(done, total)` is told as each record is saved; `cancel` is asked
/// as each is planned, before each is saved and before each of its photos and
/// documents, and a stop is the `Export` operation's (037 FR-013).
pub fn copy(
    source: &Connection,
    target: &Connection,
    records: &ExportRecords,
    today: &str,
    progress: &dyn Fn(usize, usize),
    cancel: &dyn Fn() -> bool,
) -> Result<Copied, CommandError> {
    let choices: Vec<ImportChoice> = [
        (Kind::Policy, &records.policy_ids),
        (Kind::Firearm, &records.firearm_ids),
        (Kind::Accessory, &records.accessory_ids),
    ]
    .into_iter()
    .flat_map(|(kind, ids)| {
        ids.iter().map(move |id| ImportChoice { kind, backup_id: *id, how: How::New })
    })
    .collect();
    let total = choices.len();
    let storage_locations = copy_locations(source, target, &records.storage_location_ids)?;
    // shortcut: `run` asks `cancel` twice per record (before it plans and before it saves), so
    // the asks before this one, halved, are the records done; upgrade to a progress argument if it ever asks differently.
    let asked = Cell::new(0usize);
    let ran = run(
        target,
        source,
        &choices,
        &ImportAnswers::default(),
        RunMode::Export(cancel),
        today,
        &|| {
            asked.set(asked.get() + 1);
            progress((asked.get() - 1) / 2, total);
            cancel()
        },
    )
    .map_err(|err| {
        if err.code == "OPERATION_STOPPED" {
            CommandError::operation_stopped(OperationKind::Export, None, None)
        } else {
            err
        }
    })?;
    progress(total, total);
    let result = ran.result;
    let created = result.created;
    Ok(Copied {
        firearms: created.firearms,
        accessories: created.accessories,
        policies: created.policies,
        storage_locations,
        photos: result.photos,
        documents: result.documents,
        unmounted: ran.check.unmounted,
    })
}
