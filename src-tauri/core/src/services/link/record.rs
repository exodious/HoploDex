//! Recording what changed (041 FR-009, FR-010): temporary triggers, switched on
//! each time a linked collection is opened, so every save by any path adds a
//! row to `link_change`. No schema trigger writes there, and an unlinked
//! collection has none of these.

use rusqlite::Connection;

use crate::models::restore::Kind;
use crate::services::restore::compare::groups_of;

/// The groups of a record table and the columns each watches: restore's groups
/// (031 FR-010), and the ones restore handles on their own.
pub fn columns(table: &str) -> Vec<(&'static str, Vec<String>)> {
    let restore = |kind| {
        groups_of(kind)
            .iter()
            .map(|g| {
                // `storageLocationUids` is a table of its own, watched below.
                let cols =
                    g.cols.iter().filter(|c| **c != "storageLocationUids").map(|c| column(c));
                (g.name, cols.collect())
            })
            .collect::<Vec<_>>()
    };
    let own = |group: &'static str, cols: &[&str]| {
        (group, cols.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>())
    };
    let mut groups = match table {
        "firearms" => restore(Kind::Firearm),
        "accessories" => restore(Kind::Accessory),
        "insurance_policies" => return restore(Kind::Policy),
        _ => return vec![own("name", &["name"]), own("notes", &["notes"])],
    };
    groups.push(own("storageLocation", &["storage_location_id"]));
    groups.push(own("coverage", &["insurance_policy_id", "scheduled_coverage_amount"]));
    groups.push(own("mainPhoto", &["thumbnail_photo_id"]));
    groups
}

/// A serialized record's key as its column: `serialNumber`, `serial_number`.
fn column(key: &str) -> String {
    key.chars().fold(String::new(), |mut out, c| {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
        out
    })
}

/// The tables holding one thing per row, with their kind.
pub const RECORD_TABLES: [(&str, &str); 4] = [
    ("firearms", "firearm"),
    ("accessories", "accessory"),
    ("insurance_policies", "policy"),
    ("storage_locations", "location"),
];

/// The statement that puts one row in `link_change`, replacing its last mark.
/// An upsert, not `OR REPLACE`: an outer statement's conflict clause would
/// override that. (`WHERE true` is SQLite's syntax for an upsert after SELECT.)
fn mark(kind: &str, uid: &str, group: &str) -> String {
    mark_each(kind, uid, group, "")
}

/// [`mark`] for each row `join` adds.
fn mark_each(kind: &str, uid: &str, group: &str, join: &str) -> String {
    format!(
        "INSERT INTO link_change (kind, uid, field_group, copy_id)
             SELECT {kind}, {uid}, {group}, copy_id FROM link_self {join} WHERE true
             ON CONFLICT (kind, uid, field_group)
             DO UPDATE SET copy_id = excluded.copy_id, number = NULL, ref = NULL;"
    )
}

/// Every temporary trigger: its name, and what follows the name.
fn triggers() -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut add = |name: String, when: String, body: String| {
        all.push((format!("link_{name}"), format!("{when} BEGIN {body} END")));
    };

    for (table, kind) in RECORD_TABLES {
        let kind = format!("'{kind}'");
        // A new or deleted thing: its other marks are moot.
        for (event, row, group) in [("INSERT", "NEW", "added"), ("DELETE", "OLD", "deleted")] {
            add(
                format!("{table}_{group}"),
                format!("AFTER {event} ON main.{table}"),
                format!(
                    "DELETE FROM link_change WHERE kind = {kind} AND uid = {row}.uid; {}",
                    mark(&kind, &format!("{row}.uid"), &format!("'{group}'"))
                ),
            );
        }
        for (group, cols) in columns(table) {
            let changed: Vec<String> =
                cols.iter().map(|c| format!("OLD.{c} IS NOT NEW.{c}")).collect();
            add(
                format!("{table}_{group}"),
                format!(
                    "AFTER UPDATE OF {} ON main.{table} WHEN {}",
                    cols.join(", "),
                    changed.join(" OR ")
                ),
                mark(&kind, "NEW.uid", &format!("'{group}'")),
            );
        }
    }

    // The cascade takes what is mounted on a deleted host after the host is
    // gone, so it is recorded before.
    for (table, host) in [("firearms", "firearm"), ("accessories", "accessory")] {
        add(
            format!("{table}_unmounts"),
            format!("BEFORE DELETE ON main.{table}"),
            mark_each(
                "iif(m.item_firearm_id IS NOT NULL, 'firearm', 'accessory')",
                "coalesce((SELECT uid FROM firearms WHERE id = m.item_firearm_id), \
                 (SELECT uid FROM accessories WHERE id = m.item_accessory_id))",
                "'mount'",
                &format!("JOIN mounts m ON m.host_{host}_id = OLD.id"),
            ),
        );
    }

    // What hangs off a record is recorded only while the record is there: a
    // cascade from deleting it says nothing more than the delete does.
    let events: [(&str, &[&str]); 3] =
        [("INSERT", &["NEW"]), ("UPDATE", &["OLD", "NEW"]), ("DELETE", &["OLD"])];
    for (event, rows) in events {
        for row in rows {
            let suffix = format!("{}_{}", event.to_lowercase(), row.to_lowercase());

            let policy = format!("(SELECT uid FROM insurance_policies WHERE id = {row}.policy_id)");
            add(
                format!("policy_places_{suffix}"),
                format!(
                    "AFTER {event} ON main.insurance_policy_storage_locations \
                     WHEN {policy} IS NOT NULL"
                ),
                mark("'policy'", &policy, "'blanket'"),
            );

            // A mount belongs to the mounted item.
            let item = format!(
                "coalesce((SELECT uid FROM firearms WHERE id = {row}.item_firearm_id), \
                 (SELECT uid FROM accessories WHERE id = {row}.item_accessory_id))"
            );
            let item_kind = format!(
                "CASE WHEN {row}.item_firearm_id IS NOT NULL THEN 'firearm' ELSE 'accessory' END"
            );
            let host = format!(
                "coalesce((SELECT uid FROM firearms WHERE id = {row}.host_firearm_id), \
                 (SELECT uid FROM accessories WHERE id = {row}.host_accessory_id))"
            );
            add(
                format!("mounts_{suffix}"),
                format!(
                    "AFTER {event} ON main.mounts WHEN {item} IS NOT NULL AND {host} IS NOT NULL"
                ),
                mark(&item_kind, &item, "'mount'"),
            );

            let owner = format!(
                "coalesce((SELECT uid FROM firearms WHERE id = {row}.firearm_id), \
                 (SELECT uid FROM accessories WHERE id = {row}.accessory_id))"
            );
            let owner_kind = format!(
                "CASE WHEN {row}.firearm_id IS NOT NULL THEN 'firearm' ELSE 'accessory' END"
            );
            add(
                format!("history_{suffix}"),
                format!("AFTER {event} ON main.disposition_history WHEN {owner} IS NOT NULL"),
                mark(&owner_kind, &owner, "'dispositionHistory'"),
            );
        }
    }

    // Attachments are only added and deleted.
    for (table, kind, owners) in [
        ("photos", "photo", &[("firearms", "firearm_id"), ("accessories", "accessory_id")][..]),
        (
            "document_attachments",
            "document",
            &[
                ("firearms", "firearm_id"),
                ("accessories", "accessory_id"),
                ("insurance_policies", "policy_id"),
            ][..],
        ),
    ] {
        let kind = format!("'{kind}'");
        for (event, row, group) in [("INSERT", "NEW", "added"), ("DELETE", "OLD", "deleted")] {
            let there: Vec<String> = owners
                .iter()
                .map(|(owner, col)| {
                    format!("EXISTS (SELECT 1 FROM {owner} WHERE id = {row}.{col})")
                })
                .collect();
            add(
                format!("{table}_{group}"),
                format!("AFTER {event} ON main.{table} WHEN {}", there.join(" OR ")),
                format!(
                    "DELETE FROM link_change WHERE kind = {kind} AND uid = {row}.uid; {}",
                    mark(&kind, &format!("{row}.uid"), &format!("'{group}'"))
                ),
            );
        }
    }
    all
}

/// Switches recording on for this connection.
pub fn install(conn: &Connection) -> rusqlite::Result<()> {
    let sql: String = triggers()
        .iter()
        .map(|(name, body)| format!("CREATE TEMP TRIGGER IF NOT EXISTS {name} {body};\n"))
        .collect();
    conn.execute_batch(&sql)
}

/// Switches it off, as unlinking does.
pub fn remove(conn: &Connection) -> rusqlite::Result<()> {
    let sql: String = triggers()
        .iter()
        .map(|(name, _)| format!("DROP TRIGGER IF EXISTS temp.{name};\n"))
        .collect();
    conn.execute_batch(&sql)
}
