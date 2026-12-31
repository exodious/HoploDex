//! What copies compare and agree on: one field group of one thing, and the
//! fingerprint of everything exchanged (041 FR-017, FR-022). Things are named
//! by their permanent identifiers, never by row numbers.

use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, OptionalExtension, named_params};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::state::sql;
use super::{Result, record};
use crate::db::Cached;
use crate::models::record::RecordRef;
use crate::services::mounts;

pub fn table(kind: &str) -> &'static str {
    match kind {
        "firearm" => "firearms",
        "accessory" => "accessories",
        "policy" => "insurance_policies",
        "location" => "storage_locations",
        "photo" => "photos",
        _ => "document_attachments",
    }
}

pub fn id_of(conn: &Connection, kind: &str, uid: &str) -> Result<Option<i64>> {
    sql(conn
        .cached_row(&format!("SELECT id FROM {} WHERE uid = ?1", table(kind)), [uid], |r| r.get(0))
        .optional())
}

pub fn record_ref(kind: &str, id: i64) -> RecordRef {
    if kind == "accessory" { RecordRef::Accessory(id) } else { RecordRef::Firearm(id) }
}

pub fn kind_of(record: RecordRef) -> &'static str {
    match record {
        RecordRef::Firearm(_) => "firearm",
        RecordRef::Accessory(_) => "accessory",
    }
}

/// The uid of a photo that is a record's main one. A changes file's database
/// holds no row number for it, since the photo may not be in the file: its
/// change row names it.
pub fn main_photo(conn: &Connection, kind: &str, id: i64) -> Result<Option<String>> {
    let table = table(kind);
    sql(conn.cached_row(
        &format!(
            "SELECT coalesce(
                 (SELECT uid FROM photos WHERE id = r.thumbnail_photo_id),
                 (SELECT ref FROM link_change
                  WHERE kind = ?2 AND uid = r.uid AND field_group = 'mainPhoto'))
             FROM {table} r WHERE r.id = ?1"
        ),
        rusqlite::params![id, kind],
        |r| r.get(0),
    ))
}

/// The kind and uid of the record a mounted item is on.
pub fn host(conn: &Connection, kind: &str, id: i64) -> Result<Option<(&'static str, String)>> {
    let Some(host) = mounts::host_of_record(conn, record_ref(kind, id))? else { return Ok(None) };
    let kind = kind_of(host);
    let uid = sql(conn.cached_row(
        &format!("SELECT uid FROM {} WHERE id = ?1", table(kind)),
        [host.id()],
        |r| r.get(0),
    ))?;
    Ok(Some((kind, uid)))
}

/// What points at a thing, each as its kind, identifier and the field group
/// that says so: the records in a place or on a policy, the policies applying at
/// a place, the items mounted on a record.
pub fn pointing_at(
    conn: &Connection,
    kind: &str,
    uid: &str,
) -> Result<Vec<(String, String, String)>> {
    let in_records = |column: &str, group: &str| {
        format!(
            "SELECT 'firearm', uid, '{group}' FROM firearms WHERE {column} = ?1
             UNION ALL SELECT 'accessory', uid, '{group}' FROM accessories WHERE {column} = ?1"
        )
    };
    let query = match kind {
        "location" => format!(
            "{} UNION ALL SELECT 'policy', p.uid, 'blanket'
             FROM insurance_policy_storage_locations s
             JOIN insurance_policies p ON p.id = s.policy_id
             WHERE s.storage_location_id = ?1",
            in_records("storage_location_id", "storageLocation")
        ),
        "policy" => in_records("insurance_policy_id", "coverage"),
        "firearm" | "accessory" => format!(
            "SELECT iif(m.item_firearm_id IS NOT NULL, 'firearm', 'accessory'),
                    coalesce((SELECT uid FROM firearms WHERE id = m.item_firearm_id),
                             (SELECT uid FROM accessories WHERE id = m.item_accessory_id)),
                    'mount'
             FROM mounts m WHERE m.host_{kind}_id = ?1"
        ),
        _ => return Ok(Vec::new()),
    };
    let Some(id) = id_of(conn, kind, uid)? else { return Ok(Vec::new()) };
    sql(conn.prepare_cached(&query).and_then(|mut stmt| {
        stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
    }))
}

/// What a thing points at, the other direction of [`pointing_at`]: each target
/// as its kind, identifier and the thing's field group that says so.
pub fn points_at(
    conn: &Connection,
    kind: &str,
    uid: &str,
) -> Result<Vec<(String, String, String)>> {
    let query = match kind {
        "firearm" | "accessory" => {
            let table = table(kind);
            format!(
                "SELECT 'location', l.uid, 'storageLocation' FROM {table} r
                 JOIN storage_locations l ON l.id = r.storage_location_id WHERE r.uid = ?1
                 UNION ALL SELECT 'policy', p.uid, 'coverage' FROM {table} r
                 JOIN insurance_policies p ON p.id = r.insurance_policy_id WHERE r.uid = ?1"
            )
        }
        "policy" => "SELECT 'location', l.uid, 'blanket' FROM insurance_policy_storage_locations s
                     JOIN insurance_policies p ON p.id = s.policy_id
                     JOIN storage_locations l ON l.id = s.storage_location_id WHERE p.uid = ?1"
            .to_owned(),
        _ => return Ok(Vec::new()),
    };
    let mut targets: Vec<(String, String, String)> =
        sql(conn.prepare_cached(&query).and_then(|mut stmt| {
            stmt.query_map([uid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
        }))?;
    if matches!(kind, "firearm" | "accessory")
        && let Some(id) = id_of(conn, kind, uid)?
        && let Some((host_kind, host)) = host(conn, kind, id)?
    {
        targets.push((host_kind.to_owned(), host, "mount".to_owned()));
    }
    Ok(targets)
}

/// A record's past dispositions, in one order whatever their rows'.
pub fn history(conn: &Connection, kind: &str, id: i64) -> Result<serde_json::Value> {
    let column = if kind == "accessory" { "accessory_id" } else { "firearm_id" };
    let rows: Vec<String> = sql(conn
        .prepare_cached(&format!(
            "SELECT disposition_type, disposition_recipient, disposition_date, disposition_price,
                    reversed_at
             FROM disposition_history WHERE {column} = :id"
        ))
        .and_then(|mut stmt| {
            stmt.query_map(named_params! { ":id": id }, |r| {
                Ok(json!([
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, String>(4)?,
                ])
                .to_string())
            })?
            .collect()
        }))?;
    let mut rows = rows;
    rows.sort();
    Ok(json!(rows))
}

/// A column as another database can understand it: a row number becomes the
/// identifier of what it points to.
fn portable(column: &str) -> String {
    let by_uid = |of: &str| format!("(SELECT uid FROM main.{of} WHERE id = t.{column})");
    match column {
        "insurance_policy_id" => by_uid("insurance_policies"),
        "storage_location_id" => by_uid("storage_locations"),
        "thumbnail_photo_id" => by_uid("photos"),
        _ => format!("t.{column}"),
    }
}

/// A SELECT of `exprs` from a thing's row, as one string.
fn row(conn: &Connection, kind: &str, id: i64, exprs: &[String]) -> Result<String> {
    let query = format!("SELECT {} FROM main.{} t WHERE t.id = ?1", exprs.join(", "), table(kind));
    let values: Vec<Value> = sql(conn.prepare_cached(&query).and_then(|mut stmt| {
        stmt.query_row([id], |r| (0..exprs.len()).map(|i| r.get(i)).collect())
    }))?;
    Ok(format!("{values:?}"))
}

/// A policy's storage locations, which go with its unscheduled coverage.
const POLICY_LOCATIONS: &str = "(SELECT group_concat(uid) FROM (SELECT l.uid AS uid \
    FROM main.insurance_policy_storage_locations s \
    JOIN main.storage_locations l ON l.id = s.storage_location_id \
    WHERE s.policy_id = t.id ORDER BY 1))";

/// Every value of a thing, in few queries: an added record is read whole, and
/// there may be thousands of them.
pub fn everything(conn: &Connection, kind: &str, uid: &str) -> Result<Option<String>> {
    let Some(id) = id_of(conn, kind, uid)? else { return Ok(None) };
    let mut exprs: Vec<String> = record::columns(table(kind))
        .iter()
        .flat_map(|(_, columns)| columns.iter().map(|c| portable(c)))
        .collect();
    if kind == "policy" {
        exprs.push(POLICY_LOCATIONS.to_owned());
    }
    let mut all = row(conn, kind, id, &exprs)?;
    if matches!(kind, "firearm" | "accessory") {
        all += &format!("{:?}", host(conn, kind, id)?.map(|(_, uid)| uid));
        all += &history(conn, kind, id)?.to_string();
    }
    Ok(Some(all))
}

/// One field group of a thing, or `None` when the thing isn't there.
pub fn group(conn: &Connection, kind: &str, uid: &str, group: &str) -> Result<Option<String>> {
    let Some(id) = id_of(conn, kind, uid)? else { return Ok(None) };
    Ok(match group {
        "mount" => Some(format!("{:?}", host(conn, kind, id)?.map(|(_, uid)| uid))),
        "mainPhoto" => Some(format!("{:?}", main_photo(conn, kind, id)?)),
        "dispositionHistory" => Some(history(conn, kind, id)?.to_string()),
        _ => {
            let Some((_, columns)) =
                record::columns(table(kind)).into_iter().find(|(name, _)| *name == group)
            else {
                return Ok(None);
            };
            let mut exprs: Vec<String> = columns.iter().map(|c| portable(c)).collect();
            if kind == "policy" && group == "blanket" {
                exprs.push(POLICY_LOCATIONS.to_owned());
            }
            Some(row(conn, kind, id, &exprs)?)
        }
    })
}

const OWNER: &str = "coalesce((SELECT uid FROM firearms WHERE id = t.firearm_id), \
                     (SELECT uid FROM accessories WHERE id = t.accessory_id)";

/// A photo or document with no saved content hash (042 SC-007).
pub struct Unhashed {
    photo: bool,
    uid: String,
}

pub fn unhashed(conn: &Connection) -> Result<Vec<Unhashed>> {
    sql(conn
        .prepare_cached(
            "SELECT 1, uid FROM main.photos t
             WHERE NOT EXISTS (SELECT 1 FROM main.content_digest d WHERE d.uid = t.uid)
             UNION ALL SELECT 0, uid FROM main.document_attachments t
             WHERE NOT EXISTS (SELECT 1 FROM main.content_digest d WHERE d.uid = t.uid)",
        )
        .and_then(|mut stmt| {
            stmt.query_map([], |r| Ok(Unhashed { photo: r.get(0)?, uid: r.get(1)? }))?.collect()
        }))
}

/// Saves the hash of one item's content, made from the bytes stored here.
pub fn save_hash(conn: &Connection, item: &Unhashed) -> Result<()> {
    let read = if item.photo {
        "SELECT original_bytes FROM main.photos WHERE uid = ?1"
    } else {
        "SELECT file_bytes FROM main.document_attachments WHERE uid = ?1"
    };
    let hash: [u8; 32] = sql(conn.cached_row(read, [&item.uid], |r| {
        // Bytes, whatever type they were stored as.
        Ok(Sha256::digest(r.get_ref(0)?.as_bytes()?).into())
    }))?;
    sql(conn
        .prepare_cached("INSERT INTO main.content_digest (uid, sha256) VALUES (?1, ?2)")
        .and_then(|mut stmt| stmt.execute(rusqlite::params![item.uid, hash])))?;
    Ok(())
}

/// A SHA-256 over every exchanged value, in order of kind and identifier, and
/// the content hash of every photo and document, saving those still missing.
/// Row numbers, photo order and created and updated times are left out.
pub fn fingerprint(conn: &Connection) -> Result<[u8; 32]> {
    let mut queries = Vec::new();
    for table in ["firearms", "accessories", "insurance_policies", "storage_locations"] {
        let names: Vec<String> = sql(conn
            .prepare_cached("SELECT name FROM pragma_table_info(?1) ORDER BY name")
            .and_then(|mut stmt| stmt.query_map([table], |r| r.get(0))?.collect()))?;
        let columns: Vec<String> = names
            .iter()
            .filter(|name| !matches!(name.as_str(), "id" | "created_at" | "updated_at"))
            .map(|name| portable(name))
            .collect();
        queries.push(format!("SELECT {} FROM main.{table} t ORDER BY t.uid", columns.join(", ")));
    }
    queries.push(
        "SELECT coalesce((SELECT uid FROM firearms WHERE id = item_firearm_id), \
         (SELECT uid FROM accessories WHERE id = item_accessory_id)) AS item, \
         coalesce((SELECT uid FROM firearms WHERE id = host_firearm_id), \
         (SELECT uid FROM accessories WHERE id = host_accessory_id)) FROM main.mounts ORDER BY item"
            .to_owned(),
    );
    queries.push(format!(
        "SELECT {OWNER}), disposition_type, disposition_recipient, disposition_date, \
         disposition_price, reversed_at FROM main.disposition_history t ORDER BY 1, 6, 4, 2, 3, 5"
    ));
    queries.push(
        "SELECT p.uid, l.uid FROM main.insurance_policy_storage_locations s \
         JOIN main.insurance_policies p ON p.id = s.policy_id \
         JOIN main.storage_locations l ON l.id = s.storage_location_id ORDER BY 1, 2"
            .to_owned(),
    );
    const DIGEST: &str = "(SELECT sha256 FROM main.content_digest WHERE uid = t.uid)";
    queries.push(format!("SELECT t.uid, {OWNER}), {DIGEST} FROM main.photos t ORDER BY 1"));
    queries.push(format!(
        "SELECT t.uid, {OWNER}, (SELECT uid FROM insurance_policies WHERE id = t.policy_id)), \
         original_filename, mime_type, {DIGEST} FROM main.document_attachments t ORDER BY 1"
    ));

    for item in unhashed(conn)? {
        super::folder::go_on()?;
        save_hash(conn, &item)?;
    }

    let mut hash = Sha256::new();
    for query in queries {
        hash.update(b"table");
        let mut stmt = sql(conn.prepare_cached(&query))?;
        let columns = stmt.column_count();
        let mut rows = sql(stmt.query([]))?;
        while let Some(row) = sql(rows.next())? {
            super::folder::go_on()?;
            for i in 0..columns {
                let (tag, bytes): (u8, Vec<u8>) = match sql(row.get_ref(i))? {
                    ValueRef::Null => (0, Vec::new()),
                    ValueRef::Integer(n) => (1, n.to_be_bytes().to_vec()),
                    ValueRef::Real(n) => (2, n.to_be_bytes().to_vec()),
                    ValueRef::Text(t) => (3, t.to_vec()),
                    ValueRef::Blob(b) => {
                        hash.update([4]);
                        hash.update((b.len() as u64).to_be_bytes());
                        hash.update(b);
                        continue;
                    }
                };
                hash.update([tag]);
                hash.update((bytes.len() as u64).to_be_bytes());
                hash.update(bytes);
            }
        }
    }
    Ok(hash.finalize().into())
}
