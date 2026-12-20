//! How a listed change reads on a screen (042 Clarification 1): the record's
//! name and, for a choice, what each copy holds in the field group, as text.
//! Built from the readers restore's comparison uses (031), so the words agree
//! with it. Nothing here is written anywhere.

use rusqlite::{Connection, OptionalExtension};

use super::compare::{is_attachment, owner_of};
use super::values;
use crate::models::restore::Kind;
use crate::services::restore::compare::{groups_of, name_of, record_map, show};

fn kind_of(kind: &str) -> Option<Kind> {
    match kind {
        "firearm" => Some(Kind::Firearm),
        "accessory" => Some(Kind::Accessory),
        "policy" => Some(Kind::Policy),
        _ => None,
    }
}

/// The name of a record, policy or place in `conn`, or of the one a photo or
/// document belongs to; `None` when `conn` doesn't hold it.
pub fn label(conn: &Connection, kind: &str, uid: &str) -> Option<String> {
    if is_attachment(kind) {
        let (owner_kind, owner) = owner_of(conn, kind, uid).ok().flatten()?;
        return label(conn, &owner_kind, &owner);
    }
    let table = values::table(kind);
    match kind {
        "firearm" | "accessory" => conn
            .query_row(
                &format!("SELECT make, model, nickname FROM {table} WHERE uid = ?1"),
                [uid],
                |r| {
                    Ok(name_of(
                        &r.get::<_, String>(0)?,
                        &r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?.as_deref(),
                    ))
                },
            )
            .optional()
            .ok()
            .flatten(),
        _ => conn
            .query_row(&format!("SELECT name FROM {table} WHERE uid = ?1"), [uid], |r| r.get(0))
            .optional()
            .ok()
            .flatten(),
    }
}

/// What `conn` holds in a field group, as text: `None` for a thing it doesn't
/// hold, and for a group that has no readable words (a mount, a main photo).
pub fn value(conn: &Connection, kind: &str, uid: &str, group: &str) -> Option<String> {
    if let Some(record) = kind_of(kind) {
        let id = values::id_of(conn, kind, uid).ok().flatten()?;
        let cols = groups_of(record).iter().find(|g| g.name == group)?.cols;
        let map = record_map(conn, record, id).ok()?;
        return Some(show(conn, cols, &map));
    }
    // A place has a name and notes.
    if kind == "location" && matches!(group, "name" | "notes") {
        let text: Option<String> = conn
            .query_row(
                &format!("SELECT {group} FROM storage_locations WHERE uid = ?1"),
                [uid],
                |r| r.get(0),
            )
            .optional()
            .ok()??;
        return Some(text.filter(|t| !t.is_empty()).unwrap_or_else(|| "None".to_owned()));
    }
    None
}
