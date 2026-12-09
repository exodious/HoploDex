//! Finding the record here that a record of the other database already is
//! (032 FR-007; 032 research.md §5). The rules are the spreadsheet import's, so
//! a record is recognized the same way whichever way it arrives: its hidden
//! identifier first, among its own kind; then a firearm by make, model and
//! serial number, and a policy by name. An accessory is matched by identifier
//! only.

use rusqlite::{Connection, OptionalExtension, named_params};

use crate::commands::import_export::ops::POLICY_LOOKUP_SQL;
use crate::commands::{CommandError, firearms};
use crate::models::import_database::{Availability, MatchedBy};
use crate::models::record::RecordRef;
use crate::models::restore::Kind;
use crate::services::import_matching::{RecordIdOwner, find_by_record_id, find_match};
use crate::services::restore::compare::{name_of, table, uid_of};

/// The record here that a record of the other database matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub id: i64,
    pub by: MatchedBy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    New,
    Here(Found),
    /// Its identifier is held here by a record of another kind: it can't be
    /// brought in under that identifier, and is not a match.
    Blocked(String),
}

fn text(source: &Connection, sql: &str, id: i64) -> Result<Option<String>, CommandError> {
    source
        .query_row(sql, named_params! { ":id": id }, |row| row.get(0))
        .map_err(CommandError::from_db)
}

/// Matches the record `backup_id` of `kind` in `source` against `conn`.
pub fn find(
    conn: &Connection,
    source: &Connection,
    kind: Kind,
    backup_id: i64,
) -> Result<Outcome, CommandError> {
    let uid = uid_of(source, kind, backup_id)?
        .ok_or_else(|| CommandError::not_found("That record is not in the other database."))?;
    match (find_by_record_id(conn, &uid)?, kind) {
        (Some(RecordIdOwner::Record(RecordRef::Firearm(id))), Kind::Firearm)
        | (Some(RecordIdOwner::Record(RecordRef::Accessory(id))), Kind::Accessory)
        | (Some(RecordIdOwner::Policy(id)), Kind::Policy) => {
            return Ok(Outcome::Here(Found { id, by: MatchedBy::Identifier }));
        }
        (Some(_), _) => {
            return Ok(Outcome::Blocked(
                "Its identifier is held by a different kind of record here.".to_owned(),
            ));
        }
        (None, _) => {}
    }
    Ok(match kind {
        Kind::Firearm => {
            let (make, model, serial, attested, year): (
                String,
                String,
                Option<String>,
                bool,
                Option<i64>,
            ) = source
                .prepare_cached(
                    "SELECT make, model, serial_number, no_serial_attested, year_of_manufacture
                     FROM firearms WHERE id = :id",
                )
                .and_then(|mut stmt| {
                    stmt.query_row(named_params! { ":id": backup_id }, |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
                    })
                })
                .map_err(CommandError::from_db)?;
            let serial = serial.filter(|serial| !serial.trim().is_empty());
            match serial {
                Some(serial) => {
                    match find_match(conn, &make, &model, Some(&serial), attested, year)? {
                        Some(id) => Outcome::Here(Found { id, by: MatchedBy::Serial }),
                        None => Outcome::New,
                    }
                }
                None => Outcome::New,
            }
        }
        Kind::Accessory => Outcome::New,
        Kind::Policy => {
            let name =
                text(source, "SELECT name FROM insurance_policies WHERE id = :id", backup_id)?
                    .unwrap_or_default();
            match conn
                .query_row(POLICY_LOOKUP_SQL, named_params! { ":name": name }, |row| row.get(0))
                .optional()
                .map_err(CommandError::from_db)?
            {
                Some(id) => Outcome::Here(Found { id, by: MatchedBy::Name }),
                None => Outcome::New,
            }
        }
    })
}

/// A record here by name, with "(disposed)" when it is.
pub fn label_here(conn: &Connection, kind: Kind, id: i64) -> Result<String, CommandError> {
    Ok(match kind {
        Kind::Policy => conn
            .query_row(
                "SELECT name FROM insurance_policies WHERE id = :id",
                named_params! { ":id": id },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?,
        _ => {
            let (make, model, nickname, status): (String, String, Option<String>, String) = conn
                .query_row(
                    &format!(
                        "SELECT make, model, {}, status FROM {} WHERE id = :id",
                        if kind == Kind::Firearm { "nickname" } else { "NULL" },
                        table(kind)
                    ),
                    named_params! { ":id": id },
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .map_err(CommandError::from_db)?;
            let name = name_of(&make, &model, nickname.as_deref());
            if status == "disposed" { format!("{name} (disposed)") } else { name }
        }
    })
}

/// Whether "Add as new" is available for a record that is here already: not
/// where 001 FR-032 would be broken (a second active firearm with the same
/// make, model and serial number), and never for a policy (names are unique).
pub fn add_as_new(
    conn: &Connection,
    source: &Connection,
    kind: Kind,
    backup_id: i64,
) -> Result<(Availability, Option<String>), CommandError> {
    Ok(match kind {
        Kind::Policy => (
            Availability::Forbidden,
            Some(
                "A policy with this name is here already, and a policy's name is used once.".into(),
            ),
        ),
        Kind::Accessory => (Availability::Allowed, None),
        Kind::Firearm => {
            let (make, model, serial, year, status): (
                String,
                String,
                Option<String>,
                Option<i64>,
                String,
            ) = source
                .query_row(
                    "SELECT make, model, serial_number, year_of_manufacture, status
                         FROM firearms WHERE id = :id",
                    named_params! { ":id": backup_id },
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
                )
                .map_err(CommandError::from_db)?;
            let clash = match serial.filter(|serial| !serial.trim().is_empty()) {
                Some(serial) if status == "active" => {
                    firearms::ops::find_identity_clash(conn, None, &make, &model, &serial, year)?
                }
                _ => None,
            };
            match clash {
                Some(_) => (
                    Availability::Forbidden,
                    Some(
                        "An active firearm with this make, model and serial number is here already."
                            .into(),
                    ),
                ),
                None => (Availability::Allowed, None),
            }
        }
    })
}
