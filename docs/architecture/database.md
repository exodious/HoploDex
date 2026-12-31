# The database

_Part of the [architecture docs](../architecture.md)._

`db/mod.rs` creates and opens passphrase-keyed databases (`create_database`,
`open_database`), always from a path the caller passes, and `db/upgrade.rs` is
the one runner for both: it applies `db/migrations/*.sql`, tracked in
`schema_migrations`, which is also the data-layout version (a migration this
build doesn't know means `NewerVersion`), in one transaction with the link check
and foreign keys off around it, and never records the saved version.

Callers take the steps from `build_steps(path)`, never `MIGRATIONS` itself: it
adds the `e2e` build's empty-table step `9000_e2e_upgrade_check` (so the stored
0.1.0 fixture asks the question; `HOPLODEX_E2E_UPGRADE_PHASE_SECONDS` holds each
upgrade phase on screen) and, with `upgrade-test-steps`, a test's registered
steps.

`open_database` returns `Opened`: `Ready(conn)`, or `UpgradeDue { conn,
steps_due, marker_seen }` with the file locked and nothing written, not even the
open marker.

`db::upgrade::testing` (forced failures, test-only steps) exists only with
`upgrade-test-steps`, which `test-kdf` turns on and the release
`performance_test` needs alone, and which Tauri's `custom-protocol` and `e2e`
refuse to compile with. `tauri build` turns on Tauri's `custom-protocol` without
the app's own feature, so the guards in the app's `lib.rs` test tauri-build's
`dev` cfg, which is set only while it is off and only the app's crate has.

A policy's name is unique ignoring A-Z case and surrounding spaces
(`insurance::ops` refuses with `fieldErrors.name`; `idx_insurance_policies_name`
backs it).

Every connection to a database, a backup or a copy is opened by
`db::connect`, as a layer against a damaged one or another version's (a
crafted one is outside the threat model, `docs/attack-surface.md`):
`trusted_schema` off, `SQLITE_DBCONFIG_DEFENSIVE` on, and `SQLITE_LIMIT_LENGTH`
at `db::MAX_VALUE_BYTES`, 31 MiB, just above the largest attachment (a 30 MiB
document), so no value read or made is longer. A list of photos or documents
reads no attachment's content (`PhotoSummary::COLUMNS`, `DocumentInfo::COLUMNS`),
so a longer one stored before the limits still lists, and only opening it, or
an export holding its record, fails (`ATTACHMENT_TOO_LARGE`,
`CommandError::from_attachment_read`). `sqlcipher_export` copies it unchanged,
so a passphrase change still works. A stored thumbnail over 1 MiB
(`MAX_THUMBNAIL_BYTES`), or one that isn't a BLOB, which HoploDex never
writes, reads as empty without being read, and `get_photo_thumbnail`
refuses it (`ATTACHMENT_TOO_LARGE`).

A photo's name, type, sort order, date and thumbnail are stored after its
original, so a statement that reads one from the row reads the whole original
first, about 2 ms a MiB. The photo reads therefore come from indexes alone
(`0011_photo_list_indexes.sql`, checked by `query_plan_test`): the owner indexes
`idx_photos_firearm` and `idx_photos_accessory` hold the sort order, name, type and
date after the owner (the next sort order, the next-oldest photo, the first
photo and the restore comparison), and `idx_photos_summary`, led by the id,
holds everything a summary reads, thumbnail included, about 12 KiB of file a
photo. SQLite keeps the rowid for `WHERE id = ?`, so the photo list, a
photo's summary and the restore thumbnail name it with `INDEXED BY`
(`photos::ops::list_sql`, `summary_by_id_sql`, `restore::ops::RESTORE_THUMBNAIL_SQL`).
A rebuild of `photos` must recreate all three (`testing::PHOTOS_REBUILD` does),
and a new read of a photo's metadata goes through them, not the row.
`connect` also turns on SQLCipher's memory security (`cipher_memory_security`),
which is process-wide and can't be turned off: every block SQLite frees,
decrypted pages and row values included, is filled with random bytes first
(003 FR-020). SQLCipher is built with `OMIT_MEMLOCK` (`LIBSQLITE3_FLAGS` in
`.cargo/config.toml`, which `src-tauri/core/build.rs` refuses to build without), so
it locks nothing in memory, its own key buffers included: locking every block
cost a system call per allocation and missed the performance budgets.

An open, a copy's check and a backup's first look go through
`db::check_schema`, which reads nothing but the schema until it has told
what the file is. A database without the runner's own `schema_migrations`
table (as `upgrade::SCHEMA_MIGRATIONS` makes it) or without `app_state` is not
a HoploDex database; a step this build doesn't know means `NewerVersion`; and
a schema without exactly the tables, views, triggers and indexes the steps it
records make, by type, name and table, against those steps applied to an
empty in-memory database, is damaged. Their SQL text isn't compared: SQLite
writes some of it itself (FTS5's own tables, the text an `ALTER TABLE`
rewrites), so another SQLite version could write it differently, and a
database HoploDex didn't write is out of scope (`docs/attack-surface.md`'s
Threat model). Only then is `app_state` read, and only then is a copy's
`integrity_check` run. The test hooks' build alone also passes
`upgrade::testing::FILLER`, the plain table tests use to make a file bigger.
The set of objects is therefore part of the data layout: a released step's SQL
never changes (`tests/released_migrations_test.rs`), nor does the runner's
own `schema_migrations` table.

A linked copy (041, step `0015_linked_copies`) belongs to one installation:
`open_database` refuses it from any other with `OpenError::LinkedElsewhere`,
before anything is written and with no take-over, and starts recording its
changes after setting the open marker (`services/link/`). A whole-database
restore is refused with `LINK_RESTORE_REFUSED` (`commands/backups.rs`), before
anything is replaced or closed, when the database it would replace or the backup
is linked; restoring records from a backup is not. A backup opened as a
collection of its own is unlinked as it opens,
or in the upgrade's transaction when it needs one. `create_exchange` makes the empty
database inside a changes file, keyed with that file's own random key and
without an open marker.

Step `0018_content_digests` adds `content_digest`, the SHA-256 of each photo's
and document's content, keyed by its `uid` (042 SC-007). SQL can't make a hash,
so it starts empty; linked copies fill it, each copy from its own stored bytes,
and a changes file's stays empty. Triggers drop a hash when its photo or document
is deleted or its bytes change. It is a table of its own because a column after
the bytes would be read through them.

A record's number is never given to a later record (#406, step
`0014_record_numbers`): `firearms`, `accessories`, `insurance_policies` and
`storage_locations` are `INTEGER PRIMARY KEY AUTOINCREMENT`, so a command that
remembers a number across a gap (a batch of photos, one file per step) finds no
record, not a newer one, once the record is deleted. `photos`,
`document_attachments`, `disposition_history` and `mounts` still reuse theirs; no
command holds one of those numbers across a gap.

Each connection gets `db/cipher.rs`'s pinned `CIPHER_SETTINGS`, then foreign
keys, `secure_delete`, `locking_mode = EXCLUSIVE` and
`journal_size_limit = 0`, which empties the journal at each commit, so it keeps
no copy of what was just deleted (#417). A copy that is only read turns
`secure_delete` off ([Commands and the session](commands-and-session.md)).

A database is in `auto_vacuum = INCREMENTAL` mode: set before its first table
when it is created, and by one in-place `VACUUM`
(`services::rebuild::switch_in_place`) when an older one upgrades, after the
backup and before the steps, or when a restore upgrades an older backup. A
delete then returns only the pages it freed
(`db::reclaim_freed_space`, `PRAGMA incremental_vacuum` stepped to the end)
rather than rebuilding the file. That can leave old copies of rows in the
unused space of pages SQLite rearranged, which `secure_delete` doesn't reach,
so a delete trigger on each table of things a user enters sets
`app_state.rebuild_due` (`0012_incremental_reclaim`; a new such table needs
one), and the next close or lock rewrites the file
([Commands and the session](commands-and-session.md)).

Four trigram full-text indexes serve the searches: firearms', accessories' and
document names' (`0002_fts5`; `0007_acquisition_type` makes the first two again
with the acquisition values) and insurance policies' (`0005_policy_search`),
each kept in step by triggers; `commands/search_terms.rs` quotes what is typed
for all of them. `db::reclaim_deleted_record` merges them after a record is
deleted (a delete cascades through a mount, so either record's words may be in
either of the first two, and a record's documents go with it), and every policy
delete calls it too. The firearms' and accessories' update triggers fire only
for the columns they list (`AFTER UPDATE OF`, since `0006_review_dates`; the
current ones are `0007_acquisition_type`'s), so a step that indexes another column, or recreates one of them, must list every column its
body reads, or an edit leaves the record's earlier text in the index
(`tests/review_dates_test.rs`,
`the_search_triggers_still_fire_for_every_column_they_index`).

`document_attachments` holds each document to exactly one owner, a firearm, an
accessory or an insurance policy (`firearm_id`, `accessory_id`, `policy_id`,
each `ON DELETE CASCADE`, and a `CHECK` that one is set). The policy column came
in `0004_policy_documents`, the first step after 0.1.0 and the first to rebuild
a table the way `db/migrations/README.md` shows. A row stores a document's name,
type and date after its bytes, so reading them from the row reads the whole file
first. Each owner's index therefore holds them (`idx_document_attachments_*` on
the owner, `original_filename`, `mime_type`, `created_at`; `0005_policy_search`
and `0009_document_indexes`), and the short searches, `list_documents` and the
restore comparison read the index alone (`tests/query_plan_test.rs`). A query
that needs another of the table's columns must widen the index in a new step.

`app_state.last_saved_version` records the build (`APP_VERSION` in the core's `lib.rs`,
kept equal to `tauri.conf.json` and `package.json` by
`tests/app_version_test.rs`) that last saved the file: `record_saved_version()`
runs at creation, after a write that changed rows (even one that then returns an
error, as an import stopped after a batch has committed) and in `write_pending`, never
on open, close, backup or passphrase change; pending changes name it so the
dialog can say another version kept them.

Never change a cipher setting: every existing file becomes unreadable
(`tests/portability_test.rs`).

The Rust tests run with `--features test-kdf`, which lowers only `kdf_iter` and
only in a debug, non-shipped build (`cipher::test_kdf`); never enable it
anywhere a real file is made.

Read an open database's bytes only through `db/raw_file.rs` (SQLite's own file
handle), never `std::fs`: closing any other descriptor on the file drops the
process's POSIX lock on it.

**Restore sources (031).** A backup is read for a restore through a second
connection that is `SQLITE_OPEN_READ_ONLY` and `query_only`, in SQLite's normal
locking mode, so it neither writes the file nor holds it against another program.
The open database's own file is refused by its identity (`stat`, never an open),
since closing any other descriptor on it would drop its POSIX lock. There is no
schema change: every table and `uid` it reads exists since 0.1.0. Importing from
another database (032) opens any HoploDex file the same way, as an `other` source.
