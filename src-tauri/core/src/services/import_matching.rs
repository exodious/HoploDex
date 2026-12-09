//! Import matching/conflict-resolution key (001 FR-026, FR-030,
//! 001 data-model.md's "Import row shape"): `(make, model, serial_number)`
//! when `no_serial_attested = false`; rows with `no_serial_attested = true`
//! are always treated as new inserts, never matched. Amended by
//! 002 FR-008/US4-5a: a row with identical main marks is not a match when both the row and the
//! candidate have a year of manufacture and the years differ (002 research.md §4). Amended by
//! 006 FR-022: a row's record identifier is matched first, among the records of the row's own kind.

use rusqlite::{Connection, OptionalExtension, named_params};

use crate::commands::CommandError;
use crate::models::record::RecordRef;

/// What holds a record identifier: a firearm or accessory, or (016 FR-009) an
/// insurance policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordIdOwner {
    Record(RecordRef),
    Policy(i64),
}

/// The record, of any kind, that holds this identifier (already parsed,
/// lowercase), active or disposed. The caller decides what a record of
/// another kind means: for a firearm row it is a row error, never a match.
/// Policies are searched too, so no row of one kind can take another kind's
/// identifier (016 research.md §6).
pub fn find_by_record_id(
    conn: &Connection,
    uid: &str,
) -> Result<Option<RecordIdOwner>, CommandError> {
    conn.prepare_cached(
        "SELECT 0, id FROM firearms WHERE uid = :uid
         UNION ALL
         SELECT 1, id FROM accessories WHERE uid = :uid
         UNION ALL
         SELECT 2, id FROM insurance_policies WHERE uid = :uid",
    )
    .and_then(|mut stmt| {
        stmt.query_row(named_params! { ":uid": uid }, |row| {
            let id = row.get(1)?;
            Ok(match row.get::<_, i64>(0)? {
                0 => RecordIdOwner::Record(RecordRef::Firearm(id)),
                1 => RecordIdOwner::Record(RecordRef::Accessory(id)),
                _ => RecordIdOwner::Policy(id),
            })
        })
        .optional()
    })
    .map_err(CommandError::from_db)
}

/// The duplicate-match query. Its three `lower(trim(...))` terms are those of
/// `idx_firearms_identity_key`, so a large import doesn't scan every firearm
/// for every row (008 research.md §19).
pub const FIND_MATCH_SQL: &str = "SELECT id FROM firearms
     WHERE lower(trim(make)) = lower(trim(:make))
       AND lower(trim(model)) = lower(trim(:model))
       AND lower(trim(serial_number)) = lower(trim(:serial_number))
       AND NOT (
           :year IS NOT NULL AND year_of_manufacture IS NOT NULL
           AND year_of_manufacture <> :year
       )
     ORDER BY (status = 'active') DESC, id
     LIMIT 1";

/// Returns the id of an existing firearm matching `(make, model,
/// serial_number)` ignoring letter case and surrounding whitespace (the same
/// comparison as 001 FR-032), or `None` if there is no match, `no_serial_attested`
/// is set (a no-serial row can never match an existing one, even if
/// make/model coincide), or both records have a year of manufacture and the
/// years differ (002 FR-008: the row is a new record, not this one's match).
/// When both an active and a disposed record match, the active one is the
/// match: it is the one 001 FR-032 protects.
pub fn find_match(
    conn: &Connection,
    make: &str,
    model: &str,
    serial_number: Option<&str>,
    no_serial_attested: bool,
    year_of_manufacture: Option<i64>,
) -> Result<Option<i64>, CommandError> {
    if no_serial_attested {
        return Ok(None);
    }
    conn.prepare_cached(FIND_MATCH_SQL)
        .and_then(|mut stmt| {
            stmt.query_row(
                named_params! {
                    ":make": make,
                    ":model": model,
                    ":serial_number": serial_number,
                    ":year": year_of_manufacture,
                },
                |row| row.get(0),
            )
            .optional()
        })
        .map_err(CommandError::from_db)
}
