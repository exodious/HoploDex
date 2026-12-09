//! Still current, Mark verified and their Undo (023 FR-003, FR-006 to FR-008; 036 FR-013;
//! 023 contracts/tauri-commands.md; 023 research.md §3). Each changes one column of
//! the records it names and nothing else, so it never re-checks the rest of a
//! record.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, named_params};
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::models::record::RecordRef;
use crate::models::rules::{FieldErrors, checked_review_day};
use crate::services::mounts::{self, MountGraph};
use crate::services::review_dates;
use crate::session::scoped::ScopedSession;

/// The most records one Mark verified or Undo names: well past any collection
/// the budgets plan for (10,000), and a bound on what the page can send.
pub const MAX_RECORDS: usize = 50_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmValueInput {
    pub record: RecordRef,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmValueOutput {
    pub value_updated_on: String,
}

/// 036 FR-013, FR-015: the value date Still current replaced, to put back.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreValueDateInput {
    pub record: RecordRef,
    pub previous: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreValueDateOutput {
    pub value_updated_on: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkVerifiedInput {
    pub records: Vec<RecordRef>,
}

/// A record's verification date before an action changed it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedChange {
    pub record: RecordRef,
    pub previous: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarkVerifiedOutput {
    pub verified_on: String,
    pub changes: Vec<VerifiedChange>,
    /// The active records chosen, after removing repeats.
    pub marked_count: usize,
    /// Records marked because they are mounted below one chosen.
    pub mounted_count: usize,
    /// Chosen records left out because they are disposed.
    pub disposed_left_out: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreVerifiedInput {
    pub changes: Vec<VerifiedChange>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreVerifiedOutput {
    pub restored_count: usize,
}

pub mod ops {
    use super::*;

    /// A record's status and estimated value, or `NOT_FOUND`.
    fn status_and_value(
        conn: &Connection,
        record: RecordRef,
    ) -> Result<(String, Option<i64>), CommandError> {
        // `table()` is one of two literals, never input.
        conn.query_row(
            &format!("SELECT status, estimated_value FROM {} WHERE id = :id", record.table()),
            named_params! { ":id": record.id() },
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(CommandError::from_db)?
        .ok_or_else(|| {
            CommandError::not_found(format!("No {} was found with that id.", record.noun()))
        })
    }

    /// 023 FR-003: Still current. Sets an active, valued record's value date
    /// to today without changing the amount.
    pub fn confirm_value(
        conn: &Connection,
        record: RecordRef,
    ) -> Result<ConfirmValueOutput, CommandError> {
        let (status, value) = status_and_value(conn, record)?;
        if status != "active" {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                format!("A disposed {} has no value to keep current.", record.noun()),
            ));
        }
        if value.is_none() {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                format!("This {} has no estimated value to mark as current.", record.noun()),
            ));
        }
        let today = review_dates::day(review_dates::today());
        conn.execute(
            &format!("UPDATE {} SET value_updated_on = :today WHERE id = :id", record.table()),
            named_params! { ":today": today, ":id": record.id() },
        )
        .map_err(CommandError::from_db)?;
        Ok(ConfirmValueOutput { value_updated_on: today })
    }

    /// 036 FR-013, FR-015, 036 contracts/tauri-commands.md: Still current's
    /// Undo. Puts one record's value date back, checked as a form's is, and
    /// changes nothing else. A record with no estimated value has no date.
    pub fn restore_value_date(
        conn: &Connection,
        record: RecordRef,
        previous: &Option<String>,
    ) -> Result<RestoreValueDateOutput, CommandError> {
        let (_, value) = status_and_value(conn, record)?;
        let mut errors = FieldErrors::new();
        let day = checked_review_day(
            "valueUpdatedOn",
            "Value updated",
            previous,
            review_dates::today(),
            &mut errors,
        );
        if day.is_some() && value.is_none() {
            errors
                .insert("valueUpdatedOn".into(), "Value updated needs an estimated value.".into());
        }
        if !errors.is_empty() {
            return Err(CommandError::validation("The date to restore was refused.", errors));
        }
        let day = day.map(review_dates::day);
        conn.execute(
            &format!("UPDATE {} SET value_updated_on = :day WHERE id = :id", record.table()),
            named_params! { ":day": day, ":id": record.id() },
        )
        .map_err(CommandError::from_db)?;
        Ok(RestoreValueDateOutput { value_updated_on: day })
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

    /// Each record's status and verification date, by kind, for the ids
    /// given; `NOT_FOUND` names the first missing one's kind.
    fn current(
        conn: &Connection,
        records: &[RecordRef],
    ) -> Result<std::collections::HashMap<RecordRef, (bool, Option<String>)>, CommandError> {
        let mut found = std::collections::HashMap::with_capacity(records.len());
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
                    "SELECT id, status = 'active', verified_on FROM {table}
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

    /// Sets each record's verification date, one statement per kind.
    fn set_verified(
        conn: &Connection,
        dates: &[(RecordRef, Option<String>)],
    ) -> Result<(), CommandError> {
        for table in ["firearms", "accessories"] {
            let rows: Vec<(i64, Option<&str>)> = dates
                .iter()
                .filter(|(r, _)| r.table() == table)
                .map(|(r, d)| (r.id(), d.as_deref()))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let json = serde_json::to_string(&rows).map_err(|_| {
                CommandError::new("INTERNAL_ERROR", "An unexpected error occurred.")
            })?;
            conn.execute(
                &format!(
                    "UPDATE {table} SET verified_on = changed.value ->> 1
                     FROM json_each(:rows) AS changed
                     WHERE {table}.id = changed.value ->> 0"
                ),
                named_params! { ":rows": json },
            )
            .map_err(CommandError::from_db)?;
        }
        Ok(())
    }

    /// 023 FR-006 to FR-008: today for every active record named and every
    /// active record mounted below one, each once; disposed ones are left out.
    pub fn mark_verified(
        conn: &Connection,
        records: &[RecordRef],
    ) -> Result<MarkVerifiedOutput, CommandError> {
        check_count(records.len())?;
        let mut seen = HashSet::new();
        let chosen: Vec<RecordRef> = records.iter().copied().filter(|r| seen.insert(*r)).collect();
        let states = current(conn, &chosen)?;
        let active: Vec<RecordRef> = chosen.iter().copied().filter(|r| states[r].0).collect();
        let disposed_left_out = chosen.len() - active.len();
        if active.is_empty() {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "A disposed record can't be marked verified.",
            ));
        }
        // What is mounted below the chosen records is active: a disposed
        // record is in no mount (006 FR-014).
        let graph = MountGraph::load(conn)?;
        let mut marked: HashSet<RecordRef> = active.iter().copied().collect();
        let mut below = Vec::new();
        for record in &active {
            for (mounted, _, _) in graph.below(*record) {
                if marked.insert(mounted) {
                    below.push(mounted);
                }
            }
        }
        let below_states = current(conn, &below)?;
        let today = review_dates::day(review_dates::today());
        let changes: Vec<VerifiedChange> = active
            .iter()
            .map(|r| VerifiedChange { record: *r, previous: states[r].1.clone() })
            .chain(
                below
                    .iter()
                    .map(|r| VerifiedChange { record: *r, previous: below_states[r].1.clone() }),
            )
            .collect();
        let dates: Vec<(RecordRef, Option<String>)> =
            changes.iter().map(|c| (c.record, Some(today.clone()))).collect();
        mounts::atomically(conn, || set_verified(conn, &dates))?;
        Ok(MarkVerifiedOutput {
            verified_on: today,
            marked_count: active.len(),
            mounted_count: below.len(),
            disposed_left_out,
            changes,
        })
    }

    /// 023 FR-007's Undo: each record's verification date back to what
    /// [`mark_verified`] returned, each checked as a form's date is.
    pub fn restore_verified(
        conn: &Connection,
        changes: &[VerifiedChange],
    ) -> Result<RestoreVerifiedOutput, CommandError> {
        check_count(changes.len())?;
        let today = review_dates::today();
        let mut errors = FieldErrors::new();
        let mut dates: Vec<(RecordRef, Option<String>)> = Vec::with_capacity(changes.len());
        for change in changes {
            // The day as checked, not as sent: trimmed, and a blank one is none,
            // as a form's is.
            let day = checked_review_day(
                "verifiedOn",
                "Last verified",
                &change.previous,
                today,
                &mut errors,
            );
            if !errors.is_empty() {
                return Err(CommandError::validation("A date to restore was refused.", errors));
            }
            dates.push((change.record, day.map(crate::services::review_dates::day)));
        }
        let records: Vec<RecordRef> = changes.iter().map(|c| c.record).collect();
        current(conn, &records)?;
        mounts::atomically(conn, || set_verified(conn, &dates))?;
        Ok(RestoreVerifiedOutput { restored_count: changes.len() })
    }
}

#[tauri::command]
pub async fn confirm_value(
    input: ConfirmValueInput,
    session: ScopedSession,
) -> Result<ConfirmValueOutput, CommandError> {
    session.write(|conn| ops::confirm_value(conn, input.record))
}

#[tauri::command]
pub async fn restore_value_date(
    input: RestoreValueDateInput,
    session: ScopedSession,
) -> Result<RestoreValueDateOutput, CommandError> {
    session.write(|conn| ops::restore_value_date(conn, input.record, &input.previous))
}

#[tauri::command]
pub async fn mark_verified(
    input: MarkVerifiedInput,
    session: ScopedSession,
) -> Result<MarkVerifiedOutput, CommandError> {
    session.write(|conn| ops::mark_verified(conn, &input.records))
}

#[tauri::command]
pub async fn restore_verified(
    input: RestoreVerifiedInput,
    session: ScopedSession,
) -> Result<RestoreVerifiedOutput, CommandError> {
    session.write(|conn| ops::restore_verified(conn, &input.changes))
}
