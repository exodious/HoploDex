//! Importing records from another HoploDex database (032). The other database
//! is one of 031's read-only restore sources; this lists what it holds, matches
//! it against what is here, and (in [`apply`]) copies what the user chose. It
//! never writes the source (032 FR-015).

pub mod apply;
pub mod matching;

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, named_params};

use crate::commands::CommandError;
use crate::models::import_database::{
    Availability, ImportCounts, ImportList, ImportRow, MatchedBy, RowStatus,
};
use crate::models::restore::Kind;
use crate::services::restore::compare::{name_of, table};
use matching::Outcome;

/// A record of the source with what the search needs.
struct Rec {
    id: i64,
    label: String,
    search: String,
    serial: Option<String>,
}

type Key = (Kind, i64);

/// The items on each host, and which records are items.
type Graph = (HashMap<Key, Vec<Key>>, HashSet<Key>);

/// A mount's item firearm and accessory, host firearm and accessory (one of each pair).
type MountRow = (Option<i64>, Option<i64>, Option<i64>, Option<i64>);

fn load(source: &Connection, kind: Kind) -> Result<Vec<Rec>, CommandError> {
    let sql = match kind {
        Kind::Firearm => "SELECT id, make, model, nickname, serial_number FROM firearms",
        Kind::Accessory => "SELECT id, make, model, NULL, serial_number FROM accessories",
        Kind::Policy => "SELECT id, name, '', NULL, NULL FROM insurance_policies",
    };
    source
        .prepare(sql)
        .and_then(|mut stmt| {
            stmt.query_map([], |row| {
                let (id, make, model, nickname, serial): (
                    i64,
                    String,
                    String,
                    Option<String>,
                    Option<String>,
                ) = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?);
                let label = if kind == Kind::Policy {
                    make.clone()
                } else {
                    name_of(&make, &model, nickname.as_deref())
                };
                let search =
                    format!("{make}\n{model}\n{}", serial.as_deref().unwrap_or("")).to_lowercase();
                Ok(Rec { id, label, search, serial })
            })?
            .collect()
        })
        .map_err(CommandError::from_db)
}

/// Every mount of the source: the items on each host, and which records are items.
fn mount_graph(source: &Connection) -> Result<Graph, CommandError> {
    let rows: Vec<MountRow> = source
        .prepare(
            "SELECT item_firearm_id, item_accessory_id, host_firearm_id, host_accessory_id
             FROM mounts ORDER BY id",
        )
        .and_then(|mut stmt| {
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
                .collect()
        })
        .map_err(CommandError::from_db)?;
    let mut items: HashMap<Key, Vec<Key>> = HashMap::new();
    let mut mounted = HashSet::new();
    for (item_firearm, item_accessory, host_firearm, host_accessory) in rows {
        let item = match (item_firearm, item_accessory) {
            (Some(id), _) => (Kind::Firearm, id),
            (_, Some(id)) => (Kind::Accessory, id),
            _ => continue,
        };
        let host = match (host_firearm, host_accessory) {
            (Some(id), _) => (Kind::Firearm, id),
            (_, Some(id)) => (Kind::Accessory, id),
            _ => continue,
        };
        items.entry(host).or_default().push(item);
        mounted.insert(item);
    }
    Ok((items, mounted))
}

fn count(source: &Connection, kind: Kind) -> Result<u64, CommandError> {
    source
        .query_row(&format!("SELECT count(*) FROM {}", table(kind)), [], |row| row.get::<_, i64>(0))
        .map(|n| n as u64)
        .map_err(CommandError::from_db)
}

struct Lookup<'a> {
    conn: &'a Connection,
    source: &'a Connection,
    recs: HashMap<Kind, HashMap<i64, Rec>>,
    items: HashMap<Key, Vec<Key>>,
    today: String,
}

impl Lookup<'_> {
    fn rec(&self, key: Key) -> &Rec {
        &self.recs[&key.0][&key.1]
    }

    /// A record or one of its items (at any depth) matches the query.
    fn matches(&self, key: Key, query: &str) -> bool {
        query.is_empty()
            || self.rec(key).search.contains(query)
            || self
                .items
                .get(&key)
                .is_some_and(|items| items.iter().any(|i| self.matches(*i, query)))
    }

    fn attachments(&self, kind: Kind, id: i64) -> Result<(u64, u64), CommandError> {
        let column = match kind {
            Kind::Accessory => "accessory_id",
            _ => "firearm_id",
        };
        let n = |sql: String| -> Result<u64, CommandError> {
            self.source
                .query_row(&sql, named_params! { ":id": id }, |row| row.get::<_, i64>(0))
                .map(|n| n as u64)
                .map_err(CommandError::from_db)
        };
        Ok(match kind {
            Kind::Policy => {
                (0, n("SELECT count(*) FROM document_attachments WHERE policy_id = :id".into())?)
            }
            _ => (
                n(format!("SELECT count(*) FROM photos WHERE {column} = :id"))?,
                n(format!("SELECT count(*) FROM document_attachments WHERE {column} = :id"))?,
            ),
        })
    }

    /// The policy a record is scheduled on in the source, and where it stands here.
    fn policy_label(&self, kind: Kind, id: i64) -> Result<Option<String>, CommandError> {
        if kind == Kind::Policy {
            return Ok(None);
        }
        let row: Option<(String, String, String)> = self
            .source
            .query_row(
                &format!(
                    "SELECT p.uid, p.name, p.effective_end_date FROM {} r
                     JOIN insurance_policies p ON p.id = r.insurance_policy_id WHERE r.id = :id",
                    table(kind)
                ),
                named_params! { ":id": id },
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(CommandError::from_db)?;
        let Some((uid, name, end)) = row else { return Ok(None) };
        let here: bool = self
            .conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM insurance_policies WHERE uid = :uid)
                     OR EXISTS (SELECT 1 FROM insurance_policies
                                WHERE trim(name) = trim(:name) COLLATE NOCASE)",
                named_params! { ":uid": uid, ":name": name },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        let standing = if here {
            "already here"
        } else if end.as_str() < self.today.as_str() {
            "ended"
        } else {
            "not here"
        };
        Ok(Some(format!("{name} ({standing})")))
    }

    fn row(&self, key: Key) -> Result<ImportRow, CommandError> {
        let (kind, id) = key;
        let outcome = matching::find(self.conn, self.source, kind, id)?;
        let (status, blocked_reason, matched_label, matched_by) = match &outcome {
            Outcome::New => (RowStatus::New, None, None, None),
            Outcome::Blocked(reason) => (RowStatus::Blocked, Some(reason.clone()), None, None),
            Outcome::Here(found) => (
                RowStatus::Here,
                None,
                Some(matching::label_here(self.conn, kind, found.id)?),
                Some(found.by),
            ),
        };
        let (add_as_new, add_as_new_reason) = if status == RowStatus::Here {
            matching::add_as_new(self.conn, self.source, kind, id)?
        } else {
            (Availability::Allowed, None)
        };
        let (photo_count, document_count) = self.attachments(kind, id)?;
        let rec = self.rec(key);
        let items = self
            .items
            .get(&key)
            .map(|items| items.iter().map(|item| self.row(*item)).collect::<Result<Vec<_>, _>>())
            .transpose()?
            .unwrap_or_default();
        Ok(ImportRow {
            backup_id: id,
            kind,
            label: rec.label.clone(),
            serial_number: rec.serial.clone().filter(|serial| !serial.trim().is_empty()),
            photo_count,
            document_count,
            status,
            blocked_reason,
            matched_label,
            matched_by: matched_by.map(|by: MatchedBy| by),
            add_as_new,
            add_as_new_reason,
            policy_label: self.policy_label(kind, id)?,
            items,
        })
    }
}

/// Lists and searches the source (032 research.md §4): counts per kind that
/// ignore the query, then the first `limit` rows of `kind` by label that match
/// `query`, each matched against what is here, and `total` the rows matched. A
/// mounted item is listed under its host and not on its own. `limit` is the
/// caller's: no default and no cap here.
pub fn list(
    conn: &Connection,
    source: &Connection,
    query: &str,
    kind: Kind,
    hide_here: bool,
    limit: usize,
    today: &str,
) -> Result<ImportList, CommandError> {
    let (items, mounted) = mount_graph(source)?;
    let mut recs = HashMap::new();
    for kind in [Kind::Firearm, Kind::Accessory, Kind::Policy] {
        recs.insert(
            kind,
            load(source, kind)?.into_iter().map(|rec| (rec.id, rec)).collect::<HashMap<_, _>>(),
        );
    }
    let lookup = Lookup { conn, source, recs, items, today: today.to_owned() };
    let mounted = &mounted;
    let listed =
        |kind: Kind| lookup.recs[&kind].keys().filter(move |id| !mounted.contains(&(kind, **id)));
    let counts = ImportCounts {
        firearms: listed(Kind::Firearm).count() as u64,
        accessories: listed(Kind::Accessory).count() as u64,
        policies: count(source, Kind::Policy)?,
    };
    let query = query.trim().to_lowercase();
    let mut keys: Vec<Key> =
        listed(kind).map(|id| (kind, *id)).filter(|key| lookup.matches(*key, &query)).collect();
    keys.sort_by(|a, b| {
        lookup
            .rec(*a)
            .label
            .to_lowercase()
            .cmp(&lookup.rec(*b).label.to_lowercase())
            .then(a.1.cmp(&b.1))
    });
    if hide_here {
        let mut kept = Vec::new();
        for key in keys {
            if !matches!(matching::find(conn, source, key.0, key.1)?, Outcome::Here(_)) {
                kept.push(key);
            }
        }
        keys = kept;
    }
    let total = keys.len() as u64;
    let rows =
        keys.into_iter().take(limit).map(|key| lookup.row(key)).collect::<Result<Vec<_>, _>>()?;
    Ok(ImportList { counts, total, rows })
}
