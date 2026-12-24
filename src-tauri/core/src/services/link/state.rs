//! What the link tables of an open collection say (041 data-model.md).
//!
//! `link_file` holds three kinds of row, told apart by writer and number:
//! - this copy and `n > 0`: the key of its waiting file `n`;
//! - this copy and `0`: the receiving key it replaced last, to open files
//!   locked to it until every copy has applied a file carrying the new one;
//! - another copy and `n > 0`, with no key: its file `n` carried something,
//!   was applied here and is not yet confirmed to it.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};

use super::format::{self, Id, Key, Replacement};
use super::{CopyState, Result};
use crate::commands::CommandError;
use crate::db::Cached;

pub fn sql<T>(result: rusqlite::Result<T>) -> Result<T> {
    result.map_err(CommandError::from_db)
}

pub fn now() -> String {
    crate::db::now_utc()
}

/// The app's time text as the seconds a file or a signature carries.
pub fn seconds(at: &str) -> u64 {
    at.parse::<Timestamp>().map_or(0, |t| t.as_second().try_into().unwrap_or(0))
}

pub fn time_text(seconds: u64) -> String {
    i64::try_from(seconds)
        .ok()
        .and_then(|s| Timestamp::from_second(s).ok())
        .map_or_else(String::new, |t| t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// This copy: its identity and private keys.
#[derive(Clone)]
pub struct Me {
    pub link: Id,
    pub copy: String,
    pub id: Id,
    pub sign: Key,
    pub receive: Key,
}

impl Me {
    pub fn sign_public(&self) -> Key {
        ed25519_dalek::SigningKey::from_bytes(&self.sign).verifying_key().to_bytes()
    }
}

/// This copy, or `None` when the collection is not linked.
pub fn me(conn: &Connection) -> Result<Option<Me>> {
    let row: Option<(String, String, Key, Key)> = sql(conn
        .cached_row(
            "SELECT link_id, copy_id, sign_secret, receive_secret FROM link_self",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional())?;
    let Some((link, copy, sign, receive)) = row else { return Ok(None) };
    let (Some(link), Some(id)) = (format::id_bytes(&link), format::id_bytes(&copy)) else {
        return Err(super::damaged());
    };
    Ok(Some(Me { link, copy, id, sign, receive }))
}

/// One row of the list of copies.
#[derive(Debug, Clone)]
pub struct CopyRow {
    pub id: String,
    pub name: String,
    pub made_by: Option<String>,
    pub made_at: String,
    pub first_opened_at: Option<String>,
    pub moved_at: Option<String>,
    pub sign_public: Vec<u8>,
    pub receive_public: Vec<u8>,
    pub installation_id: Option<String>,
    pub state: CopyState,
    pub confirmed: u64,
    pub heard_at: Option<String>,
}

fn copy_row(r: &Row<'_>) -> rusqlite::Result<CopyRow> {
    let state: String = r.get("state")?;
    Ok(CopyRow {
        id: r.get("copy_id")?,
        name: r.get("name")?,
        made_by: r.get("made_by")?,
        made_at: r.get("made_at")?,
        first_opened_at: r.get("first_opened_at")?,
        moved_at: r.get("moved_at")?,
        sign_public: r.get("sign_public")?,
        receive_public: r.get("receive_public")?,
        installation_id: r.get("installation_id")?,
        state: match state.as_str() {
            "linked" => CopyState::Linked,
            "left" => CopyState::Left,
            _ => CopyState::Removed,
        },
        confirmed: r.get::<_, Option<i64>>("confirmed_number")?.unwrap_or(0).max(0) as u64,
        heard_at: r.get("heard_at")?,
    })
}

pub fn copies(conn: &Connection) -> Result<BTreeMap<String, CopyRow>> {
    sql(conn
        .prepare_cached("SELECT * FROM link_copy")
        .and_then(|mut stmt| stmt.query_map([], copy_row)?.collect::<rusqlite::Result<Vec<_>>>()))
    .map(|rows| rows.into_iter().map(|c| (c.id.clone(), c)).collect())
}

/// Adds a copy to the list, unless it is there.
pub fn add_copy(conn: &Connection, c: &CopyRow) -> Result<()> {
    sql(conn.cached_execute(
        "INSERT OR IGNORE INTO link_copy (copy_id, name, made_by, made_at, first_opened_at,
             moved_at, sign_public, receive_public, installation_id, state)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'linked')",
        params![
            c.id,
            c.name,
            c.made_by,
            c.made_at,
            c.first_opened_at,
            c.moved_at,
            c.sign_public,
            c.receive_public,
            c.installation_id,
        ],
    ))?;
    Ok(())
}

/// A copy that was removed stays removed, and one that left stays left.
pub fn set_state(conn: &Connection, copy: &str, state: CopyState) -> Result<()> {
    let (state, from) = match state {
        CopyState::Removed => ("removed", "state <> 'removed'"),
        CopyState::Left => ("left", "state = 'linked'"),
        CopyState::Linked => return Ok(()),
    };
    sql(conn.cached_execute(
        &format!("UPDATE link_copy SET state = '{state}' WHERE copy_id = ?1 AND {from}"),
        [copy],
    ))?;
    Ok(())
}

/// One notice: what a copy did, signed by it.
#[derive(Debug, Clone, Default)]
pub struct NoticeRow {
    pub id: String,
    pub kind: String,
    pub about: String,
    pub by: String,
    pub at: String,
    pub name: Option<String>,
    pub old_sign: Option<Vec<u8>>,
    pub old_receive: Option<Vec<u8>>,
    pub sign_public: Option<Vec<u8>>,
    pub receive_public: Option<Vec<u8>>,
    pub old_signature: Option<Vec<u8>>,
    pub signature: Vec<u8>,
    pub received_at: Option<String>,
    pub answer: Option<String>,
}

impl NoticeRow {
    /// The same notice has the same id on every copy, however it arrives.
    pub fn set_id(&mut self) {
        let new = self.sign_public.clone().unwrap_or_default();
        let parts = [
            self.kind.as_bytes(),
            self.about.as_bytes(),
            self.by.as_bytes(),
            &new,
            &self.signature,
        ]
        .concat();
        self.id = format::sha256(&parts)[..16].iter().map(|b| format!("{b:02x}")).collect();
    }

    /// What `by` signs, for a made, removed or left notice.
    pub fn message(&self, link: &Id) -> Vec<u8> {
        let name = self.name.as_deref().unwrap_or_default();
        [
            b"HoploDex link notice v1".as_slice(),
            link,
            self.kind.as_bytes(),
            self.about.as_bytes(),
            self.by.as_bytes(),
            &seconds(&self.at).to_be_bytes(),
            &(name.len() as u64).to_be_bytes(),
            name.as_bytes(),
            self.sign_public.as_deref().unwrap_or_default(),
            self.receive_public.as_deref().unwrap_or_default(),
        ]
        .concat()
    }

    /// The key replacement an opened or moved notice carries.
    pub fn replacement(&self) -> Option<Replacement> {
        let key = |v: &Option<Vec<u8>>| <Key>::try_from(v.as_deref()?).ok();
        let signature = |v: &[u8]| <[u8; 64]>::try_from(v).ok();
        Some(Replacement {
            reason: match self.kind.as_str() {
                "opened" => format::FIRST_OPENING,
                "moved" => format::MOVE,
                _ => return None,
            },
            time: seconds(&self.at),
            old_sign: key(&self.old_sign)?,
            old_receive: key(&self.old_receive)?,
            new_sign: key(&self.sign_public)?,
            new_receive: key(&self.receive_public)?,
            old_signature: signature(self.old_signature.as_deref()?)?,
            new_signature: signature(&self.signature)?,
        })
    }

    /// The notice a key replacement is.
    pub fn of_replacement(copy: &str, r: &Replacement) -> NoticeRow {
        let mut notice = NoticeRow {
            kind: if r.reason == format::MOVE { "moved" } else { "opened" }.to_owned(),
            about: copy.to_owned(),
            by: copy.to_owned(),
            at: time_text(r.time),
            old_sign: Some(r.old_sign.to_vec()),
            old_receive: Some(r.old_receive.to_vec()),
            sign_public: Some(r.new_sign.to_vec()),
            receive_public: Some(r.new_receive.to_vec()),
            old_signature: Some(r.old_signature.to_vec()),
            signature: r.new_signature.to_vec(),
            ..NoticeRow::default()
        };
        notice.set_id();
        notice
    }

    /// Whether this is a second, different replacement of the keys `other`
    /// replaced (041 FR-039).
    pub fn contradicts(&self, other: &NoticeRow) -> bool {
        self.about == other.about
            && self.old_sign.is_some()
            && self.old_sign == other.old_sign
            && (self.sign_public != other.sign_public
                || self.receive_public != other.receive_public)
    }

    /// The number of this copy's file that first passed it on.
    pub fn sent_in(&self) -> Option<u64> {
        self.answer.as_deref()?.split_once(" sent:")?.1.parse().ok()
    }

    /// The answer, without the mark of having been passed on.
    pub fn answered(&self) -> Option<&str> {
        let answer = self.answer.as_deref()?;
        Some(answer.split_once(' ').map_or(answer, |(answer, _)| answer)).filter(|a| !a.is_empty())
    }
}

pub fn notices(conn: &Connection) -> Result<Vec<NoticeRow>> {
    sql(conn.prepare_cached("SELECT * FROM link_notice ORDER BY at, kind, id").and_then(
        |mut stmt| {
            stmt.query_map([], |r| {
                Ok(NoticeRow {
                    id: r.get("id")?,
                    kind: r.get("kind")?,
                    about: r.get("about_copy")?,
                    by: r.get("by_copy")?,
                    at: r.get("at")?,
                    name: r.get("name")?,
                    old_sign: r.get("old_sign_public")?,
                    old_receive: r.get("old_receive_public")?,
                    sign_public: r.get("sign_public")?,
                    receive_public: r.get("receive_public")?,
                    old_signature: r.get("old_signature")?,
                    signature: r.get("signature")?,
                    received_at: r.get("received_at")?,
                    answer: r.get("answer")?,
                })
            })?
            .collect()
        },
    ))
}

/// Keeps a notice, unless it is kept already.
pub fn add_notice(conn: &Connection, n: &NoticeRow) -> Result<()> {
    sql(conn.cached_execute(
        "INSERT OR IGNORE INTO link_notice (id, kind, about_copy, by_copy, at, name,
             old_sign_public, old_receive_public, sign_public, receive_public, old_signature,
             signature, received_at, answer)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
            n.received_at,
            n.answer,
        ],
    ))?;
    Ok(())
}

pub fn set_answer(conn: &Connection, id: &str, answer: Option<&str>) -> Result<()> {
    // The mark of having been passed on stays.
    sql(conn.cached_execute(
        "UPDATE link_notice SET answer = ?2 || CASE WHEN instr(answer, ' ') > 0
             THEN substr(answer, instr(answer, ' ')) ELSE '' END
         WHERE id = ?1",
        params![id, answer],
    ))?;
    Ok(())
}

/// Whether `notice` is one of a pair that contradict each other.
pub fn is_tampering(notice: &NoticeRow, all: &[NoticeRow]) -> bool {
    all.iter().any(|other| notice.contradicts(other))
}

/// Whether this copy has to answer `notice` before it writes or applies.
pub fn needs_answer(notice: &NoticeRow, all: &[NoticeRow], me: &str) -> bool {
    notice.answered().is_none()
        && notice.about != me
        && (is_tampering(notice, all)
            || match notice.kind.as_str() {
                "made" | "removed" => notice.by != me,
                "moved" => true,
                _ => false,
            })
}

/// The copies nothing is locked to or applied from until a question about them
/// is answered (041 FR-036, FR-039).
pub fn held_copies(all: &[NoticeRow], me: &str) -> BTreeSet<String> {
    all.iter()
        .filter(|n| n.kind != "removed" && needs_answer(n, all, me))
        .map(|n| n.about.clone())
        .collect()
}

pub fn unanswered(conn: &Connection, me: &str) -> Result<bool> {
    let all = notices(conn)?;
    Ok(all.iter().any(|n| needs_answer(n, &all, me)))
}

/// The last file applied from each other copy: its number and, when it was not
/// applied through a re-issue or given up, its id.
pub fn applied(conn: &Connection) -> Result<BTreeMap<String, (u64, String)>> {
    sql(conn.prepare_cached("SELECT copy_id, number, file_id FROM link_applied").and_then(
        |mut stmt| {
            stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?.max(0) as u64, r.get(2)?)))
            })?
            .collect()
        },
    ))
}

/// A file id nobody has: the one applied there is not known.
pub const NO_FILE_ID: &str = "00000000000000000000000000000000";

pub fn set_applied(conn: &Connection, copy: &str, number: u64, file_id: &str) -> Result<()> {
    sql(conn.cached_execute(
        "INSERT INTO link_applied (copy_id, number, file_id) VALUES (?1, ?2, ?3)
         ON CONFLICT (copy_id) DO UPDATE SET number = ?2, file_id = ?3 WHERE number <= ?2",
        params![copy, number as i64, file_id],
    ))?;
    Ok(())
}

/// One of this copy's waiting files.
#[derive(Debug, Clone)]
pub struct OwnFile {
    pub number: u64,
    pub file_id: String,
    pub key: Key,
    pub reissues: u64,
}

impl OwnFile {
    /// Its place in the writer's sequence, a re-issue standing in the
    /// original's.
    pub fn position(&self) -> u64 {
        if self.reissues == 0 { self.number } else { self.reissues }
    }
}

pub fn own_files(conn: &Connection, me: &str) -> Result<Vec<OwnFile>> {
    sql(conn
        .prepare_cached(
            "SELECT number, file_id, file_key, reissues FROM link_file
             WHERE writer = :me AND number > 0 ORDER BY number",
        )
        .and_then(|mut stmt| {
            stmt.query_map(named_params! { ":me": me }, |r| {
                Ok(OwnFile {
                    number: r.get::<_, i64>(0)?.max(0) as u64,
                    file_id: r.get(1)?,
                    key: r.get(2)?,
                    reissues: r.get::<_, i64>(3)?.max(0) as u64,
                })
            })?
            .collect()
        }))
}

pub fn keep_file(conn: &Connection, writer: &str, file: &OwnFile) -> Result<()> {
    sql(conn.cached_execute(
        "INSERT OR REPLACE INTO link_file (writer, number, file_id, file_key, reissues)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![writer, file.number as i64, file.file_id, file.key, file.reissues as i64],
    ))?;
    Ok(())
}

/// The receiving secrets this copy can open a file with, current first.
pub fn receive_secrets(conn: &Connection, me: &Me) -> Result<Vec<Key>> {
    let previous: Option<Key> = sql(conn
        .cached_row(
            "SELECT file_key FROM link_file WHERE writer = ?1 AND number = 0",
            [&me.copy],
            |r| r.get(0),
        )
        .optional())?;
    Ok([Some(me.receive), previous].into_iter().flatten().collect())
}

/// The next file number, not yet taken.
pub fn next_number(conn: &Connection) -> Result<u64> {
    let number: i64 = sql(conn.cached_row("SELECT next_number FROM link_self", [], |r| r.get(0)))?;
    Ok(number as u64)
}

/// Takes `number`; it is never given back (041 FR-012).
pub fn take_number(conn: &Connection, number: u64) -> Result<()> {
    sql(conn.cached_execute("UPDATE link_self SET next_number = ?1 + 1", [number as i64]))?;
    Ok(())
}
