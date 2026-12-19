//! Writing changes files and key supplements, and securely deleting the ones
//! nobody needs any more (041 FR-012 to FR-015, FR-029, FR-031, FR-040).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde_json::json;

use super::compare::owner_of;
use super::folder::{self, Found, Scratch};
use super::format::{self, Body, Entry, Header, Key, Recipient, Replacement};
use super::read::{Reading, raw_passphrase};
use super::state::{self, CopyRow, Me, NoticeRow, OwnFile, sql};
use super::testing::{self, Step};
use super::{CopyState, Result, values};
use crate::db::cipher;

/// The copies this one locks files to: linked, and not waiting on an answer.
fn recipients(conn: &Connection, me: &Me) -> Result<Vec<CopyRow>> {
    let held = state::held_copies(&state::notices(conn)?, &me.copy);
    Ok(state::copies(conn)?
        .into_values()
        .filter(|c| c.id != me.copy && c.state == CopyState::Linked && !held.contains(&c.id))
        .collect())
}

/// The other copies still waited for.
fn current(conn: &Connection, me: &Me) -> Result<Vec<CopyRow>> {
    Ok(state::copies(conn)?
        .into_values()
        .filter(|c| c.id != me.copy && c.state == CopyState::Linked)
        .collect())
}

/// This copy's key replacements not every other copy has confirmed, oldest
/// first: every file carries them until then.
pub fn replacements(conn: &Connection, me: &Me) -> Result<Vec<Replacement>> {
    let current = current(conn, me)?;
    let pending: Vec<Replacement> = state::notices(conn)?
        .into_iter()
        .filter(|n| n.about == me.copy && n.by == me.copy)
        .filter(|n| match n.sent_in() {
            Some(number) => current.iter().any(|c| c.confirmed < number),
            None => true,
        })
        .filter_map(|n| n.replacement())
        .collect();
    // A reader refuses a header with more as damaged, so none is written.
    if pending.len() > format::REPLACEMENTS_MAX {
        return Err(super::too_many_key_changes());
    }
    Ok(pending)
}

/// The next number no file in the folder already has.
fn next_number(conn: &Connection, me: &Me, folder: &Path) -> Result<u64> {
    let mut number = state::next_number(conn)?;
    while folder::has(folder, &folder::name(&me.copy, number))? {
        number += 1;
    }
    Ok(number)
}

struct New<'a> {
    number: u64,
    file_id: format::Id,
    previous: (u64, format::Id),
    reissues: u64,
    replacements: &'a [Replacement],
}

/// Signs a header and writes it, with its database, under a temporary name.
/// The number is taken only once the folder has room for the file.
fn write_temporary(
    conn: &Connection,
    me: &Me,
    folder: &Path,
    new: New<'_>,
    body: Body,
    database: Option<&Path>,
) -> Result<PathBuf> {
    let header = Header {
        link: me.link,
        writer: me.id,
        file_id: new.file_id,
        number: new.number,
        previous_number: new.previous.0,
        previous_id: new.previous.1,
        reissues: new.reissues,
        replacements: new.replacements.to_vec(),
        body,
    };
    let signed = header.encode();
    let signature = format::sign(&me.sign, &signed);
    let database_len = match &header.body {
        Body::Changes { database_len, .. } => *database_len,
        Body::Supplement { .. } => 0,
    };
    folder::check_folder_room((signed.len() + signature.len()) as u64 + database_len, folder)?;
    state::take_number(conn, new.number)?;
    testing::check(Step::NumberTaken)?;
    let name = folder::name(&me.copy, new.number);
    folder::write_temporary(folder, &name, &signed, &signature, database)
}

/// The body of a changes file whose database is at `database`.
fn changes_body(
    me: &Me,
    copies: &[CopyRow],
    number: u64,
    file_id: &format::Id,
    key: &Key,
    database: &Path,
) -> Result<Body> {
    let (database_len, database_hash) = folder::measure(database)?;
    let recipients = copies
        .iter()
        .map(|copy| {
            let id = format::id_bytes(&copy.id)?;
            let public: Key = copy.receive_public.as_slice().try_into().ok()?;
            let (encapsulated, locked) =
                format::lock_key(&public, &me.link, &me.id, number, file_id, key)?;
            Some(Recipient { copy: id, key: public, encapsulated, locked })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(super::damaged)?;
    Ok(Body::Changes { database_len, database_hash, recipients })
}

// -- The database inside a file -----------------------------------------------

struct Row {
    kind: String,
    uid: String,
    group: String,
}

fn ids(conn: &Connection, table: &str, uids: &BTreeSet<String>) -> Result<Vec<i64>> {
    sql(conn
        .prepare(&format!(
            "SELECT id FROM main.{table} WHERE uid IN (SELECT value FROM json_each(?1))"
        ))
        .and_then(|mut stmt| stmt.query_map([json!(uids).to_string()], |r| r.get(0))?.collect()))
}

/// Copies the rows of `table` whose `column` is one of `values` into the
/// payload, row numbers and all. A main photo's row number is left out: the
/// photo may not be sent, and its change row names it.
fn export(conn: &Connection, table: &str, column: &str, values: &[i64]) -> Result<()> {
    let columns: Vec<String> = sql(conn
        .prepare("SELECT name FROM pragma_table_info(?1, 'main')")
        .and_then(|mut stmt| stmt.query_map([table], |r| r.get(0))?.collect()))?;
    let selected: Vec<&str> = columns
        .iter()
        .map(|c| if c == "thumbnail_photo_id" { "NULL" } else { c.as_str() })
        .collect();
    sql(conn.execute(
        &format!(
            "INSERT INTO payload.{table} ({}) SELECT {} FROM main.{table}
             WHERE {column} IN (SELECT value FROM json_each(?1))",
            columns.join(", "),
            selected.join(", ")
        ),
        [json!(values).to_string()],
    ))?;
    Ok(())
}

/// Fills the attached payload with what `rows` name, whole, and what they point
/// to, and with the link tables a reader needs.
fn fill(
    conn: &Connection,
    me: &Me,
    number: u64,
    rows: &[Row],
    notices: &[NoticeRow],
) -> Result<()> {
    let mut uids: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for kind in ["firearm", "accessory", "policy", "location", "photo", "document"] {
        uids.insert(kind, BTreeSet::new());
    }
    fn add(uids: &mut BTreeMap<&str, BTreeSet<String>>, kind: &str, uid: &str) {
        if let Some(set) = uids.get_mut(kind) {
            set.insert(uid.to_owned());
        }
    }
    let mut mounted = Vec::new();
    for row in rows.iter().filter(|r| r.group != "deleted") {
        if values::id_of(conn, &row.kind, &row.uid)?.is_none() {
            continue;
        }
        add(&mut uids, &row.kind, &row.uid);
        if super::compare::is_attachment(&row.kind)
            && let Some((kind, owner)) = owner_of(conn, &row.kind, &row.uid)?
        {
            add(&mut uids, &kind, &owner);
        }
    }
    // The items whose mount is sent, and what they are mounted on.
    let mut items: Vec<(String, String)> = ["firearm", "accessory"]
        .iter()
        .flat_map(|k| uids[k].iter().map(|uid| ((*k).to_owned(), uid.clone())))
        .collect();
    while let Some((kind, uid)) = items.pop() {
        let Some(id) = values::id_of(conn, &kind, &uid)? else { continue };
        if let Some((host_kind, host)) = values::host(conn, &kind, id)? {
            mounted.push((kind, id));
            // A host not yet in the file brings what it is mounted on too.
            if uids.get_mut(host_kind).is_some_and(|set| set.insert(host.clone())) {
                items.push((host_kind.to_owned(), host));
            }
        }
    }
    let firearms = ids(conn, "firearms", &uids["firearm"])?;
    let accessories = ids(conn, "accessories", &uids["accessory"])?;
    let mut policies: BTreeSet<i64> =
        ids(conn, "insurance_policies", &uids["policy"])?.into_iter().collect();
    let mut locations: BTreeSet<i64> =
        ids(conn, "storage_locations", &uids["location"])?.into_iter().collect();
    for (table, records) in [("firearms", &firearms), ("accessories", &accessories)] {
        let pointed: Vec<(Option<i64>, Option<i64>)> = sql(conn
            .prepare(&format!(
                "SELECT insurance_policy_id, storage_location_id FROM main.{table}
                 WHERE id IN (SELECT value FROM json_each(?1))"
            ))
            .and_then(|mut stmt| {
                stmt.query_map([json!(records).to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect()
            }))?;
        for (policy, location) in pointed {
            policies.extend(policy);
            locations.extend(location);
        }
    }
    let policies: Vec<i64> = policies.into_iter().collect();
    let listed: Vec<i64> = sql(conn
        .prepare(
            "SELECT storage_location_id FROM main.insurance_policy_storage_locations
             WHERE policy_id IN (SELECT value FROM json_each(?1))",
        )
        .and_then(|mut stmt| {
            stmt.query_map([json!(policies).to_string()], |r| r.get(0))?.collect()
        }))?;
    locations.extend(listed);
    let locations: Vec<i64> = locations.into_iter().collect();

    export(conn, "storage_locations", "id", &locations)?;
    export(conn, "insurance_policies", "id", &policies)?;
    export(conn, "firearms", "id", &firearms)?;
    export(conn, "accessories", "id", &accessories)?;
    export(conn, "insurance_policy_storage_locations", "policy_id", &policies)?;
    for (kind, column, history) in [
        ("firearm", "item_firearm_id", "firearm_id"),
        ("accessory", "item_accessory_id", "accessory_id"),
    ] {
        let items: Vec<i64> =
            mounted.iter().filter(|(k, _)| k == kind).map(|(_, id)| *id).collect();
        export(conn, "mounts", column, &items)?;
        let records = if kind == "firearm" { &firearms } else { &accessories };
        export(conn, "disposition_history", history, records)?;
    }
    let photos = ids(conn, "photos", &uids["photo"])?;
    export(conn, "photos", "id", &photos)?;
    let documents = ids(conn, "document_attachments", &uids["document"])?;
    export(conn, "document_attachments", "id", &documents)?;

    for row in rows {
        let photo = match values::id_of(conn, &row.kind, &row.uid)? {
            Some(id) if row.group == "mainPhoto" => values::main_photo(conn, &row.kind, id)?,
            _ => None,
        };
        sql(conn.execute(
            "INSERT INTO payload.link_change (kind, uid, field_group, copy_id, number, ref)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![row.kind, row.uid, row.group, me.copy, number as i64, photo],
        ))?;
    }
    for n in notices {
        sql(conn.execute(
            "INSERT INTO payload.link_notice (id, kind, about_copy, by_copy, at, name,
                 old_sign_public, old_receive_public, sign_public, receive_public,
                 old_signature, signature)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                n.id,
                n.kind,
                n.about,
                n.by,
                n.at,
                n.name,
                n.old_sign,
                n.old_receive,
                n.sign_public,
                n.receive_public,
                n.old_signature,
                n.signature,
            ],
        ))?;
    }
    sql(conn.execute_batch(
        "INSERT INTO payload.link_applied SELECT * FROM main.link_applied;
         INSERT INTO payload.link_copy (copy_id, name, made_by, made_at, first_opened_at,
             moved_at, sign_public, receive_public, installation_id, state)
         SELECT copy_id, name, made_by, made_at, first_opened_at, moved_at, sign_public,
             receive_public, installation_id, state FROM main.link_copy;",
    ))?;
    sql(conn.execute(
        "INSERT INTO payload.link_fingerprint (sha256) VALUES (?1)",
        [values::fingerprint(conn)?],
    ))?;
    Ok(())
}

/// Makes the database of a file numbered `number` at `path`, keyed with `key`.
fn build(
    conn: &Connection,
    me: &Me,
    path: &Path,
    key: &Key,
    number: u64,
    rows: &[Row],
    notices: &[NoticeRow],
) -> Result<()> {
    let passphrase = raw_passphrase(key);
    drop(crate::db::create_exchange(path, &passphrase)?);
    let path = path.to_str().ok_or_else(super::damaged)?;
    // The file's own random key, bound rather than written into the statement.
    sql(conn.execute("ATTACH DATABASE ?1 AS payload KEY ?2", [path, passphrase.as_str()]))?;
    let filled = (|| {
        sql(cipher::apply_cipher_settings(conn, "payload"))?;
        let tx = sql(conn.unchecked_transaction())?;
        fill(conn, me, number, rows, notices)?;
        sql(tx.commit())
    })();
    let detached = sql(conn.execute("DETACH DATABASE payload", []));
    filled.and(detached.map(drop))
}

// -- Writing ------------------------------------------------------------------

fn unsent_rows(conn: &Connection, me: &Me) -> Result<Vec<Row>> {
    sql(conn
        .prepare(
            "SELECT kind, uid, field_group FROM link_change
             WHERE copy_id = ?1 AND number IS NULL ORDER BY kind, uid, field_group",
        )
        .and_then(|mut stmt| {
            stmt.query_map([&me.copy], |r| {
                Ok(Row { kind: r.get(0)?, uid: r.get(1)?, group: r.get(2)? })
            })?
            .collect()
        }))
}

/// Notices not yet passed on, split into those to send and those a waiting file
/// of another copy than the one that did it already carries.
fn unsent_notices(
    conn: &Connection,
    reading: &Reading,
) -> Result<(Vec<NoticeRow>, Vec<NoticeRow>)> {
    Ok(state::notices(conn)?.into_iter().filter(|n| n.sent_in().is_none()).partition(|notice| {
        !reading.files.iter().any(|file| {
            file.found.writer != notice.by
                && file.payload.notices.iter().any(|other| other.id == notice.id)
        })
    }))
}

fn pass_on(conn: &Connection, notice: &NoticeRow, number: u64) -> Result<()> {
    let answer = format!("{} sent:{number}", notice.answered().unwrap_or_default());
    state::set_answer(conn, &notice.id, Some(&answer))
}

/// Applied files whose writers wait to hear of it.
fn confirmations(conn: &Connection, me: &Me) -> Result<i64> {
    sql(conn
        .query_row("SELECT count(*) FROM link_file WHERE writer <> ?1", [&me.copy], |r| r.get(0)))
}

/// Writes a changes file when there is something to say. `records` is off for
/// the last file of a copy that leaves, which holds none (041 FR-025).
pub fn changes(
    conn: &Connection,
    me: &Me,
    folder: &Path,
    reading: &Reading,
    records: bool,
) -> Result<Option<PathBuf>> {
    let rows = if records { unsent_rows(conn, me)? } else { Vec::new() };
    let (notices, carried) = unsent_notices(conn, reading)?;
    for notice in &carried {
        pass_on(conn, notice, 0)?;
    }
    if rows.is_empty() && notices.is_empty() && confirmations(conn, me)? == 0 {
        return Ok(None);
    }
    let replacements = replacements(conn, me)?;
    let number = next_number(conn, me, folder)?;
    let key: Key = format::random().map_err(|_| super::internal())?;
    let file_id: format::Id = format::random().map_err(|_| super::internal())?;
    let database = Scratch::beside(conn)?;
    build(conn, me, &database.0, &key, number, &rows, &notices)?;
    let copies = recipients(conn, me)?;
    let body = changes_body(me, &copies, number, &file_id, &key, &database.0)?;
    let (last, last_id): (i64, Option<String>) =
        sql(conn.query_row("SELECT last_number, last_file_id FROM link_self", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        }))?;
    let previous =
        (last.max(0) as u64, last_id.as_deref().and_then(format::id_bytes).unwrap_or_default());
    let new = New { number, file_id, previous, reissues: 0, replacements: &replacements };
    let temporary = write_temporary(conn, me, folder, new, body, Some(&database.0))?;
    testing::check(Step::TempWritten)?;
    let file_text = format::id_text(&file_id);
    state::keep_file(
        conn,
        &me.copy,
        &OwnFile { number, file_id: file_text.clone(), key, reissues: 0 },
    )?;
    let path = folder.join(folder::name(&me.copy, number));
    folder::publish(&temporary, &path)?;
    testing::check(Step::Renamed)?;

    let tx = sql(conn.unchecked_transaction())?;
    sql(conn.execute(
        "UPDATE link_change SET number = ?1 WHERE copy_id = ?2 AND number IS NULL",
        params![number as i64, me.copy],
    ))?;
    sql(conn.execute(
        "UPDATE link_self SET last_number = ?1, last_file_id = ?2",
        params![number as i64, file_text],
    ))?;
    for notice in &notices {
        pass_on(conn, notice, number)?;
    }
    sql(conn.execute("DELETE FROM link_file WHERE writer <> ?1", [&me.copy]))?;
    sql(tx.commit())?;
    Ok(Some(path))
}

/// The waiting files in the folder that this copy wrote and holds the key of.
fn own_waiting(conn: &Connection, me: &Me, found: &[Found]) -> Result<Vec<(Found, OwnFile)>> {
    let files = state::own_files(conn, &me.copy)?;
    Ok(found
        .iter()
        .filter(|f| f.writer == me.copy && f.named_truly && !f.is_supplement())
        .filter_map(|f| {
            let own =
                files.iter().find(|own| own.number == f.number() && own.file_id == f.file_id())?;
            Some((f.clone(), own.clone()))
        })
        .collect())
}

/// What a supplement in the folder opens for `copy` with its present key. One
/// its copy would refuse, unsigned by a linked copy or renamed, opens nothing.
fn supplied(
    found: &[Found],
    copy: &CopyRow,
    copies: &BTreeMap<String, CopyRow>,
) -> BTreeSet<(format::Id, u64, format::Id)> {
    let id = format::id_bytes(&copy.id);
    let signed = |f: &Found| {
        copies.values().any(|c| c.state == CopyState::Linked && f.signed_by(&c.sign_public))
    };
    found
        .iter()
        .filter(|f| f.named_truly && signed(f))
        .filter_map(|f| match &f.header.body {
            Body::Supplement { recipient, recipient_key, entries }
                if Some(*recipient) == id && recipient_key[..] == copy.receive_public[..] =>
            {
                Some(entries)
            }
            _ => None,
        })
        .flatten()
        .map(|e| (e.writer, e.number, e.file_id))
        .collect()
}

/// Writes a key supplement for each copy that can't open a waiting file of this
/// one, or of a copy that left (041 FR-040).
pub fn supplements(
    conn: &Connection,
    me: &Me,
    folder: &Path,
    reading: &Reading,
    found: &[Found],
) -> Result<Vec<PathBuf>> {
    let mut waiting: Vec<(Found, Key)> =
        own_waiting(conn, me, found)?.into_iter().map(|(f, own)| (f, own.key)).collect();
    let copies = state::copies(conn)?;
    waiting.extend(
        reading
            .files
            .iter()
            .filter(|f| copies.get(&f.found.writer).is_some_and(|c| c.state == CopyState::Left))
            .map(|f| (f.found.clone(), f.key)),
    );
    let mut written = Vec::new();
    for copy in recipients(conn, me)? {
        let (Some(id), Ok(public)) =
            (format::id_bytes(&copy.id), Key::try_from(copy.receive_public.as_slice()))
        else {
            continue;
        };
        let already = supplied(found, &copy, &copies);
        let mut entries = Vec::new();
        for (file, key) in &waiting {
            let header = &file.header;
            let locked = match &header.body {
                Body::Changes { recipients, .. } => {
                    recipients.iter().any(|r| r.copy == id && r.key == public)
                }
                Body::Supplement { .. } => true,
            };
            if locked
                || file.writer == copy.id
                || already.contains(&(header.writer, header.number, header.file_id))
            {
                continue;
            }
            let Some((encapsulated, locked)) = format::lock_key(
                &public,
                &me.link,
                &header.writer,
                header.number,
                &header.file_id,
                key,
            ) else {
                return Err(super::damaged());
            };
            entries.push(Entry {
                writer: header.writer,
                number: header.number,
                file_id: header.file_id,
                encapsulated,
                locked,
            });
        }
        if entries.is_empty() {
            continue;
        }
        let number = next_number(conn, me, folder)?;
        let replacements = replacements(conn, me)?;
        let new = New {
            number,
            file_id: format::random().map_err(|_| super::internal())?,
            previous: (0, [0; 16]),
            reissues: 0,
            replacements: &replacements,
        };
        let body = Body::Supplement { recipient: id, recipient_key: public, entries };
        let temporary = write_temporary(conn, me, folder, new, body, None)?;
        let path = folder.join(folder::name(&me.copy, number));
        folder::publish(&temporary, &path)?;
        written.push(path);
    }
    Ok(written)
}

// -- Deleting -----------------------------------------------------------------

fn forget_file(conn: &Connection, me: &Me, number: u64) -> Result<()> {
    sql(conn.execute(
        "DELETE FROM link_file WHERE writer = ?1 AND number = ?2",
        params![me.copy, number as i64],
    ))?;
    Ok(())
}

/// Every header in the folder that belongs to this link, of a copy this one
/// knows and signed by it.
pub fn headers(conn: &Connection, folder: &Path, me: &Me) -> Result<Vec<Found>> {
    let (copies, notices) = (state::copies(conn)?, state::notices(conn)?);
    let checked = super::read::Verified::default();
    let rules = folder::Rules {
        known: &|writer| writer == me.copy || copies.contains_key(writer),
        applied: None,
        knowledge: copies.len() + notices.len(),
        purpose: folder::Purpose::Headers,
    };
    let scanned = folder::scan_with(folder, &rules, |f| {
        let ours =
            f.header.link == me.link && super::read::vouched(me, &copies, &notices, &checked, f);
        Ok(if ours { folder::Kept::Yes } else { folder::Kept::Remembered { left_out: false } })
    })?;
    // A list that stopped short is not the folder: tidying, re-keying and
    // pruning act on what is there, so none of them may act on part of it.
    if scanned.over {
        return Err(folder::too_many());
    }
    Ok(scanned.files.into_iter().filter_map(std::result::Result::ok).collect())
}

/// Removes this copy's leftover temporary files.
pub fn sweep(folder: &Path, me: &Me) -> Result<()> {
    for name in folder::names(folder)? {
        if folder::temporary_writer(&name) == Some(me.copy.as_str()) {
            folder::remove(&folder.join(name))?;
        }
    }
    Ok(())
}

/// A file that reached its finished name before this copy could note it.
pub fn adopt(conn: &Connection, me: &Me, found: &[Found]) -> Result<()> {
    let last: i64 = sql(conn.query_row("SELECT last_number FROM link_self", [], |r| r.get(0)))?;
    let newest = own_waiting(conn, me, found)?
        .into_iter()
        .filter(|(f, own)| own.reissues == 0 && f.number() > last.max(0) as u64)
        .max_by_key(|(f, _)| f.number());
    if let Some((file, own)) = newest {
        sql(conn.execute(
            "UPDATE link_self SET last_number = ?1, last_file_id = ?2",
            params![file.number() as i64, own.file_id],
        ))?;
    }
    Ok(())
}

/// Securely deletes what every copy that needs it has had, and drops the marks
/// that are no longer on their way.
pub fn tidy(conn: &Connection, me: &Me, reading: &Reading, found: &[Found]) -> Result<()> {
    let current = current(conn, me)?;
    let copies = state::copies(conn)?;
    let mut gone = BTreeSet::new();

    // This copy's own files. A key is kept until its file is deleted: the
    // folder given may not be the one that holds it (041 FR-040).
    for (file, own) in &own_waiting(conn, me, found)? {
        if current.iter().all(|c| c.confirmed >= own.position()) {
            folder::remove(&file.path)?;
            forget_file(conn, me, own.number)?;
            gone.insert(file.name.clone());
        }
    }

    // What each copy has applied of a copy that left, this one included.
    let applied = state::applied(conn)?;
    let has_applied = |copy: &CopyRow, of: &str, position: u64| {
        reading
            .files
            .iter()
            .filter(|f| f.found.writer == copy.id)
            .any(|f| f.payload.applied.get(of).copied().unwrap_or(0) >= position)
    };
    for file in found.iter().filter(|f| f.writer != me.copy) {
        let delete = match copies.get(&file.writer).map(|c| c.state) {
            Some(CopyState::Removed) => true,
            Some(CopyState::Left) if !file.is_supplement() => {
                let position = file.position();
                applied.get(&file.writer).is_some_and(|(number, _)| *number >= position)
                    && current.iter().all(|c| has_applied(c, &file.writer, position))
            }
            _ => false,
        };
        if delete {
            folder::remove(&file.path)?;
            gone.insert(file.name.clone());
        }
    }

    // A supplement goes with the last file it names.
    let left: BTreeSet<(format::Id, u64, format::Id)> = found
        .iter()
        .filter(|f| !f.is_supplement() && !gone.contains(&f.name))
        .map(|f| (f.header.writer, f.header.number, f.header.file_id))
        .collect();
    for file in found {
        let left_copy = copies.get(&file.writer).is_some_and(|c| c.state != CopyState::Linked);
        if let Body::Supplement { entries, .. } = &file.header.body
            && (file.writer == me.copy || left_copy)
            && !entries.iter().any(|e| left.contains(&(e.writer, e.number, e.file_id)))
        {
            folder::remove(&file.path)?;
        }
    }
    prune(conn, me, &current, reading, found)
}

/// How far the writers of the files still to apply here had applied this copy's,
/// at the least. A ready file with no changes can overwrite nothing.
fn least_seen(conn: &Connection, me: &Me, reading: &Reading) -> Result<Option<u64>> {
    let applied = state::applied(conn)?;
    Ok(reading
        .files
        .iter()
        .enumerate()
        .filter(|(i, file)| {
            let done = applied.get(&file.found.writer).map_or(0, |(number, _)| *number);
            file.found.position() > done
                && !(file.payload.changes.is_empty() && reading.ready.contains(i))
        })
        .map(|(_, file)| file.payload.applied.get(&me.copy).copied().unwrap_or(0))
        .min())
}

fn prune(
    conn: &Connection,
    me: &Me,
    current: &[CopyRow],
    reading: &Reading,
    found: &[Found],
) -> Result<()> {
    let confirmed = current.iter().map(|c| c.confirmed).chain(least_seen(conn, me, reading)?).min();
    let confirmed = confirmed.unwrap_or(i64::MAX as u64);
    sql(conn.execute(
        "DELETE FROM link_change WHERE copy_id = ?1 AND number <= ?2",
        params![me.copy, confirmed as i64],
    ))?;
    // Another copy's mark stays while its file waits.
    let waiting: Vec<_> = found
        .iter()
        .filter(|f| !f.is_supplement())
        .map(|f| json!([f.writer, f.position()]))
        .collect();
    sql(conn.execute(
        "DELETE FROM link_change WHERE copy_id <> ?1 AND NOT EXISTS (
             SELECT 1 FROM json_each(?2)
             WHERE value ->> 0 = copy_id AND value ->> 1 = number)",
        params![me.copy, json!(waiting).to_string()],
    ))?;
    // A photo or document that is gone again has nothing to add.
    sql(conn.execute_batch(
        "DELETE FROM link_change WHERE field_group = 'added' AND (
             (kind = 'photo' AND uid NOT IN (SELECT uid FROM photos)) OR
             (kind = 'document' AND uid NOT IN (SELECT uid FROM document_attachments)))",
    ))?;
    Ok(())
}

/// After a removal: the removed copy's files go, and what it could read of this
/// copy's is written again under new keys (041 FR-029, FR-031). Every write
/// runs it again, finishing what an unavailable folder stopped.
pub fn reissue(conn: &Connection, me: &Me, folder: &Path) -> Result<()> {
    for copy in state::copies(conn)?.into_values().filter(|c| c.state == CopyState::Removed) {
        reissue_without(conn, me, folder, &copy.id)?;
    }
    Ok(())
}

fn reissue_without(conn: &Connection, me: &Me, folder: &Path, removed: &str) -> Result<()> {
    let found = headers(conn, folder, me)?;
    let removed_id = format::id_bytes(removed);
    for file in found.iter().filter(|f| f.writer == removed) {
        folder::remove(&file.path)?;
    }
    let supplied: BTreeSet<(format::Id, u64, format::Id)> = found
        .iter()
        .filter_map(|f| match &f.header.body {
            Body::Supplement { recipient, entries, .. } if Some(*recipient) == removed_id => {
                Some(entries)
            }
            _ => None,
        })
        .flatten()
        .map(|e| (e.writer, e.number, e.file_id))
        .collect();
    for (file, own) in own_waiting(conn, me, &found)? {
        let header = &file.header;
        let read_by_removed = match &header.body {
            Body::Changes { recipients, .. } => {
                recipients.iter().any(|r| Some(r.copy) == removed_id)
                    || supplied.contains(&(header.writer, header.number, header.file_id))
            }
            Body::Supplement { .. } => false,
        };
        if !read_by_removed {
            continue;
        }
        let database = Scratch::beside(conn)?;
        // A file damaged in the folder must not stop every later write.
        if folder::extract_database(&file, &database.0)?.is_err() {
            log::warn!("a waiting changes file couldn't be read to write it again");
            continue;
        }
        let key: Key = format::random().map_err(|_| super::internal())?;
        {
            let Ok(inner) = super::read::open_database(&database.0, &raw_passphrase(&own.key))?
            else {
                log::warn!("a waiting changes file didn't open with its key");
                continue;
            };
            sql(inner.pragma_update(None, "rekey", raw_passphrase(&key).as_str()))?;
        }
        let number = next_number(conn, me, folder)?;
        let file_id: format::Id = format::random().map_err(|_| super::internal())?;
        let copies = recipients(conn, me)?;
        let body = changes_body(me, &copies, number, &file_id, &key, &database.0)?;
        let replacements = replacements(conn, me)?;
        let new = New {
            number,
            file_id,
            previous: (header.previous_number, header.previous_id),
            reissues: own.position(),
            replacements: &replacements,
        };
        let temporary = write_temporary(conn, me, folder, new, body, Some(&database.0))?;
        state::keep_file(
            conn,
            &me.copy,
            &OwnFile { number, file_id: format::id_text(&file_id), key, reissues: own.position() },
        )?;
        folder::publish(&temporary, &folder.join(folder::name(&me.copy, number)))?;
        folder::remove(&file.path)?;
        forget_file(conn, me, own.number)?;
    }
    // Its supplements open nothing any more.
    for file in &found {
        if let Body::Supplement { recipient, .. } = &file.header.body
            && file.writer == me.copy
            && Some(*recipient) == removed_id
        {
            folder::remove(&file.path)?;
        }
    }
    Ok(())
}

/// Securely deletes the files named for `copies`, without reading any.
pub fn delete_named(folder: &Path, copies: &[String]) -> Result<()> {
    for name in folder::names(folder)? {
        if folder::parse_name(&name).is_some_and(|(copy, _)| copies.iter().any(|c| c == copy)) {
            folder::remove(&folder.join(name))?;
        }
    }
    Ok(())
}

/// Securely deletes every file of the link, as the last linked copy does.
pub fn delete_all(conn: &Connection, me: &Me, folder: &Path) -> Result<()> {
    let copies = state::copies(conn)?;
    for name in folder::names(folder)? {
        let of_link = folder::parse_name(&name).is_some_and(|(copy, _)| copies.contains_key(copy));
        if of_link || folder::temporary_writer(&name) == Some(me.copy.as_str()) {
            folder::remove(&folder.join(name))?;
        }
    }
    // Files of this link under other names. A folder that holds more than a
    // scan reads keeps those (042 FR-027).
    let others = match headers(conn, folder, me) {
        Err(err) if err.code == "LINK_TOO_MANY_FILES" => Vec::new(),
        others => others?,
    };
    for file in others {
        folder::remove(&file.path)?;
    }
    Ok(())
}
