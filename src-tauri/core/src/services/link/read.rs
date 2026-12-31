//! Reading what waits in the folder (041 "How a reader takes a file"): names,
//! headers, key replacements, signatures, and only then the database; what each
//! file says about copies and notices; and the order the files apply in
//! (041 FR-016).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;

use rusqlite::{Connection, ErrorCode};

use super::folder::{self, Found, Scratch};
use super::format::{self, Body, Id, Key, Replacement};
use super::state::{self, CopyRow, Me, NoticeRow, sql};
use super::{CopyState, Problem, RefusalReason, Result, WaitReason};
use crate::commands::CommandError;
use crate::db::{self, OpenError, upgrade};
use crate::services::passphrase::Passphrase;

/// One row of a file's `link_change`.
#[derive(Debug, Clone)]
pub struct ChangeRow {
    pub kind: String,
    pub uid: String,
    pub group: String,
}

/// What a file's decrypted database holds about the exchange, and the database.
pub struct Payload {
    database: Scratch,
    pub changes: Vec<ChangeRow>,
    pub applied: BTreeMap<String, u64>,
    pub notices: Vec<NoticeRow>,
    pub copies: BTreeMap<String, CopyRow>,
    pub fingerprint: Option<Vec<u8>>,
}

impl Payload {
    /// Whether applying it is something its writer waits to hear.
    pub fn carries_something(&self, found: &Found) -> bool {
        !self.changes.is_empty()
            || !self.notices.is_empty()
            || !found.header.replacements.is_empty()
    }
}

/// A changes file of another copy, verified and opened.
pub struct File {
    pub found: Found,
    pub payload: Payload,
    /// The database's key, to open it for a copy that was not among its
    /// recipients.
    pub key: Key,
}

impl File {
    fn open(&self) -> Result<Connection> {
        sql(db::key_copy(&self.payload.database.0, &raw_passphrase(&self.key)))
    }
}

/// The database a change is taken from, by its index.
pub type Source<'a> = dyn Fn(usize) -> Result<Rc<Connection>> + 'a;

/// How many of the waiting files' databases are held open at once.
const HELD_OPEN: usize = 16;

/// Opens the files' databases as they are asked for, keeping the latest open.
pub fn sources(files: &[File]) -> impl Fn(usize) -> Result<Rc<Connection>> + '_ {
    let open = RefCell::new(VecDeque::<(usize, Rc<Connection>)>::new());
    move |i| {
        let mut open = open.borrow_mut();
        let conn = match open.iter().position(|(at, _)| *at == i).and_then(|at| open.remove(at)) {
            Some((_, conn)) => conn,
            None => Rc::new(files[i].open()?),
        };
        open.push_front((i, conn.clone()));
        open.truncate(HELD_OPEN);
        Ok(conn)
    }
}

#[derive(Default)]
pub struct Reading {
    pub files: Vec<File>,
    /// Indexes into `files` of those to apply now, in order.
    pub ready: Vec<usize>,
    /// Where each writer's sequence stands once `ready` is applied.
    pub positions: BTreeMap<String, u64>,
    pub refused: Vec<(String, RefusalReason)>,
    pub held: Vec<(String, WaitReason)>,
    /// Files whose signature verified, in a database layout newer than this
    /// app's.
    pub too_new: Vec<Found>,
    pub problems: Vec<Problem>,
}

/// Whether SQLite failed because of this computer, not what the file holds.
fn local(err: &rusqlite::Error) -> bool {
    matches!(
        err.sqlite_error_code(),
        Some(
            ErrorCode::DiskFull
                | ErrorCode::SystemIoFailure
                | ErrorCode::CannotOpen
                | ErrorCode::ReadOnly
                | ErrorCode::OutOfMemory
                | ErrorCode::DatabaseBusy
                | ErrorCode::DatabaseLocked
        )
    )
}

fn unopened(err: rusqlite::Error) -> Result<RefusalReason> {
    if local(&err) { Err(CommandError::from_db(err)) } else { Ok(RefusalReason::Damaged) }
}

/// Opens the database in `path`, keyed with a file's own key, reading an older
/// layout through this temporary copy (041 FR-021). The inner error is why the
/// file is refused; the outer one is a failure here.
pub fn open_database(
    path: &Path,
    passphrase: &Passphrase,
) -> Result<std::result::Result<Connection, RefusalReason>> {
    // Only read, so checked as a compared copy is, which a lock can stop (003
    // FR-037).
    let checked = db::check_read_copy(path, passphrase, &folder::stop_asked);
    // A stopped check says nothing about the file: it is read again later.
    folder::go_on()?;
    let conn = match checked {
        Ok(conn) => conn,
        Err(OpenError::NewerVersion) => return Ok(Err(RefusalReason::Newer)),
        Err(OpenError::InUse) => {
            return Err(CommandError::new(
                CommandError::DATABASE_UNAVAILABLE,
                "HoploDex can't reach the database file.",
            ));
        }
        Err(OpenError::Internal(err)) => return unopened(err).map(Err),
        Err(_) => return Ok(Err(RefusalReason::Damaged)),
    };
    let (conn, upgraded) =
        db::stoppable(conn, &folder::stop_asked, |conn| upgrade_copy(conn, path));
    folder::go_on()?;
    Ok(upgraded?.map(|()| conn))
}

/// Brings a checked scratch copy in an older layout up to this build's.
pub fn upgrade_copy(
    conn: &Connection,
    path: &Path,
) -> Result<std::result::Result<(), RefusalReason>> {
    let due = match upgrade::steps_due(conn, path) {
        Ok(due) => due,
        Err(err) => return unopened(err).map(Err),
    };
    if !due.is_empty()
        && let Err(err) = upgrade::upgrade(conn, &upgrade::build_steps(path), None, &mut |_, _| {})
    {
        return match err.into_sqlite() {
            Ok(err) => unopened(err).map(Err),
            Err(_) => Ok(Err(RefusalReason::Damaged)),
        };
    }
    Ok(Ok(()))
}

/// A raw database key as SQLCipher takes it.
pub fn raw_passphrase(key: &Key) -> Passphrase {
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    Passphrase::from_input(format!("x'{hex}'"))
}

fn open_payload(
    conn: &Connection,
    found: &Found,
    key: &Key,
) -> Result<std::result::Result<Payload, RefusalReason>> {
    let file = Scratch::beside(conn)?;
    if let Err(why) = folder::extract_database(found, &file.0)? {
        return Ok(Err(why));
    }
    let passphrase = raw_passphrase(key);
    // Asked before the upgrade below adds the table: a file written without
    // saved hashes made its match value another way, so it isn't compared
    // (042 SC-007). Its changes apply as any file's.
    // A file that can't be read is told apart by the open below.
    let hashless = db::key_copy(&file.0, &passphrase)
        .and_then(|conn| {
            conn.query_row(
                "SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'content_digest')",
                [],
                |r| r.get(0),
            )
        })
        .unwrap_or(false);
    let inner = match open_database(&file.0, &passphrase)? {
        Ok(inner) => inner,
        Err(why) => return Ok(Err(why)),
    };
    match read_payload(file, inner) {
        Ok(mut payload) => {
            if hashless {
                payload.fingerprint = None;
            }
            Ok(Ok(payload))
        }
        Err(err) if err.code == CommandError::DATABASE_UNAVAILABLE || err.code == "DISK_FULL" => {
            Err(err)
        }
        Err(_) => Ok(Err(RefusalReason::Damaged)),
    }
}

fn read_payload(database: Scratch, conn: Connection) -> Result<Payload> {
    let changes = sql(conn.prepare("SELECT kind, uid, field_group FROM link_change").and_then(
        |mut stmt| {
            stmt.query_map([], |r| {
                Ok(ChangeRow { kind: r.get(0)?, uid: r.get(1)?, group: r.get(2)? })
            })?
            .collect()
        },
    ))?;
    let applied = state::applied(&conn)?.into_iter().map(|(c, (n, _))| (c, n)).collect();
    let notices = state::notices(&conn)?;
    let copies = state::copies(&conn)?;
    let fingerprint =
        sql(conn.prepare("SELECT sha256 FROM link_fingerprint").and_then(|mut stmt| {
            stmt.query_map([], |r| r.get::<_, Vec<u8>>(0))?.collect::<rusqlite::Result<Vec<_>>>()
        }))?
        .pop();
    Ok(Payload { database, changes, applied, notices, copies, fingerprint })
}

/// Signing keys, and signing and receiving keys as pairs.
type Keys = (BTreeSet<Vec<u8>>, BTreeSet<(Vec<u8>, Vec<u8>)>);

/// The keys this copy knows `copy` has had.
fn keys_of(copies: &BTreeMap<String, CopyRow>, notices: &[NoticeRow], copy: &str) -> Keys {
    let mut sign = BTreeSet::new();
    let mut pairs = BTreeSet::new();
    let mut add = |s: &[u8], r: &[u8]| {
        sign.insert(s.to_vec());
        pairs.insert((s.to_vec(), r.to_vec()));
    };
    if let Some(c) = copies.get(copy) {
        add(&c.sign_public, &c.receive_public);
    }
    for n in notices.iter().filter(|n| n.about == copy) {
        if let (Some(s), Some(r)) = (&n.old_sign, &n.old_receive) {
            add(s, r);
        }
        if let (Some(s), Some(r)) = (&n.sign_public, &n.receive_public) {
            add(s, r);
        }
    }
    (sign, pairs)
}

/// The signing keys `copy` signs with now: the one listed for it, and those
/// replacing it.
fn current_signers(
    copies: &BTreeMap<String, CopyRow>,
    notices: &[NoticeRow],
    copy: &str,
) -> BTreeSet<Vec<u8>> {
    let mut keys: BTreeSet<Vec<u8>> =
        copies.get(copy).map(|c| c.sign_public.clone()).into_iter().collect();
    loop {
        let before = keys.len();
        for n in notices.iter().filter(|n| n.about == copy) {
            if let (Some(old), Some(new)) = (&n.old_sign, &n.sign_public)
                && keys.contains(old)
            {
                keys.insert(new.clone());
            }
        }
        if keys.len() == before {
            return keys;
        }
    }
}

/// Key replacements already verified in one read: each distinct record is
/// verified once, however many files carry it (041 FR-038).
#[derive(Default)]
pub struct Verified(RefCell<HashMap<(Id, Id, Replacement), bool>>);

impl Verified {
    fn check(&self, link: &Id, writer: &Id, r: &Replacement) -> bool {
        *self
            .0
            .borrow_mut()
            .entry((*link, *writer, r.clone()))
            .or_insert_with(|| r.verifies(link, writer))
    }
}

/// Takes a key replacement, from a header or a relayed notice. False when it
/// is not signed by both keys, or is of this copy's own.
fn take_replacement(
    conn: &Connection,
    me: &Me,
    checked: &Verified,
    copy: &str,
    r: &Replacement,
) -> Result<bool> {
    let mut notice = NoticeRow::of_replacement(copy, r);
    let known = state::notices(conn)?;
    if known.iter().any(|n| n.id == notice.id) {
        return Ok(true);
    }
    let Some(writer) = format::id_bytes(copy) else { return Ok(false) };
    let copies = state::copies(conn)?;
    let (_, pairs) = keys_of(&copies, &known, copy);
    if copy == me.copy || !checked.check(&me.link, &writer, r) {
        return Ok(false);
    }
    if !pairs.contains(&(r.old_sign.to_vec(), r.old_receive.to_vec())) {
        // A copy made since knows only the new keys. Nothing is taken from it.
        return Ok(true);
    }
    notice.received_at = Some(state::now());
    let others: Vec<&NoticeRow> = known.iter().filter(|n| notice.contradicts(n)).collect();
    if !others.is_empty() {
        // A second replacement of the same keys: both wait for an answer, and
        // both are passed on again (041 FR-039).
        for other in others {
            state::set_answer(conn, &other.id, None)?;
        }
    } else if r.reason == format::FIRST_OPENING {
        notice.answer = Some("auto".into());
        sql(conn.execute(
            "UPDATE link_copy SET sign_public = ?2, receive_public = ?3, first_opened_at = ?4
             WHERE copy_id = ?1",
            rusqlite::params![copy, r.new_sign, r.new_receive, notice.at],
        ))?;
    }
    state::add_notice(conn, &notice)?;
    Ok(true)
}

/// Takes one notice another copy passed on, if its signature is by the copy it
/// says did it.
fn take_notice(
    conn: &Connection,
    me: &Me,
    checked: &Verified,
    writer: &str,
    passed: &NoticeRow,
) -> Result<()> {
    if matches!(passed.kind.as_str(), "opened" | "moved") {
        if let Some(r) = passed.replacement() {
            take_replacement(conn, me, checked, &passed.about, &r)?;
        }
        return Ok(());
    }
    let mut notice = NoticeRow { answer: None, ..passed.clone() };
    notice.set_id();
    let known = state::notices(conn)?;
    let copies = state::copies(conn)?;
    let (Some(by), true) = (copies.get(&notice.by), notice.by != me.copy) else { return Ok(()) };
    if known.iter().any(|n| n.id == notice.id) || by.state == CopyState::Removed {
        return Ok(());
    }
    // Another copy passes on only what is signed with the keys in use; a copy's
    // own file also holds what it signed before it moved.
    let signers = if notice.by == writer {
        keys_of(&copies, &known, writer).0
    } else {
        current_signers(&copies, &known, &notice.by)
    };
    let message = notice.message(&me.link);
    if !signers.iter().any(|key| format::verify(key, &message, &notice.signature)) {
        return Ok(());
    }
    notice.received_at = Some(state::now());
    match notice.kind.as_str() {
        "made" => {
            if copies.contains_key(&notice.about) {
                notice.answer = Some("auto".into());
            } else {
                let (Some(sign), Some(receive)) = (&notice.sign_public, &notice.receive_public)
                else {
                    return Ok(());
                };
                if sign.len() != 32
                    || receive.len() != 32
                    || format::id_bytes(&notice.about).is_none()
                {
                    return Ok(());
                }
                state::add_copy(
                    conn,
                    &CopyRow {
                        id: notice.about.clone(),
                        name: notice.name.clone().unwrap_or_default(),
                        made_by: Some(notice.by.clone()),
                        made_at: notice.at.clone(),
                        first_opened_at: None,
                        moved_at: None,
                        sign_public: sign.clone(),
                        receive_public: receive.clone(),
                        installation_id: None,
                        state: CopyState::Linked,
                        confirmed: 0,
                        heard_at: None,
                    },
                )?;
            }
        }
        "removed" => {
            let gone = copies.get(&notice.about).is_some_and(|c| c.state == CopyState::Removed);
            if gone || notice.about == me.copy {
                notice.answer = Some("auto".into());
            }
        }
        "left" if notice.about == notice.by => {
            state::set_state(conn, &notice.about, CopyState::Left)?;
            notice.answer = Some("auto".into());
        }
        _ => return Ok(()),
    }
    state::add_notice(conn, &notice)
}

/// What a verified file says about the copies.
fn take_news(conn: &Connection, me: &Me, checked: &Verified, file: &File) -> Result<()> {
    let writer = &file.found.writer;
    let mut notices = file.payload.notices.clone();
    notices.sort_by_key(|n| match n.kind.as_str() {
        "made" => 0,
        "opened" | "moved" => 1,
        _ => 2,
    });
    for notice in &notices {
        take_notice(conn, me, checked, writer, notice)?;
    }
    // A copy says when it was opened and moved, and where it belongs; names
    // and dates of the others fill what is missing here.
    for theirs in file.payload.copies.values() {
        let own = theirs.id == *writer;
        sql(conn.execute(
            "UPDATE link_copy SET
                 first_opened_at = coalesce(first_opened_at, ?2),
                 moved_at = CASE WHEN ?4 THEN coalesce(?3, moved_at) ELSE coalesce(moved_at, ?3) END,
                 installation_id = CASE WHEN ?4 THEN coalesce(?5, installation_id)
                                        ELSE coalesce(installation_id, ?5) END
             WHERE copy_id = ?1",
            rusqlite::params![
                theirs.id,
                theirs.first_opened_at,
                theirs.moved_at,
                own,
                theirs.installation_id
            ],
        ))?;
    }
    sql(conn.execute(
        "UPDATE link_copy SET heard_at = ?2 WHERE copy_id = ?1",
        rusqlite::params![writer, state::now()],
    ))?;
    Ok(())
}

enum Took {
    /// Settled one way or another: not looked at again.
    Done,
    /// Waits for its writer to be known or its key to arrive.
    Later,
}

/// Keys a supplement gave this copy: by writer, number and file id.
type Supplied = HashMap<(Id, u64, Id), (Key, [u8; 48])>;

struct Reader<'a> {
    conn: &'a Connection,
    me: &'a Me,
    checked: &'a Verified,
    secrets: Vec<Key>,
    publics: Vec<Key>,
    receivers: Vec<Vec<u8>>,
    left_out: bool,
    supplied: Supplied,
    reading: Reading,
}

impl Reader<'_> {
    fn refuse(&mut self, found: &Found, why: RefusalReason) -> Result<Took> {
        self.reading.refused.push((found.name.clone(), why));
        Ok(Took::Done)
    }

    /// Whether the signature is by the writer's keys as they stand here.
    fn signed(&self, found: &Found, others: &[Found]) -> Result<bool> {
        let copies = state::copies(self.conn)?;
        let known = state::notices(self.conn)?;
        let current = current_signers(&copies, &known, &found.writer);
        let by_current = |file: &Found| current.iter().any(|key| file.signed_by(key));
        if by_current(found) {
            return Ok(true);
        }
        // Written before the writer moved: only with a later file that carries
        // that move beside it. A new copy writes nothing with its first keys.
        Ok(known.iter().filter(|n| n.about == found.writer && n.kind == "moved").any(|n| {
            n.old_sign.as_deref().is_some_and(|old| found.signed_by(old))
                && others.iter().any(|later| {
                    later.writer == found.writer
                        && later.number() > found.number()
                        && later
                            .header
                            .replacements
                            .iter()
                            .any(|r| NoticeRow::of_replacement(&found.writer, r).id == n.id)
                        && by_current(later)
                })
        }))
    }

    /// Takes one file as far as it can: its replacements, then its signature,
    /// and only then anything else.
    fn take(&mut self, found: &Found, all: &[Found]) -> Result<Took> {
        let copies = state::copies(self.conn)?;
        let Some(writer) = copies.get(&found.writer) else {
            return self.refuse(found, RefusalReason::Signature);
        };
        if writer.state == CopyState::Removed {
            return self.refuse(found, RefusalReason::Signature);
        }
        for r in &found.header.replacements {
            if !take_replacement(self.conn, self.me, self.checked, &found.writer, r)? {
                return self.refuse(found, RefusalReason::Signature);
            }
        }
        if !self.signed(found, all)? {
            return self.refuse(found, RefusalReason::Signature);
        }
        // Another copy is using this one's name or keys (041 FR-039).
        let never_had = |copy: &Id, key: &Key| {
            *copy == self.me.id && !self.receivers.iter().any(|had| had[..] == key[..])
        };
        self.left_out |= match &found.header.body {
            Body::Changes { recipients, .. } => {
                recipients.iter().any(|r| never_had(&r.copy, &r.key))
            }
            Body::Supplement { recipient, recipient_key, .. } => {
                never_had(recipient, recipient_key)
            }
        };
        if !found.named_truly {
            return self.refuse(found, RefusalReason::Damaged);
        }
        let notices = state::notices(self.conn)?;
        if state::held_copies(&notices, &self.me.copy).contains(&found.writer) {
            let tampering =
                notices.iter().any(|n| n.about == found.writer && state::is_tampering(n, &notices));
            if tampering {
                return self.refuse(found, RefusalReason::Signature);
            }
            return Ok(Took::Later);
        }
        let header = &found.header;
        let link = header.link;
        match &header.body {
            Body::Supplement { recipient, recipient_key, entries } => {
                if *recipient == self.me.id && self.publics.contains(recipient_key) {
                    for e in entries {
                        self.supplied
                            .insert((e.writer, e.number, e.file_id), (e.encapsulated, e.locked));
                    }
                }
                Ok(Took::Done)
            }
            Body::Changes { recipients, .. } => {
                let own = recipients.iter().find(|r| r.copy == self.me.id);
                let locked = own
                    .map(|r| (r.encapsulated, r.locked))
                    .into_iter()
                    .chain(
                        self.supplied.get(&(header.writer, header.number, header.file_id)).copied(),
                    )
                    .find_map(|(encapsulated, locked)| {
                        self.secrets.iter().find_map(|secret| {
                            format::unlock_key(
                                secret,
                                &link,
                                &header.writer,
                                header.number,
                                &header.file_id,
                                &encapsulated,
                                &locked,
                            )
                        })
                    });
                let Some(key) = locked else { return Ok(Took::Later) };
                match open_payload(self.conn, found, &key)? {
                    Ok(payload) => {
                        let file = File { found: found.clone(), payload, key };
                        take_news(self.conn, self.me, self.checked, &file)?;
                        self.reading.files.push(file);
                        Ok(Took::Done)
                    }
                    Err(why) => {
                        if why == RefusalReason::Newer {
                            self.reading.too_new.push(found.clone());
                        }
                        self.refuse(found, why)
                    }
                }
            }
        }
    }
}

/// The receiving keys this copy has or had, as public halves.
fn own_publics(secrets: &[Key]) -> Vec<Key> {
    secrets.iter().filter_map(|s| format::receive_public(s)).collect()
}

/// The signing keys this copy has or had.
fn own_signers(me: &Me, notices: &[NoticeRow]) -> Vec<Vec<u8>> {
    let mut keys = vec![me.sign_public().to_vec()];
    keys.extend(notices.iter().filter(|n| n.about == me.copy).filter_map(|n| n.old_sign.clone()));
    keys
}

/// The receiving keys this copy has or had.
fn own_receivers(me: &Me, secrets: &[Key], notices: &[NoticeRow]) -> Vec<Vec<u8>> {
    let mut keys: Vec<Vec<u8>> = own_publics(secrets).iter().map(|key| key.to_vec()).collect();
    keys.extend(
        notices.iter().filter(|n| n.about == me.copy).filter_map(|n| n.old_receive.clone()),
    );
    keys
}

/// Whether `found` is of a copy this one knows and is signed with a key that
/// copy has had, or one its own header replaces a key it has had with. A header
/// that isn't is not kept: anyone who reaches the folder can plant one.
pub fn vouched(
    me: &Me,
    copies: &BTreeMap<String, CopyRow>,
    notices: &[NoticeRow],
    checked: &Verified,
    found: &Found,
) -> bool {
    if found.writer == me.copy {
        return own_signers(me, notices).iter().any(|key| found.signed_by(key));
    }
    if !copies.contains_key(&found.writer) {
        return false;
    }
    let (mut signers, mut pairs) = keys_of(copies, notices, &found.writer);
    let Some(writer) = format::id_bytes(&found.writer) else { return false };
    // A chain of replacements, each by the key before it, ends at the key it
    // is signed with.
    loop {
        let before = pairs.len();
        for r in &found.header.replacements {
            // The key match first: a verification costs far more.
            if pairs.contains(&(r.old_sign.to_vec(), r.old_receive.to_vec()))
                && checked.check(&found.header.link, &writer, r)
            {
                signers.insert(r.new_sign.to_vec());
                pairs.insert((r.new_sign.to_vec(), r.new_receive.to_vec()));
            }
        }
        if pairs.len() == before {
            break;
        }
    }
    signers.iter().any(|key| found.signed_by(key))
}

/// Reads the folder, keeping what it learns of the copies. The caller decides
/// whether that is kept. A copy a file's notice makes known is the writer of
/// files the scan refused as unknown, so the folder is read again until a read
/// learns none.
pub fn read(conn: &Connection, me: &Me, folder: &Path) -> Result<Reading> {
    loop {
        let before = state::copies(conn)?.len();
        let reading = read_once(conn, me, folder)?;
        if state::copies(conn)?.len() == before {
            return Ok(reading);
        }
    }
}

fn read_once(conn: &Connection, me: &Me, folder: &Path) -> Result<Reading> {
    let secrets = state::receive_secrets(conn, me)?;
    let publics = own_publics(&secrets);
    let notices = state::notices(conn)?;
    let known = state::copies(conn)?;
    let receivers = own_receivers(me, &secrets, &notices);
    let checked = Verified::default();
    let mut reader = Reader {
        conn,
        me,
        checked: &checked,
        secrets,
        publics,
        receivers,
        left_out: false,
        supplied: HashMap::new(),
        reading: Reading::default(),
    };

    let mut all = Vec::new();
    let applied: BTreeMap<String, u64> = state::applied(conn)?
        .into_iter()
        .filter(|(copy, _)| *copy != me.copy)
        .map(|(copy, (number, _))| (copy, number))
        .collect();
    let rules = folder::Rules {
        known: &|writer| writer == me.copy || known.contains_key(writer),
        applied: Some(&applied),
        knowledge: known.len() + notices.len(),
        purpose: folder::Purpose::Reading,
    };
    let scanned = folder::scan_with(folder, &rules, |found| {
        if found.header.link != me.link && found.named_truly {
            return Err(RefusalReason::OtherLink);
        }
        // Another copy is using this one's name or keys (041 FR-039).
        if found.writer == me.copy {
            let left_out = !vouched(me, &known, &notices, &checked, found);
            return Ok(folder::Kept::Remembered { left_out });
        }
        vouched(me, &known, &notices, &checked, found)
            .then_some(folder::Kept::Yes)
            .ok_or(RefusalReason::Signature)
    })?;
    reader.left_out |= scanned.left_out;
    if scanned.over {
        reader.reading.problems.push(Problem::TooMany);
    }
    for scanned in scanned.files {
        match scanned {
            Err(refused) => reader.reading.refused.push(refused),
            Ok(found) => all.push(found),
        }
    }
    // Supplements first: they hold keys the others wait for.
    all.sort_by_key(|f| (!f.is_supplement(), f.writer.clone(), f.number()));
    let mut pending: Vec<usize> = (0..all.len()).collect();
    loop {
        let mut progressed = false;
        let mut later = Vec::new();
        for i in pending {
            match reader.take(&all[i], &all)? {
                Took::Done => progressed = true,
                Took::Later => later.push(i),
            }
        }
        pending = later;
        if !progressed || pending.is_empty() {
            break;
        }
    }
    for i in pending {
        reader.reading.held.push((all[i].name.clone(), WaitReason::Key));
    }
    let mut reading = reader.reading;
    if reader.left_out {
        reading.problems.push(Problem::LeftOut);
    }
    check_numbering(conn, &mut reading)?;
    order(conn, me, &mut reading)?;
    Ok(reading)
}

/// Numbers that went backwards or repeated (041 FR-023).
fn check_numbering(conn: &Connection, reading: &mut Reading) -> Result<()> {
    let applied = state::applied(conn)?;
    let mut wrong = BTreeSet::new();
    for file in &reading.files {
        let header = &file.found.header;
        let Some((position, id)) = applied.get(&file.found.writer) else { continue };
        if header.reissues != 0 {
            continue;
        }
        let known = id != state::NO_FILE_ID;
        if (header.number == *position && known && file.found.file_id() != *id)
            || (header.number > *position && header.previous_number < *position)
            || (header.previous_number == *position
                && *position != 0
                && known
                && format::id_text(&header.previous_id) != *id)
        {
            wrong.insert(file.found.writer.clone());
        }
    }
    reading.problems.extend(wrong.into_iter().map(|copy| Problem::Numbering { copy }));
    Ok(())
}

/// Which files apply now, and in what order: each after its writer's previous
/// one and after what its writer had applied (041 FR-016).
fn order(conn: &Connection, me: &Me, reading: &mut Reading) -> Result<()> {
    let copies = state::copies(conn)?;
    reading.positions =
        state::applied(conn)?.into_iter().map(|(copy, (number, _))| (copy, number)).collect();
    let reissued: BTreeSet<(String, u64)> = reading
        .files
        .iter()
        .filter(|f| f.found.header.reissues != 0)
        .map(|f| (f.found.writer.clone(), f.found.header.reissues))
        .collect();
    let at =
        |positions: &BTreeMap<String, u64>, copy: &str| positions.get(copy).copied().unwrap_or(0);
    let mut waiting: Vec<usize> = (0..reading.files.len())
        .filter(|&i| {
            let found = &reading.files[i].found;
            found.position() > at(&reading.positions, &found.writer)
                // Its re-issue stands in its place.
                && (found.header.reissues != 0
                    || !reissued.contains(&(found.writer.clone(), found.number())))
        })
        .collect();
    waiting.sort_by_key(|&i| {
        let found = &reading.files[i].found;
        (found.modified, found.writer.clone(), found.number())
    });
    loop {
        let next = waiting.iter().position(|&i| {
            let file = &reading.files[i];
            let writer = &file.found.writer;
            file.found.header.previous_number <= at(&reading.positions, writer)
                && file.payload.applied.iter().all(|(copy, number)| {
                    *copy == me.copy
                        || copy == writer
                        || copies.get(copy).is_some_and(|c| c.state == CopyState::Removed)
                        || *number <= at(&reading.positions, copy)
                })
        });
        let Some(next) = next else { break };
        let i = waiting.remove(next);
        let found = &reading.files[i].found;
        let position = at(&reading.positions, &found.writer).max(found.position());
        reading.positions.insert(found.writer.clone(), position);
        reading.ready.push(i);
    }
    for i in waiting {
        reading.held.push((reading.files[i].found.name.clone(), WaitReason::Predecessor));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ed25519_dalek::SigningKey;

    use super::*;
    use crate::services::link::format::Header;

    const LINK: Id = [5; 16];

    fn copy(id: &Id, sign_public: Key) -> (String, CopyRow) {
        let id = format::id_text(id);
        let row = CopyRow {
            id: id.clone(),
            name: String::new(),
            made_by: None,
            made_at: String::new(),
            first_opened_at: None,
            moved_at: None,
            sign_public: sign_public.to_vec(),
            receive_public: vec![9; 32],
            installation_id: None,
            state: CopyState::Linked,
            confirmed: 0,
            heard_at: None,
        };
        (id, row)
    }

    /// A supplement by `writer`, signed with `secret`, as scanned from a folder.
    fn planted(dir: &Path, writer: Id, secret: &Key, replacements: Vec<Replacement>) -> Found {
        let header = Header {
            link: LINK,
            writer,
            file_id: [7; 16],
            number: 1,
            previous_number: 0,
            previous_id: [0; 16],
            reissues: 0,
            replacements,
            body: Body::Supplement { recipient: [8; 16], recipient_key: [9; 32], entries: vec![] },
        };
        let mut bytes = header.encode();
        let signature = format::sign(secret, &bytes);
        bytes.extend(signature);
        let path = dir.join(folder::name(&format::id_text(&writer), 1));
        fs::write(&path, bytes).unwrap();
        let found = folder::scan(dir, |_| Ok(true)).unwrap().pop().unwrap().ok().unwrap();
        fs::remove_file(path).unwrap();
        found
    }

    fn replacement(old: &Key, new: &Key, writer: &Id) -> Replacement {
        replacing((old, [9; 32]), (new, [4; 32]), writer)
    }

    /// A key replacement from a signing key and receiving key to the next pair.
    fn replacing(old: (&Key, Key), new: (&Key, Key), writer: &Id) -> Replacement {
        let mut r = Replacement {
            reason: format::FIRST_OPENING,
            time: 1,
            old_sign: SigningKey::from_bytes(old.0).verifying_key().to_bytes(),
            old_receive: old.1,
            new_sign: SigningKey::from_bytes(new.0).verifying_key().to_bytes(),
            new_receive: new.1,
            old_signature: [0; 64],
            new_signature: [0; 64],
        };
        let message = r.message(&LINK, writer);
        r.old_signature = format::sign(old.0, &message);
        r.new_signature = format::sign(new.0, &message);
        r
    }

    // 041 FR-013, FR-028: a header is kept only of a copy this one knows, signed
    // with a key that copy has had or its own header carries a replacement to.
    // The oracle is who holds which key in this test.
    #[test]
    fn only_a_known_copys_signed_headers_are_kept() {
        let dir = tempfile::TempDir::new().unwrap();
        let (mine, _) = format::new_sign_keys().unwrap();
        let me = Me {
            link: LINK,
            copy: format::id_text(&[1; 16]),
            id: [1; 16],
            sign: mine,
            receive: [2; 32],
        };
        let (theirs, theirs_public) = format::new_sign_keys().unwrap();
        let (stranger, _) = format::new_sign_keys().unwrap();
        let (id, row) = copy(&[6; 16], theirs_public);
        let copies = BTreeMap::from([(id, row)]);
        let keep = |found: &Found| vouched(&me, &copies, &[], &Verified::default(), found);

        assert!(keep(&planted(dir.path(), [6; 16], &theirs, vec![])), "a known copy's own key");
        assert!(!keep(&planted(dir.path(), [6; 16], &stranger, vec![])), "not its key");
        assert!(!keep(&planted(dir.path(), [7; 16], &stranger, vec![])), "a copy nobody knows");
        assert!(!keep(&planted(dir.path(), [1; 16], &stranger, vec![])), "not this copy's key");
        assert!(keep(&planted(dir.path(), [1; 16], &me.sign, vec![])), "this copy's key");

        // A first opening: signed with the new key, which the old one vouches for.
        let (new, _) = format::new_sign_keys().unwrap();
        let replaced = replacement(&theirs, &new, &[6; 16]);
        assert!(keep(&planted(dir.path(), [6; 16], &new, vec![replaced])));
        // The same, by a stranger who has no key of the copy's to replace.
        let forged = replacement(&stranger, &new, &[6; 16]);
        assert!(!keep(&planted(dir.path(), [6; 16], &new, vec![forged])));
    }

    fn verified() -> usize {
        format::VERIFIED.with(std::cell::Cell::get)
    }

    // 041 FR-013: a planted header's replacements are checked cheapest first:
    // ones that don't start from a key the copy has had are never verified.
    // The oracle is the count of verifications: none for a record whose old
    // keys nobody has had. A wrong behavior is verifying before the key test.
    #[test]
    fn replacements_from_unknown_keys_are_not_verified() {
        let dir = tempfile::TempDir::new().unwrap();
        let (mine, _) = format::new_sign_keys().unwrap();
        let me = Me {
            link: LINK,
            copy: format::id_text(&[1; 16]),
            id: [1; 16],
            sign: mine,
            receive: [2; 32],
        };
        let (theirs, theirs_public) = format::new_sign_keys().unwrap();
        let (id, row) = copy(&[6; 16], theirs_public);
        let copies = BTreeMap::from([(id, row)]);
        let (stranger, _) = format::new_sign_keys().unwrap();
        let bogus = replacement(&stranger, &stranger, &[6; 16]);
        let planted = planted(dir.path(), [6; 16], &theirs, vec![bogus; format::REPLACEMENTS_MAX]);
        let before = verified();
        assert!(vouched(&me, &copies, &[], &Verified::default(), &planted));
        assert_eq!(verified(), before, "signed with the copy's own key; none checked");
    }

    // 041 FR-038: each distinct replacement is verified once, however the
    // header orders them and however many reads of it follow. The oracle is the
    // chain's length: 64 records, listed newest first so each pass of a naive
    // loop resolves one more, take 64 verifications and no more.
    #[test]
    fn a_chain_of_replacements_is_verified_once_each() {
        let dir = tempfile::TempDir::new().unwrap();
        let (mine, _) = format::new_sign_keys().unwrap();
        let me = Me {
            link: LINK,
            copy: format::id_text(&[1; 16]),
            id: [1; 16],
            sign: mine,
            receive: [2; 32],
        };
        let (first, first_public) = format::new_sign_keys().unwrap();
        let (id, row) = copy(&[6; 16], first_public);
        let copies = BTreeMap::from([(id, row)]);
        let mut keys = vec![first];
        let mut chain = Vec::new();
        for n in 0..format::REPLACEMENTS_MAX {
            let (next, _) = format::new_sign_keys().unwrap();
            let (old, new) = ([n as u8 + 9; 32], [n as u8 + 10; 32]);
            chain.push(replacing((keys.last().unwrap(), old), (&next, new), &[6; 16]));
            keys.push(next);
        }
        chain.reverse();
        let planted = planted(dir.path(), [6; 16], keys.last().unwrap(), chain);
        let checked = Verified::default();
        let before = verified();
        assert!(vouched(&me, &copies, &[], &checked, &planted), "the chain ends at its signer");
        assert_eq!(verified() - before, format::REPLACEMENTS_MAX);
        assert!(vouched(&me, &copies, &[], &checked, &planted));
        assert_eq!(verified() - before, format::REPLACEMENTS_MAX, "a second look verifies none");
    }

    /// A known copy with its first key, and a header writer's tools for tests.
    fn known() -> (Me, BTreeMap<String, CopyRow>, Key) {
        let (mine, _) = format::new_sign_keys().unwrap();
        let me = Me {
            link: LINK,
            copy: format::id_text(&[1; 16]),
            id: [1; 16],
            sign: mine,
            receive: [2; 32],
        };
        let (first, first_public) = format::new_sign_keys().unwrap();
        let (id, row) = copy(&[6; 16], first_public);
        (me, BTreeMap::from([(id, row)]), first)
    }

    // 041 FR-038: 64 copies of one genuine record cost one verification. A
    // wrong behavior is verifying each copy of it (64).
    #[test]
    fn a_repeated_replacement_is_verified_once() {
        let dir = tempfile::TempDir::new().unwrap();
        let (me, copies, first) = known();
        let (next, _) = format::new_sign_keys().unwrap();
        let genuine = replacing((&first, [9; 32]), (&next, [4; 32]), &[6; 16]);
        let planted = planted(dir.path(), [6; 16], &next, vec![genuine; format::REPLACEMENTS_MAX]);
        let before = verified();
        assert!(vouched(&me, &copies, &[], &Verified::default(), &planted));
        assert_eq!(verified() - before, 1);
    }

    // 041 FR-038: 64 distinct records that start from a known key but are not
    // signed by their new key cost at most 64 verifications, and are not
    // vouched for. The oracle is the cap of 64 records.
    #[test]
    fn distinct_bogus_replacements_cost_at_most_the_cap() {
        let dir = tempfile::TempDir::new().unwrap();
        let (me, copies, first) = known();
        let (stranger, _) = format::new_sign_keys().unwrap();
        let bogus: Vec<Replacement> = (0..format::REPLACEMENTS_MAX)
            .map(|n| Replacement {
                time: n as u64,
                old_signature: [0; 64],
                ..replacing((&first, [9; 32]), (&stranger, [4; 32]), &[6; 16])
            })
            .collect();
        let planted = planted(dir.path(), [6; 16], &stranger, bogus);
        let before = verified();
        assert!(!vouched(&me, &copies, &[], &Verified::default(), &planted));
        assert!(verified() - before <= format::REPLACEMENTS_MAX);
    }
}
