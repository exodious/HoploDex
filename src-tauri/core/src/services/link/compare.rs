//! Comparing what the waiting files say with the collection here (041 "Compare
//! and apply"): each writer's latest word on each thing, listed as a change or
//! a conflict.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, OptionalExtension};

use super::read::{self, File, Reading};
use super::state::{self, Me, sql};
use super::{Change, CopyState, Problem, Result, Status, display, values};
use crate::db::Cached;
use crate::services::restore::compare::Attachment;

/// What taking an item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Takes one field group's value.
    Group,
    Add,
    Delete,
    /// The other copy keeps a record that is here too: send it what belongs to
    /// it.
    Kept,
}

/// One thing the waiting files say, against what is here.
#[derive(Debug, Clone)]
pub struct Item {
    pub kind: String,
    pub uid: String,
    pub group: String,
    /// Which of the sources says so.
    pub source: usize,
    /// The newest source holding it: what an added thing is saved from.
    pub newest: usize,
    pub act: Act,
    /// `None` for what is taken without being listed.
    pub status: Option<Status>,
    /// For a record, policy or place deleted on one copy: what the other did
    /// with it that the deleting copy hasn't seen (042 FR-008).
    pub unseen: Vec<Unseen>,
    /// The other copy's main photo, where another waiting file adds it.
    pub photo: Option<Attachment>,
}

/// What `source` would have taken for `item`, as one string to compare: a
/// field group's value, an added record's every value, an added attachment's
/// description. A delete has none.
pub(super) fn incoming(source: &Connection, item: &Item) -> Result<Option<String>> {
    let (kind, uid) = (item.kind.as_str(), item.uid.as_str());
    Ok(match item.act {
        Act::Delete | Act::Kept => None,
        Act::Group => values::group(source, kind, uid, &item.group)?,
        Act::Add if is_attachment(kind) => {
            display::attachment(source, kind, uid).map(|a| a.describe())
        }
        Act::Add => values::everything(source, kind, uid)?,
    })
}

/// One thing the other copy of a delete hasn't seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unseen {
    /// A changed field group.
    Group(String),
    /// A photo or document added to it.
    Attached(&'static str),
    /// The name of a record or policy that now uses it.
    UsedBy(String),
}

impl Item {
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.kind, self.uid, self.group)
    }

    pub fn change(&self, from: &str) -> Option<Change> {
        Some(Change {
            incoming: None,
            key: self.key(),
            kind: self.kind.clone(),
            uid: self.uid.clone(),
            field_group: self.group.clone(),
            from: from.to_owned(),
            status: self.status?,
            label: None,
            record: self.uid.clone(),
            mine: None,
            theirs: None,
        })
    }
}

pub fn is_attachment(kind: &str) -> bool {
    matches!(kind, "photo" | "document")
}

/// The kind and identifier of what a photo or document belongs to.
pub fn owner_of(conn: &Connection, kind: &str, uid: &str) -> Result<Option<(String, String)>> {
    let policy = if kind == "document" { "WHEN t.policy_id IS NOT NULL THEN 'policy'" } else { "" };
    let via_policy = if kind == "document" {
        ", (SELECT uid FROM insurance_policies WHERE id = t.policy_id)"
    } else {
        ""
    };
    sql(conn
        .cached_row(
            &format!(
                "SELECT CASE WHEN t.firearm_id IS NOT NULL THEN 'firearm'
                             {policy} ELSE 'accessory' END,
                        coalesce((SELECT uid FROM firearms WHERE id = t.firearm_id),
                                 (SELECT uid FROM accessories WHERE id = t.accessory_id){via_policy})
                 FROM {} t WHERE t.uid = ?1",
                values::table(kind)
            ),
            [uid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())
}

/// This copy's own marks: by thing, each group and the file that carried it.
struct Own(Marks);

type Marks = BTreeMap<(String, String), Vec<(String, Option<u64>)>>;

/// Whether a writer that had applied this copy's files up to `seen` hasn't seen
/// a mark.
fn unseen(number: Option<u64>, seen: u64) -> bool {
    number.is_none_or(|n| n > seen)
}

impl Own {
    fn load(conn: &Connection, me: &Me) -> Result<Own> {
        let rows: Vec<(String, String, String, Option<i64>)> = sql(conn
            .prepare_cached(
                "SELECT kind, uid, field_group, number FROM link_change WHERE copy_id = ?1",
            )
            .and_then(|mut stmt| {
                stmt.query_map([&me.copy], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .collect()
            }))?;
        let mut own: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (kind, uid, group, number) in rows {
            own.entry((kind, uid)).or_default().push((group, number.map(|n| n.max(0) as u64)));
        }
        Ok(Own(own))
    }

    /// Whether any mark of `groups` (any at all when empty) on the thing is
    /// unseen.
    fn unseen(&self, kind: &str, uid: &str, groups: &[&str], seen: u64) -> bool {
        self.0.get(&(kind.to_owned(), uid.to_owned())).is_some_and(|marks| {
            marks.iter().any(|(group, number)| {
                (groups.is_empty() || groups.contains(&group.as_str())) && unseen(*number, seen)
            })
        })
    }

    /// What this copy did with a thing that a writer that had applied its files
    /// up to `seen` hasn't seen.
    fn changes(&self, conn: &Connection, kind: &str, uid: &str, seen: u64) -> Result<Vec<Unseen>> {
        let mut found = Vec::new();
        if let Some(marks) = self.0.get(&(kind.to_owned(), uid.to_owned())) {
            let mut groups: Vec<&String> = marks
                .iter()
                .filter(|(g, n)| g != "added" && g != "deleted" && unseen(*n, seen))
                .map(|(group, _)| group)
                .collect();
            groups.sort();
            found.extend(groups.into_iter().cloned().map(Unseen::Group));
        }
        // One sent again whole carries what it already had.
        if !self.unseen(kind, uid, &["added"], seen) {
            let mut added = Vec::new();
            for ((k, u), marks) in &self.0 {
                super::folder::go_on()?;
                if is_attachment(k)
                    && marks.iter().any(|(group, n)| group == "added" && unseen(*n, seen))
                    && owner_of(conn, k, u)?.is_some_and(|o| o.0 == kind && o.1 == uid)
                {
                    added.push((k.as_str(), u.as_str()));
                }
            }
            attached(&mut found, conn, kind, uid, &added)?;
        }
        for (k, u, group) in values::pointing_at(conn, kind, uid)? {
            super::folder::go_on()?;
            if self.unseen(&k, &u, &[group.as_str(), "added"], seen) {
                found.extend(display::label(conn, &k, &u).map(Unseen::UsedBy));
            }
        }
        Ok(found)
    }

    /// Whether a photo or document added to the record here is unseen.
    fn attached_unseen(&self, conn: &Connection, kind: &str, uid: &str, seen: u64) -> Result<bool> {
        for ((attachment, attached), marks) in &self.0 {
            super::folder::go_on()?;
            if is_attachment(attachment)
                && marks.iter().any(|(group, n)| group == "added" && unseen(*n, seen))
                && owner_of(conn, attachment, attached)?
                    .is_some_and(|owner| owner.0 == kind && owner.1 == uid)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The latest word on one thing.
#[derive(Default)]
struct Words {
    /// Added (`true`) or deleted, and by which file.
    presence: Option<(bool, usize)>,
    /// Groups changed since, each by which file.
    groups: BTreeMap<String, usize>,
}

/// What the ready files say, in the order they apply.
pub fn items(conn: &Connection, me: &Me, files: &[File], ready: &[usize]) -> Result<Vec<Item>> {
    let mut words: BTreeMap<(String, String), Words> = BTreeMap::new();
    for &i in ready {
        let mut rows: Vec<_> = files[i].payload.changes.iter().collect();
        rows.sort_by_key(|r| (r.group != "added" && r.group != "deleted", r.kind.clone()));
        for row in rows {
            let word = words.entry((row.kind.clone(), row.uid.clone())).or_default();
            match row.group.as_str() {
                "added" | "deleted" => {
                    word.presence = Some((row.group == "added", i));
                    word.groups.clear();
                }
                group => {
                    if !matches!(word.presence, Some((false, _))) {
                        word.groups.insert(group.to_owned(), i);
                    }
                }
            }
        }
    }
    let own = Own::load(conn, me)?;
    let sources = read::sources(files);
    let seen = |i: usize| files[i].payload.applied.get(&me.copy).copied().unwrap_or(0);
    let mut items = Vec::new();
    let item = |kind: &str, uid: &str, group: &str, source: usize, act: Act, status| Item {
        kind: kind.to_owned(),
        uid: uid.to_owned(),
        group: group.to_owned(),
        source,
        newest: source,
        act,
        status,
        unseen: Vec::new(),
        photo: None,
    };
    let status = |conflict: bool| Some(if conflict { Status::Conflict } else { Status::Change });

    // Records, policies and locations first: attachments depend on them.
    for ((kind, uid), word) in words.iter().filter(|((kind, _), _)| !is_attachment(kind)) {
        super::testing::check(super::testing::Step::IncomingRecord)?;
        super::folder::go_on()?;
        let here = values::id_of(conn, kind, uid)?.is_some();
        match word.presence {
            Some((false, i)) => {
                if here {
                    let conflict = own.unseen(kind, uid, &[], seen(i))
                        || own.attached_unseen(conn, kind, uid, seen(i))?
                        || values::pointing_at(conn, kind, uid)?.iter().any(|(k, u, group)| {
                            own.unseen(k, u, &[group.as_str(), "added"], seen(i))
                        });
                    items.push(item(kind, uid, "deleted", i, Act::Delete, status(conflict)));
                }
            }
            Some((true, i)) if !here => {
                let conflict = own.unseen(kind, uid, &["deleted"], seen(i));
                let mut add = item(kind, uid, "added", i, Act::Add, status(conflict));
                let files = word.groups.values().copied().chain([i]);
                add.newest = files.max_by_key(|&j| position(ready, j)).unwrap_or(i);
                items.push(add);
                for (group, &later) in &word.groups {
                    // Taken along with the record.
                    items.push(item(kind, uid, group, later, Act::Group, None));
                }
            }
            Some((true, i)) => {
                items.push(item(kind, uid, "added", i, Act::Kept, None));
                let mut groups: BTreeMap<String, usize> =
                    super::record::columns(values::table(kind))
                        .into_iter()
                        // A file names a main photo only where it changed.
                        .filter(|(group, _)| *group != "mainPhoto")
                        .map(|(group, _)| (group.to_owned(), i))
                        .collect();
                if matches!(kind.as_str(), "firearm" | "accessory") {
                    groups.insert("mount".into(), i);
                    groups.insert("dispositionHistory".into(), i);
                }
                groups.extend(word.groups.clone());
                for (group, from) in groups {
                    let theirs = &*sources(from)?;
                    if values::group(theirs, kind, uid, &group)?
                        != values::group(conn, kind, uid, &group)?
                    {
                        let conflict = own.unseen(kind, uid, &[&group], seen(from));
                        items.push(item(kind, uid, &group, from, Act::Group, status(conflict)));
                    }
                }
            }
            None if here => {
                for (group, &i) in &word.groups {
                    let theirs = values::group(&*sources(i)?, kind, uid, group)?;
                    if theirs.is_some() && theirs != values::group(conn, kind, uid, group)? {
                        let conflict = own.unseen(kind, uid, &[group, "added"], seen(i));
                        items.push(item(kind, uid, group, i, Act::Group, status(conflict)));
                    }
                }
            }
            None => {
                // Changed there, deleted here: bring it back or leave it gone.
                if let Some(&i) = word.groups.values().max_by_key(|&&i| position(ready, i))
                    && own.unseen(kind, uid, &["deleted"], seen(i))
                    && values::id_of(&*sources(i)?, kind, uid)?.is_some()
                {
                    items.push(item(kind, uid, "added", i, Act::Add, Some(Status::Conflict)));
                }
            }
        }
    }

    for ((kind, uid), word) in words.iter().filter(|((kind, _), _)| is_attachment(kind)) {
        super::folder::go_on()?;
        let Some((added, i)) = word.presence else { continue };
        let here = values::id_of(conn, kind, uid)?.is_some();
        if !added {
            if here {
                let owner = owner_of(conn, kind, uid)?;
                // With its owner's delete it goes or stays as the owner does.
                let with_owner = owner.is_some_and(|(owner_kind, owner)| {
                    items
                        .iter()
                        .any(|x| x.act == Act::Delete && x.kind == owner_kind && x.uid == owner)
                });
                if !with_owner {
                    items.push(item(kind, uid, "deleted", i, Act::Delete, Some(Status::Change)));
                }
            }
            continue;
        }
        if here {
            continue;
        }
        let source = &*sources(i)?;
        let Some((owner_kind, owner)) = owner_of(source, kind, uid)? else { continue };
        let coming =
            items.iter().any(|x| x.act == Act::Add && x.kind == owner_kind && x.uid == owner);
        if values::id_of(conn, &owner_kind, &owner)?.is_some() {
            let conflict = own.unseen(kind, uid, &["deleted"], seen(i));
            items.push(item(kind, uid, "added", i, Act::Add, status(conflict)));
        } else if coming {
            items.push(item(kind, uid, "added", i, Act::Add, None));
        } else if own.unseen(&owner_kind, &owner, &["deleted"], seen(i)) {
            items.push(item(&owner_kind, &owner, "added", i, Act::Add, Some(Status::Conflict)));
            items.push(item(kind, uid, "added", i, Act::Add, None));
        }
    }

    // A disposal takes mounts off: one made here that its writer hasn't seen
    // isn't lost without a choice.
    for x in items.iter_mut().filter(|x| x.act == Act::Group && x.group == "status") {
        super::folder::go_on()?;
        let (kind, uid) = (x.kind.as_str(), x.uid.as_str());
        let disposed: bool = sql((*sources(x.source)?).cached_row(
            &format!("SELECT status = 'disposed' FROM {} WHERE uid = ?1", values::table(kind)),
            [uid],
            |r| r.get(0),
        ))?;
        if !disposed {
            continue;
        }
        let seen = seen(x.source);
        let mounted_here = values::id_of(conn, kind, uid)?
            .map(|id| values::host(conn, kind, id))
            .transpose()?
            .flatten()
            .is_some();
        if (mounted_here && own.unseen(kind, uid, &["mount"], seen))
            || values::pointing_at(conn, kind, uid)?.iter().any(|(k, u, group)| {
                group == "mount" && own.unseen(k, u, &["mount", "added"], seen)
            })
        {
            x.status = Some(Status::Conflict);
        }
    }

    // What would point at something deleted here asks about that thing first
    // (041 FR-018); what it brings back may point further.
    let mut next = 0;
    while next < items.len() {
        super::folder::go_on()?;
        let source = items[next].source;
        for (kind, uid, _) in brought(&*sources(source)?, &items, &items[next])? {
            let about = |x: &Item, act| x.act == act && x.kind == kind && x.uid == uid;
            if let Some(delete) = items.iter_mut().find(|x| about(x, Act::Delete)) {
                delete.status = Some(Status::Conflict);
            } else if !items.iter().any(|x| about(x, Act::Add))
                && values::id_of(conn, &kind, &uid)?.is_none()
            {
                let conflict = Some(Status::Conflict);
                items.push(item(&kind, &uid, "added", source, Act::Add, conflict));
            }
        }
        next += 1;
    }

    // What the rows about a delete say of the copy that didn't delete.
    let deletes = |x: &Item| {
        x.status == Some(Status::Conflict)
            && matches!(x.group.as_str(), "added" | "deleted")
            && !is_attachment(&x.kind)
    };
    let (mut added, mut users) = (BTreeMap::new(), BTreeMap::new());
    if items.iter().any(|x| deletes(x) && x.group == "added") {
        // By owner, what the files add to it; by target, what takes to it.
        for ((kind, uid), word) in &words {
            super::folder::go_on()?;
            if is_attachment(kind)
                && let Some((true, i)) = word.presence
                && let Some(owner) = owner_of(&*sources(i)?, kind, uid)?
            {
                added.entry(owner).or_insert_with(Vec::new).push((kind.as_str(), uid.as_str()));
            }
        }
        for x in &items {
            super::folder::go_on()?;
            let user = (x.kind.clone(), x.uid.clone());
            let word = words.get(&user);
            for (kind, uid, group) in brought(&*sources(x.source)?, &items, x)? {
                if x.act == Act::Add
                    && !word.is_some_and(|w| {
                        matches!(w.presence, Some((true, _))) || w.groups.contains_key(&group)
                    })
                {
                    continue;
                }
                let found: &mut BTreeMap<_, _> = users.entry((kind, uid)).or_default();
                found.entry(user.clone()).or_insert(x.source);
            }
        }
    }
    for x in items.iter_mut().filter(|x| deletes(x)) {
        super::folder::go_on()?;
        if x.group == "deleted" {
            x.unseen = own.changes(conn, &x.kind, &x.uid, seen(x.source))?;
            continue;
        }
        let thing = (x.kind.clone(), x.uid.clone());
        let word = words.get(&thing);
        x.unseen.extend(word.into_iter().flat_map(|w| w.groups.keys().cloned().map(Unseen::Group)));
        // One sent again whole carries what it already had.
        if word.is_none_or(|w| w.presence.is_none()) {
            // The file that names the main photo, where one does.
            let named = word.and_then(|w| w.groups.get("mainPhoto").copied());
            let source = sources(named.unwrap_or(x.source))?;
            let added = added.get(&thing).map_or(&[][..], Vec::as_slice);
            attached(&mut x.unseen, &source, &x.kind, &x.uid, added)?;
        }
        for ((kind, uid), i) in users.remove(&thing).unwrap_or_default() {
            super::folder::go_on()?;
            let name = match display::label(conn, &kind, &uid) {
                Some(name) => Some(name),
                None => display::label(&*sources(i)?, &kind, &uid),
            };
            x.unseen.extend(name.map(Unseen::UsedBy));
        }
    }
    for x in items.iter_mut().filter(|x| x.group == "mainPhoto") {
        super::folder::go_on()?;
        let source = sources(x.source)?;
        if let Some(id) = values::id_of(&source, &x.kind, &x.uid)?
            && let Some(main) = values::main_photo(&source, &x.kind, id)?
            && let Some(&Words { presence: Some((true, i)), .. }) =
                words.get(&("photo".to_owned(), main.clone()))
        {
            x.photo = display::attachment(&*sources(i)?, "photo", &main);
        }
    }
    Ok(items)
}

/// Lists the photos and documents `added` to a thing. A main photo that is one
/// of them says nothing more than "photo added", as for a record's first photo,
/// which becomes its main one by itself.
fn attached(
    unseen: &mut Vec<Unseen>,
    conn: &Connection,
    kind: &str,
    uid: &str,
    added: &[(&str, &str)],
) -> Result<()> {
    let main_photo = Unseen::Group("mainPhoto".to_owned());
    if unseen.contains(&main_photo)
        && let Some(id) = values::id_of(conn, kind, uid)?
        && let Some(main) = values::main_photo(conn, kind, id)?
        && added.iter().any(|(k, u)| *k == "photo" && *u == main)
    {
        unseen.retain(|one| *one != main_photo);
    }
    for attachment in ["photo", "document"] {
        if added.iter().any(|(k, _)| *k == attachment) {
            unseen.push(Unseen::Attached(attachment));
        }
    }
    Ok(())
}

/// What taking `item` would point at, as `source` has it: each target's kind
/// and identifier, and the field group that points.
pub fn brought(
    source: &Connection,
    items: &[Item],
    item: &Item,
) -> Result<Vec<(String, String, String)>> {
    if !matches!(item.act, Act::Group | Act::Add) {
        return Ok(Vec::new());
    }
    let mut targets = values::points_at(source, &item.kind, &item.uid)?;
    targets.retain(|(_, _, group)| match item.act {
        Act::Group => *group == item.group,
        // A later file's word on a group of an added thing stands instead.
        _ => !items.iter().any(|x| {
            x.act == Act::Group && x.kind == item.kind && x.uid == item.uid && x.group == *group
        }),
    });
    Ok(targets)
}

/// Where a file stands in the order they apply.
fn position(ready: &[usize], file: usize) -> usize {
    ready.iter().position(|&i| i == file).unwrap_or(0)
}

/// Copies that have applied all of each other's changes and hold nothing unsent
/// must hold the same (041 FR-022).
pub fn mismatches(conn: &Connection, me: &Me, reading: &Reading) -> Result<Vec<Problem>> {
    let copies = state::copies(conn)?;
    let applied = state::applied(conn)?;
    let applied = |copy: &str| applied.get(copy).map_or(0, |(number, _)| *number);
    let own: Vec<Option<i64>> = sql(conn
        .prepare_cached("SELECT number FROM link_change WHERE copy_id = ?1")
        .and_then(|mut stmt| stmt.query_map([&me.copy], |r| r.get(0))?.collect()))?;
    // Copies with changes waiting here that are not applied.
    let unapplied: BTreeSet<&str> = reading
        .files
        .iter()
        .filter(|f| !f.payload.changes.is_empty() && f.found.position() > applied(&f.found.writer))
        .map(|f| f.found.writer.as_str())
        .collect();
    if !unapplied.is_empty() || !reading.held.is_empty() || own.contains(&None) {
        return Ok(Vec::new());
    }
    let mut problems = Vec::new();
    let mut mine = None;
    for copy in copies.values().filter(|c| c.id != me.copy && c.state == CopyState::Linked) {
        let latest = reading
            .files
            .iter()
            .filter(|f| f.found.writer == copy.id && f.found.position() >= applied(&copy.id))
            .max_by_key(|f| (f.found.position(), f.found.number()));
        let Some(file) = latest else { continue };
        let seen = file.payload.applied.get(&me.copy).copied().unwrap_or(0);
        let others_agree = copies
            .values()
            .filter(|c| c.id != me.copy && c.id != copy.id && c.state != CopyState::Removed)
            .all(|c| file.payload.applied.get(&c.id).copied().unwrap_or(0) == applied(&c.id));
        if own.iter().flatten().any(|n| *n as u64 > seen) || !others_agree {
            continue;
        }
        let mine = match mine {
            Some(mine) => mine,
            None => *mine.insert(values::fingerprint(conn)?),
        };
        if file.payload.fingerprint.as_deref().is_some_and(|theirs| theirs != mine) {
            problems.push(Problem::Mismatch { copy: copy.id.clone() });
        }
    }
    Ok(problems)
}
