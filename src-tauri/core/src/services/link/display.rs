//! How a listed change reads on a screen (042 Clarification 1): the record's
//! name and, for a choice, what each copy holds in the field group, as text.
//! Built from the readers restore's comparison uses (031), so the words agree
//! with it. Nothing here is written anywhere.

use rusqlite::{Connection, OptionalExtension};

use super::compare::{Item, Unseen, is_attachment, owner_of};
use super::values;
use crate::models::restore::Kind;
use crate::services::restore::compare::{
    Attachment, dollars, enum_label, groups_of, name_of, record_map, show,
};

fn kind_of(kind: &str) -> Option<Kind> {
    match kind {
        "firearm" => Some(Kind::Firearm),
        "accessory" => Some(Kind::Accessory),
        "policy" => Some(Kind::Policy),
        _ => None,
    }
}

/// The words for a field group of a kind of thing; for a whole thing added or
/// deleted, what it is.
pub(crate) fn group_label(kind: &str, group: &str) -> String {
    if let Some(found) = kind_of(kind).and_then(|k| groups_of(k).iter().find(|g| g.name == group)) {
        return found.label.to_owned();
    }
    match group {
        "storageLocation" => "Storage location",
        "coverage" => "Insurance coverage",
        "mainPhoto" => "Main photo",
        "mount" => "Mounted on",
        "dispositionHistory" => "Disposition history",
        "name" => "Name",
        "notes" => "Notes",
        "added" | "deleted" => match kind {
            "location" => "Location",
            "policy" => "Policy",
            "photo" => "Photo",
            "document" => "Document",
            _ => "Record",
        },
        other => return other.to_owned(),
    }
    .to_owned()
}

/// The identifier of the record a photo or document belongs to in `conn`;
/// `None` for anything else, and for one `conn` doesn't hold.
pub fn owner(conn: &Connection, kind: &str, uid: &str) -> Option<String> {
    if !is_attachment(kind) {
        return None;
    }
    owner_of(conn, kind, uid).ok().flatten().map(|(_, owner)| owner)
}

fn text(conn: &Connection, query: &str, uid: &str) -> Option<String> {
    conn.query_row(query, [uid], |r| r.get::<_, Option<String>>(0)).optional().ok()??
}

/// The name of a record, policy or place in `conn`, or of the one a photo or
/// document belongs to; `None` when `conn` doesn't hold it. A record's name
/// ends with its serial number, to tell two of a model apart (042 FR-008).
pub fn label(conn: &Connection, kind: &str, uid: &str) -> Option<String> {
    if is_attachment(kind) {
        let (owner_kind, owner) = owner_of(conn, kind, uid).ok().flatten()?;
        return label(conn, &owner_kind, &owner);
    }
    let table = values::table(kind);
    match kind {
        "firearm" | "accessory" => {
            let nickname = if kind == "firearm" { "nickname" } else { "NULL" };
            conn.query_row(
                &format!(
                    "SELECT make, model, {nickname}, serial_number FROM {table} WHERE uid = ?1"
                ),
                [uid],
                |r| {
                    let name = name_of(
                        &r.get::<_, String>(0)?,
                        &r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?.as_deref(),
                    );
                    Ok(match r.get::<_, Option<String>>(3)? {
                        Some(serial) if !serial.is_empty() => format!("{name} \u{b7} {serial}"),
                        _ => name,
                    })
                },
            )
            .optional()
            .ok()
            .flatten()
        }
        _ => text(conn, &format!("SELECT name FROM {table} WHERE uid = ?1"), uid),
    }
}

/// What a row shows for this copy (`conn`) and for the other: `other` is its
/// changes file, or the whole of its collection when comparing.
pub fn values(
    conn: &Connection,
    other: Option<&Connection>,
    item: &Item,
) -> (Option<String>, Option<String>) {
    let (kind, uid) = (item.kind.as_str(), item.uid.as_str());
    let said = |words: &str| Some(words.to_owned());
    // A conflict is settled between copies that exchange; anything else listed
    // is from comparing with a whole collection, where nothing was deleted.
    let exchanging = item.status == Some(super::Status::Conflict);
    match item.group.as_str() {
        "deleted" => (Some(unseen("here", conn, other, item)), said("Deleted")),
        "added" => {
            let mine = match () {
                () if exchanging => "Deleted",
                () if is_attachment(kind) => "Not on the record",
                () => "Not here",
            };
            let theirs = if is_attachment(kind) {
                other.and_then(|o| file(o, kind, uid))
            } else if exchanging {
                Some(unseen("there", conn, other, item))
            } else {
                said("In the collection")
            };
            (said(mine), theirs)
        }
        "mainPhoto" => main_photos(conn, other, kind, uid),
        group => (value(conn, kind, uid, group), other.and_then(|o| value(o, kind, uid, group))),
    }
}

/// "Changed here (notes, photo added)".
fn unseen(place: &str, conn: &Connection, other: Option<&Connection>, item: &Item) -> String {
    let parts: Vec<String> = item
        .unseen
        .iter()
        .filter_map(|one| match one {
            Unseen::Group(group) => Some(group_label(&item.kind, group).to_lowercase()),
            Unseen::Attached(kind) => Some(format!("{kind} added")),
            Unseen::UsedBy(kind, uid) => label(conn, kind, uid)
                .or_else(|| other.and_then(|o| label(o, kind, uid)))
                .map(|name| format!("{name} now uses it")),
        })
        .collect();
    if parts.is_empty() {
        "In the collection".to_owned()
    } else {
        format!("Changed {place} ({})", parts.join(", "))
    }
}

/// A photo's or document's name, size and date added.
fn file(conn: &Connection, kind: &str, uid: &str) -> Option<String> {
    let bytes = if kind == "photo" { "original_bytes" } else { "file_bytes" };
    conn.query_row(
        &format!(
            "SELECT original_filename, length({bytes}), created_at FROM {} WHERE uid = ?1",
            values::table(kind)
        ),
        [uid],
        |r| {
            Ok(Attachment {
                id: 0,
                uid: String::new(),
                name: r.get(0)?,
                size: r.get::<_, i64>(1)?.max(0) as u64,
                created_at: r.get(2)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
    .map(|found| found.describe())
}

/// Each side's main photo by file name; by name, size and date when the names
/// alone don't tell them apart. A changes file may hold only the identifier,
/// so its name is then looked up here.
fn main_photos(
    conn: &Connection,
    other: Option<&Connection>,
    kind: &str,
    uid: &str,
) -> (Option<String>, Option<String>) {
    let chosen = |side: &Connection| {
        let id = values::id_of(side, kind, uid).ok().flatten()?;
        Some(values::main_photo(side, kind, id).ok().flatten())
    };
    let name = |side: &Connection, photo: &str| {
        text(side, "SELECT original_filename FROM photos WHERE uid = ?1", photo)
    };
    let sides = [Some(conn), other].map(|side| {
        let side = side?;
        Some(chosen(side)?.map(|photo| {
            let holder = if name(side, &photo).is_some() { side } else { conn };
            (holder, name(holder, &photo), photo)
        }))
    });
    let same = matches!(&sides, [Some(Some(a)), Some(Some(b))] if a.1 == b.1);
    let [mine, theirs] = sides.map(|side| {
        Some(match side? {
            None => "None".to_owned(),
            Some((holder, name, photo)) => {
                let full = same.then(|| file(holder, "photo", &photo)).flatten();
                full.or(name).unwrap_or_else(|| "A photo".to_owned())
            }
        })
    });
    (mine, theirs)
}

/// Every past disposition of a record, oldest first.
fn past_dispositions(conn: &Connection, kind: &str, id: i64) -> Option<String> {
    let column = if kind == "accessory" { "accessory_id" } else { "firearm_id" };
    let mut stmt = conn
        .prepare(&format!(
            "SELECT disposition_type, disposition_recipient, disposition_date, disposition_price,
                    reversed_at
             FROM disposition_history WHERE {column} = ?1
             ORDER BY disposition_date, reversed_at"
        ))
        .ok()?;
    let entries: Vec<String> = stmt
        .query_map([id], |r| {
            let how: String = r.get(0)?;
            let mut entry = enum_label("dispositionType", &how).unwrap_or(how);
            let to: String = r.get(1)?;
            if !to.is_empty() {
                entry = format!("{entry} to {to}");
            }
            entry = format!("{entry}, {}", r.get::<_, String>(2)?);
            if let Some(price) = r.get::<_, Option<i64>>(3)? {
                entry = format!("{entry}, {}", dollars(price));
            }
            let reversed: String = r.get(4)?;
            Ok(format!("{entry}, reversed {}", reversed.get(..10).unwrap_or(&reversed)))
        })
        .ok()?
        .collect::<rusqlite::Result<_>>()
        .ok()?;
    Some(if entries.is_empty() { "None".to_owned() } else { entries.join("; ") })
}

/// What `conn` holds in a field group, as text: `None` for a thing it doesn't
/// hold.
fn value(conn: &Connection, kind: &str, uid: &str, group: &str) -> Option<String> {
    let table = values::table(kind);
    // A place has a name and notes.
    if kind == "location" && matches!(group, "name" | "notes") {
        let found: Option<String> = conn
            .query_row(&format!("SELECT {group} FROM {table} WHERE uid = ?1"), [uid], |r| r.get(0))
            .optional()
            .ok()??;
        return Some(found.filter(|t| !t.is_empty()).unwrap_or_else(|| "None".to_owned()));
    }
    let id = values::id_of(conn, kind, uid).ok().flatten()?;
    match group {
        "storageLocation" => Some(
            text(
                conn,
                &format!(
                    "SELECT l.name FROM {table} r
                     JOIN storage_locations l ON l.id = r.storage_location_id WHERE r.uid = ?1"
                ),
                uid,
            )
            .unwrap_or_else(|| "None".to_owned()),
        ),
        "coverage" => {
            let scheduled: Option<(String, Option<i64>)> = conn
                .query_row(
                    &format!(
                        "SELECT p.name, r.scheduled_coverage_amount FROM {table} r
                         JOIN insurance_policies p ON p.id = r.insurance_policy_id
                         WHERE r.uid = ?1"
                    ),
                    [uid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .ok()?;
            Some(match scheduled {
                Some((policy, Some(amount))) => format!("{policy}, {}", dollars(amount)),
                Some((policy, None)) => policy,
                None => "Not scheduled".to_owned(),
            })
        }
        "mount" => Some(match values::host(conn, kind, id).ok()? {
            Some((host_kind, host)) => label(conn, host_kind, &host)?,
            None => "Not mounted".to_owned(),
        }),
        "dispositionHistory" => past_dispositions(conn, kind, id),
        _ => {
            let record = kind_of(kind)?;
            let cols = groups_of(record).iter().find(|g| g.name == group)?.cols;
            let map = record_map(conn, record, id).ok()?;
            Some(show(conn, cols, &map))
        }
    }
}
