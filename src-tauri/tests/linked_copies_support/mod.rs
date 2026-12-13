//! What the linked-copies tests share: a copy of a collection on its own
//! "computer", exchanging changes files through a folder, comparing what two
//! copies hold, and reading a changes file byte by byte as 041 Changes file
//! layout says. Real encrypted databases and real files; nothing is mocked.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hoplodex_lib::db;
use hoplodex_lib::services::link::{self, Answer, Change, Choice, Comparison, Status};
use hoplodex_lib::services::machine_settings::MachineIdentity;
use hpke::{
    Deserializable, Kem, OpModeR, aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256,
};
use rusqlite::Connection;
use rusqlite::types::Value;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::support;

/// The tables migration 0015 adds (041 Changes file layout).
pub const LINK_TABLES: [&str; 7] = [
    "link_applied",
    "link_change",
    "link_copy",
    "link_file",
    "link_fingerprint",
    "link_notice",
    "link_self",
];

/// Computer `n`, with a name that must never be found anywhere (041 FR-005).
pub fn computer(n: u8) -> MachineIdentity {
    MachineIdentity {
        id: char::from(b'0' + n).to_string().repeat(32),
        display_name: format!("Marigold computer {n}"),
    }
}

/// The folder two copies exchange changes files through.
pub struct Folder(TempDir);

impl Folder {
    pub fn new() -> Self {
        Self(TempDir::new().unwrap())
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    pub fn files(&self) -> BTreeSet<String> {
        fs::read_dir(self.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.path().join(name)
    }

    pub fn bytes(&self) -> BTreeMap<String, Vec<u8>> {
        self.files()
            .into_iter()
            .map(|name| (name.clone(), fs::read(self.file(&name)).unwrap()))
            .collect()
    }
}

/// One copy of a collection, in its own directory, on its own computer.
pub struct Node {
    pub dir: TempDir,
    pub path: PathBuf,
    pub machine: MachineIdentity,
    conn: Option<Connection>,
}

impl Node {
    /// A new, unlinked collection on computer `n`.
    pub fn new(n: u8) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("Mine.hoplodex");
        let machine = computer(n);
        let conn = db::create_database(&path, &support::passphrase(), &machine).unwrap();
        support::answer_photo_storage(&conn);
        Self { dir, path, machine, conn: Some(conn) }
    }

    /// A closed database file at a new place, to be opened on computer `n`.
    pub fn file_at(path_of: &Path, n: u8) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("Mine.hoplodex");
        fs::copy(path_of, &path).unwrap();
        Self { dir, path, machine: computer(n), conn: None }
    }

    pub fn conn(&self) -> &Connection {
        self.conn.as_ref().expect("the copy is open")
    }

    pub fn open(&mut self) -> &Connection {
        let conn = db::open_database(&self.path, &support::passphrase(), &self.machine, false)
            .expect("the copy opens on its computer")
            .expect_ready();
        self.conn = Some(conn);
        self.conn()
    }

    /// Drops the connection as a stopped process would, leaving the open marker.
    pub fn abandon(&mut self) {
        self.conn = None;
    }

    pub fn close(&mut self) {
        if let Some(conn) = self.conn.take() {
            db::clear_open_marker(&conn).unwrap();
        }
    }

    /// Makes a linked copy of this one (041 FR-002), not yet opened.
    pub fn make_unopened(
        &self,
        folder: &Folder,
        this_name: &str,
        name: &str,
    ) -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("Mine.hoplodex");
        link::make_copy(
            self.conn(),
            &self.machine,
            &support::passphrase(),
            &path,
            folder.path(),
            this_name,
            name,
        )
        .expect("a linked copy is made");
        (dir, path)
    }

    /// [`Node::make_unopened`], then opened for the first time on computer `n`.
    pub fn make_copy(&self, folder: &Folder, n: u8, name: &str) -> Node {
        let (dir, path) = self.make_unopened(
            folder,
            &format!("copy {}", self.machine.id.chars().next().unwrap()),
            name,
        );
        let mut node = Node { dir, path, machine: computer(n), conn: None };
        node.open();
        node
    }

    /// This copy's identity, as `link_self` holds it.
    pub fn id(&self) -> String {
        text(self.conn(), "SELECT copy_id FROM link_self")
    }

    pub fn sign_secret(&self) -> Vec<u8> {
        blob(self.conn(), "SELECT sign_secret FROM link_self")
    }

    pub fn receive_secret(&self) -> Vec<u8> {
        blob(self.conn(), "SELECT receive_secret FROM link_self")
    }

    pub fn run(&self, sql: &str) {
        self.conn().execute_batch(sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

pub fn text(conn: &Connection, sql: &str) -> String {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or_else(|e| panic!("{sql}: {e}"))
}

pub fn blob(conn: &Connection, sql: &str) -> Vec<u8> {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or_else(|e| panic!("{sql}: {e}"))
}

pub fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap_or_else(|e| panic!("{table}: {e}"))
}

// --- Exchanging ---------------------------------------------------------------

/// Writes what `node` has to say and returns the new files' names.
pub fn write(node: &Node, folder: &Folder) -> Vec<String> {
    link::write(node.conn(), folder.path())
        .expect("writing")
        .into_iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

pub fn compare(node: &Node, folder: &Folder) -> Comparison {
    link::compare(node.conn(), folder.path()).expect("comparing")
}

pub fn change<'a>(comparison: &'a Comparison, uid: &str, group: &str) -> Option<&'a Change> {
    comparison.changes.iter().find(|c| c.uid == uid && c.field_group == group)
}

/// Every listed conflict answered with `choice`; clean changes are taken.
pub fn choose_conflicts(comparison: &Comparison, choice: Choice) -> BTreeMap<String, Choice> {
    comparison
        .changes
        .iter()
        .filter(|c| c.status == Status::Conflict)
        .map(|c| (c.key.clone(), choice))
        .collect()
}

pub fn apply(node: &Node, folder: &Folder, choices: &BTreeMap<String, Choice>) {
    link::apply(node.conn(), folder.path(), choices).expect("applying");
}

/// Accepts every notice that waits for an answer.
pub fn accept_all(node: &Node, folder: &Folder) {
    for notice in link::notices(node.conn()).unwrap() {
        if notice.needs_answer {
            link::answer(node.conn(), folder.path(), &notice.id, Answer::Accept)
                .expect("accepting");
        }
    }
}

/// One turn of a copy: read, accept, apply what needs no choice, write.
pub fn take_turn(node: &Node, folder: &Folder) -> Vec<String> {
    compare(node, folder);
    accept_all(node, folder);
    let comparison = compare(node, folder);
    assert!(
        comparison.changes.iter().all(|c| c.status == Status::Change),
        "an unexpected conflict: {:?}",
        comparison.changes
    );
    apply(node, folder, &BTreeMap::new());
    write(node, folder)
}

/// Turns until nothing is written any more.
pub fn settle(nodes: &[&Node], folder: &Folder) {
    for _ in 0..10 {
        let mut wrote = false;
        for node in nodes {
            wrote |= !take_turn(node, folder).is_empty();
        }
        if !wrote {
            return;
        }
    }
    panic!("the copies never stopped writing: {:?}", folder.files());
}

// --- What a copy holds --------------------------------------------------------

/// Everything the copies must agree on, by hidden identifier: row numbers,
/// photo order and created and updated times are not part of it.
pub fn snapshot(conn: &Connection) -> BTreeMap<String, String> {
    let uid_of = |table: &str, id: &Value| -> String {
        match id {
            Value::Integer(id) => text(conn, &format!("SELECT uid FROM {table} WHERE id = {id}")),
            _ => String::new(),
        }
    };
    let mut held = BTreeMap::new();
    for table in ["firearms", "accessories", "insurance_policies", "storage_locations"] {
        let mut stmt = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let mut values = BTreeMap::new();
            for (i, column) in columns.iter().enumerate() {
                let value: Value = row.get(i).unwrap();
                let value = match column.as_str() {
                    "id" | "created_at" | "updated_at" => continue,
                    "thumbnail_photo_id" => uid_of("photos", &value),
                    "insurance_policy_id" => uid_of("insurance_policies", &value),
                    "storage_location_id" => uid_of("storage_locations", &value),
                    _ => format!("{value:?}"),
                };
                values.insert(column.clone(), value);
            }
            let uid: String = row.get("uid").unwrap();
            held.insert(format!("{table} {uid}"), format!("{values:?}"));
        }
    }
    let mut add = |sql: &str| {
        let mut stmt = conn.prepare(sql).unwrap();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let key: String = row.get(0).unwrap();
            let value: Value = row.get(1).unwrap();
            let value = match value {
                Value::Blob(bytes) => format!("{:x}", Sha256::digest(&bytes)),
                other => format!("{other:?}"),
            };
            let entry: &mut String = held.entry(key).or_default();
            entry.push_str(&value);
            entry.push(';');
        }
    };
    const OWNER: &str = "coalesce((SELECT uid FROM firearms WHERE id = t.firearm_id), \
                         (SELECT uid FROM accessories WHERE id = t.accessory_id)";
    add(&format!("SELECT 'photo ' || t.uid, {OWNER}) FROM photos t ORDER BY 1"));
    add("SELECT 'photo ' || uid, original_bytes FROM photos ORDER BY 1");
    add(&format!(
        "SELECT 'document ' || t.uid, {OWNER}, (SELECT uid FROM insurance_policies WHERE id = t.policy_id)) \
         || ' ' || t.original_filename FROM document_attachments t ORDER BY 1"
    ));
    add("SELECT 'document ' || uid, file_bytes FROM document_attachments ORDER BY 1");
    add("SELECT 'mount ' || coalesce((SELECT uid FROM firearms WHERE id = item_firearm_id), \
         (SELECT uid FROM accessories WHERE id = item_accessory_id)), \
         coalesce((SELECT uid FROM firearms WHERE id = host_firearm_id), \
         (SELECT uid FROM accessories WHERE id = host_accessory_id)) FROM mounts ORDER BY 1");
    add(&format!(
        "SELECT 'history ' || {OWNER}), t.disposition_type || t.disposition_recipient || \
         t.disposition_date || coalesce(t.disposition_price, '') || t.reversed_at \
         FROM disposition_history t ORDER BY 1, 2"
    ));
    add("SELECT 'covers ' || p.uid, l.uid FROM insurance_policy_storage_locations s \
         JOIN insurance_policies p ON p.id = s.policy_id \
         JOIN storage_locations l ON l.id = s.storage_location_id ORDER BY 1, 2");
    held
}

pub fn assert_same(a: &Node, b: &Node) {
    assert_eq!(snapshot(a.conn()), snapshot(b.conn()), "the two copies differ");
}

/// Every text and blob of every table, for finding what must not be there.
pub fn all_bytes(conn: &Connection) -> Vec<u8> {
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_list WHERE schema = 'main' AND type IN ('table', 'shadow') AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut bytes = Vec::new();
    for table in tables {
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
        let columns = stmt.column_count();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            for i in 0..columns {
                match row.get::<_, Value>(i).unwrap() {
                    Value::Text(t) => bytes.extend(t.into_bytes()),
                    Value::Blob(b) => bytes.extend(b),
                    _ => {}
                }
                bytes.push(0);
            }
        }
    }
    bytes
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

/// A handle that outlives a deletion, to see what was left in the file.
pub struct Witness(fs::File, PathBuf);

impl Witness {
    pub fn on(path: PathBuf) -> Self {
        Self(fs::File::open(&path).unwrap(), path)
    }

    pub fn assert_wiped(mut self) {
        assert!(!self.1.exists(), "{} is still there", self.1.display());
        let mut bytes = Vec::new();
        self.0.seek(SeekFrom::Start(0)).unwrap();
        self.0.read_to_end(&mut bytes).unwrap();
        assert!(bytes.iter().all(|b| *b == 0), "{} was not overwritten", self.1.display());
    }
}

// --- 041 Changes file layout ----------------------------------------------------

pub const PREAMBLE: usize = 14;
pub const LINK_AT: usize = 15;
pub const WRITER_AT: usize = 31;
pub const REPLACEMENTS_AT: usize = 103;
/// In the first replacement entry, from the start of the file.
pub const OLD_SIGNATURE_AT: usize = 244;
pub const NEW_SIGNATURE_AT: usize = 308;

#[derive(Debug, Clone)]
pub struct Replacement {
    pub reason: u8,
    pub old_sign: [u8; 32],
    pub old_receive: [u8; 32],
    pub new_sign: [u8; 32],
    pub new_receive: [u8; 32],
    /// What both signatures cover, after the context, link and writer.
    pub signed: Vec<u8>,
    pub old_signature: [u8; 64],
    pub new_signature: [u8; 64],
}

#[derive(Debug, Clone)]
pub struct Locked {
    pub writer: [u8; 16],
    pub number: u64,
    pub file_id: [u8; 16],
    pub recipient: [u8; 16],
    pub recipient_key: [u8; 32],
    pub encapsulated: [u8; 32],
    pub ciphertext: [u8; 48],
}

/// A changes file or key supplement, read field by field.
#[derive(Debug)]
pub struct File {
    pub bytes: Vec<u8>,
    pub kind: u8,
    pub link: [u8; 16],
    pub writer: [u8; 16],
    pub file_id: [u8; 16],
    pub number: u64,
    pub previous_number: u64,
    pub previous_id: [u8; 16],
    pub reissues: u64,
    pub replacements: Vec<Replacement>,
    /// For a changes file, one per recipient; for a supplement, one per file.
    pub locked: Vec<Locked>,
    /// Where the writer's signature starts.
    pub signed_len: usize,
    pub database: Vec<u8>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let out = self.bytes[self.at..self.at + N].try_into().unwrap();
        self.at += N;
        out
    }

    fn u8(&mut self) -> u8 {
        u8::from_be_bytes(self.take())
    }

    fn u32(&mut self) -> u32 {
        u32::from_be_bytes(self.take())
    }

    fn u64(&mut self) -> u64 {
        u64::from_be_bytes(self.take())
    }
}

impl File {
    pub fn read(path: &Path) -> Self {
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"HOPLOCHG", "magic");
        assert_eq!(u16::from_be_bytes([bytes[8], bytes[9]]), 1, "format version");
        let header_len = u32::from_be_bytes(bytes[10..14].try_into().unwrap()) as usize;
        let mut r = Reader { bytes: &bytes, at: PREAMBLE };
        let kind = r.u8();
        let link = r.take();
        let writer: [u8; 16] = r.take();
        let file_id = r.take();
        let number = r.u64();
        let previous_number = r.u64();
        let previous_id = r.take();
        let reissues = r.u64();
        let replacements = (0..r.u32())
            .map(|_| {
                let start = r.at;
                let reason = r.u8();
                let _time = r.u64();
                let old_sign = r.take();
                let old_receive = r.take();
                let new_sign = r.take();
                let new_receive = r.take();
                let signed = r.bytes[start..r.at].to_vec();
                Replacement {
                    reason,
                    old_sign,
                    old_receive,
                    new_sign,
                    new_receive,
                    signed,
                    old_signature: r.take(),
                    new_signature: r.take(),
                }
            })
            .collect();
        let mut database_len = 0;
        let mut database_hash = [0; 32];
        let locked = match kind {
            0 => {
                database_len = r.u64() as usize;
                database_hash = r.take();
                (0..r.u32())
                    .map(|_| Locked {
                        writer,
                        number,
                        file_id,
                        recipient: r.take(),
                        recipient_key: r.take(),
                        encapsulated: r.take(),
                        ciphertext: r.take(),
                    })
                    .collect()
            }
            1 => {
                let recipient = r.take();
                let recipient_key = r.take();
                (0..r.u32())
                    .map(|_| Locked {
                        writer: r.take(),
                        number: r.u64(),
                        file_id: r.take(),
                        recipient,
                        recipient_key,
                        encapsulated: r.take(),
                        ciphertext: r.take(),
                    })
                    .collect()
            }
            other => panic!("kind {other}"),
        };
        let signed_len = PREAMBLE + header_len;
        assert_eq!(r.at, signed_len, "the header's counts fill it exactly");
        let database = bytes[signed_len + 64..].to_vec();
        assert_eq!(database.len(), database_len, "the database is exactly what follows");
        if kind == 0 {
            assert_eq!(<[u8; 32]>::from(Sha256::digest(&database)), database_hash);
        }
        Self {
            kind,
            link,
            writer,
            file_id,
            number,
            previous_number,
            previous_id,
            reissues,
            replacements,
            locked,
            signed_len,
            database,
            bytes,
        }
    }

    pub fn signature_verifies(&self, public: &[u8]) -> bool {
        let key = VerifyingKey::from_bytes(public.try_into().unwrap()).unwrap();
        let signature = Signature::from_bytes(
            &self.bytes[self.signed_len..self.signed_len + 64].try_into().unwrap(),
        );
        key.verify_strict(&self.bytes[..self.signed_len], &signature).is_ok()
    }

    /// Both signatures of a key replacement.
    pub fn replacement_verifies(&self, r: &Replacement) -> bool {
        let message =
            [b"HoploDex key replacement v1".as_slice(), &self.link, &self.writer, &r.signed]
                .concat();
        let verifies = |public: &[u8; 32], signature: &[u8; 64]| {
            VerifyingKey::from_bytes(public)
                .unwrap()
                .verify_strict(&message, &Signature::from_bytes(signature))
                .is_ok()
        };
        verifies(&r.old_sign, &r.old_signature) && verifies(&r.new_sign, &r.new_signature)
    }

    /// The 32-byte database key that `entry` locks, opened with `secret`.
    pub fn unlock(&self, entry: &Locked, secret: &[u8]) -> Option<Vec<u8>> {
        let secret = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(secret).unwrap();
        let encapsulated =
            <X25519HkdfSha256 as Kem>::EncappedKey::from_bytes(&entry.encapsulated).unwrap();
        let info = [
            b"HoploDex file key v1".as_slice(),
            &self.link,
            &entry.writer,
            &entry.number.to_be_bytes(),
            &entry.file_id,
        ]
        .concat();
        hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
            &OpModeR::Base,
            &secret,
            &encapsulated,
            &info,
            &entry.ciphertext,
            b"",
        )
        .ok()
    }

    /// The database key, if `node` is among the recipients.
    pub fn key_for(&self, node: &Node) -> Option<Vec<u8>> {
        let id = node.id();
        let secret = node.receive_secret();
        self.locked.iter().find(|l| hex(&l.recipient) == id).and_then(|l| self.unlock(l, &secret))
    }

    /// The database, opened with `key` as SQLCipher's raw key.
    pub fn database(&self, key: &[u8]) -> Payload {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("payload.hoplodex");
        fs::write(&path, &self.database).unwrap();
        let passphrase = format!("x'{}'", hex(key));
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "key", &passphrase).unwrap();
        db::cipher::apply_cipher_settings(&conn, "main").unwrap();
        conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get::<_, i64>(0))
            .expect("the file key opens the database");
        Payload { conn, path, passphrase, _dir: dir }
    }

    /// The file's database, as `node` reads it.
    pub fn read_by(&self, node: &Node) -> Payload {
        self.database(&self.key_for(node).expect("this copy is a recipient"))
    }
}

pub struct Payload {
    pub conn: Connection,
    pub path: PathBuf,
    pub passphrase: String,
    _dir: TempDir,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The 16 bytes an identifier's 32 hex characters stand for.
pub fn id_bytes(id: &str) -> [u8; 16] {
    u128::from_str_radix(id, 16).unwrap().to_be_bytes()
}

/// Signs a doctored file's preamble and header again with `secret`.
pub fn resign(bytes: &mut [u8], secret: &[u8]) {
    let signed = PREAMBLE + u32::from_be_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let key = SigningKey::from_bytes(secret.try_into().unwrap());
    let signature = key.sign(&bytes[..signed]).to_bytes();
    bytes[signed..signed + 64].copy_from_slice(&signature);
}

/// Whether `name` is a finished name (041 FR-012).
pub fn is_finished_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".hoplodex-changes") else { return false };
    let Some((copy, number)) = stem.split_once('-') else { return false };
    copy.len() == 32
        && copy.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !number.is_empty()
        && !number.starts_with('0')
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// The number in a finished name.
pub fn number_of(name: &str) -> u64 {
    name.strip_suffix(".hoplodex-changes").unwrap().split_once('-').unwrap().1.parse().unwrap()
}
