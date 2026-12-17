-- 432: linked copies of a collection (041 data-model.md). Every collection gets
-- these tables and they stay empty unless it is linked. No trigger here writes
-- to them: recording is switched on with temporary triggers each time a linked
-- collection is opened (services/link/record.rs). Identifiers are 32 lowercase
-- hex digits, keys 32 bytes, signatures 64, times as the app's other times.

-- One row per changed thing still on its way to another copy. No values, names
-- or content. `number` is the writer's file that first carried it, NULL until
-- sent; `ref` is the chosen photo's uid, for `mainPhoto` inside a changes file.
CREATE TABLE link_change (
    kind TEXT NOT NULL,
    uid TEXT NOT NULL,
    field_group TEXT NOT NULL,
    copy_id TEXT NOT NULL,
    number INTEGER,
    ref TEXT,
    PRIMARY KEY (kind, uid, field_group)
) WITHOUT ROWID;

-- The last file applied from each other copy.
CREATE TABLE link_applied (
    copy_id TEXT PRIMARY KEY,
    number INTEGER NOT NULL,
    file_id TEXT NOT NULL
);

-- The list of copies, this one included.
CREATE TABLE link_copy (
    copy_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    made_by TEXT,
    made_at TEXT NOT NULL,
    first_opened_at TEXT,
    moved_at TEXT,
    sign_public BLOB NOT NULL CHECK (length(sign_public) = 32),
    receive_public BLOB NOT NULL CHECK (length(receive_public) = 32),
    installation_id TEXT,
    state TEXT NOT NULL CHECK (state IN ('linked', 'left', 'removed')),
    confirmed_number INTEGER,
    heard_at TEXT
);

-- Notices, this copy's own and those received, with its answer to each.
CREATE TABLE link_notice (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('made', 'opened', 'moved', 'removed', 'left')),
    about_copy TEXT NOT NULL,
    by_copy TEXT NOT NULL,
    at TEXT NOT NULL,
    name TEXT,
    old_sign_public BLOB,
    old_receive_public BLOB,
    sign_public BLOB,
    receive_public BLOB,
    old_signature BLOB,
    signature BLOB NOT NULL,
    received_at TEXT,
    answer TEXT
);

-- The writer's collection fingerprint; only inside a changes file.
CREATE TABLE link_fingerprint (
    sha256 BLOB NOT NULL
);

-- This copy's identity and private keys; one row when linked. Private keys
-- never leave: the table is empty inside a changes file.
CREATE TABLE link_self (
    link_id TEXT NOT NULL,
    copy_id TEXT NOT NULL,
    sign_secret BLOB NOT NULL CHECK (length(sign_secret) = 32),
    receive_secret BLOB NOT NULL CHECK (length(receive_secret) = 32),
    next_number INTEGER NOT NULL,
    last_number INTEGER NOT NULL,
    last_file_id TEXT
);

-- The keys of this copy's waiting files (services/link/state.rs says what its
-- two other kinds of row hold); empty inside a changes file.
CREATE TABLE link_file (
    writer TEXT NOT NULL,
    number INTEGER NOT NULL,
    file_id TEXT NOT NULL,
    file_key BLOB NOT NULL,
    reissues INTEGER NOT NULL,
    PRIMARY KEY (writer, number)
);
