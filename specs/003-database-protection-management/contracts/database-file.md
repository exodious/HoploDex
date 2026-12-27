# Contract: The HoploDex Database File

This is the format promise behind FR-002, FR-011 and SC-001: a database file
plus its passphrase opens on every supported operating system, with nothing
else needed. Any change to a rule marked **(format)** makes files unreadable
by earlier builds, or makes earlier files unreadable. Once the application is
released, such a change needs a new data-layout version and a migration.
Until then it follows CLAUDE.md's "schema edited in place" rule.

_Amended by [spec 009](../../009-upgrade-readiness/contracts/database-file.md): from the 0.1.0 tag on, a layout change is a new step appended to `db/migrations/`, run as an in-place upgrade in one transaction after the user agrees and a backup is made; a released step never changes (009 FR-009 to FR-015, FR-021)._

## The file

- One file, `<name>.hoplodex`. No sidecar files. SQLite's rollback journal
  `<name>.hoplodex-journal` exists only during a write, and is replayed by
  the next open if a crash leaves it behind.
- **(format)** An SQLCipher 4 database. The whole file is encrypted except
  the 16-byte salt at offset 0.
- **(format)** The key is the passphrase, NFC-normalized, applied with
  `PRAGMA key`. Every connection and every attached schema sets, before its
  first read:

  ```sql
  PRAGMA cipher_page_size = 4096;
  PRAGMA kdf_iter = 1000000;
  PRAGMA cipher_kdf_algorithm = PBKDF2_HMAC_SHA512;
  PRAGMA cipher_hmac_algorithm = HMAC_SHA512;
  PRAGMA cipher_plaintext_header_size = 0;
  ```

  These are defined once (`db::cipher::CIPHER_SETTINGS`).
  `tests/portability_test.rs` opens a committed fixture made with them, and
  fails if any of them changes.

  _Amended 2026-11-04: the key is applied through SQLCipher's C API, `sqlite3_key_v2` (`db::cipher::key`), not `PRAGMA key`, so the passphrase never becomes SQL text (FR-007); the key it derives, and so the format, is unchanged._
- Every connection also sets `PRAGMA foreign_keys = ON`,
  `PRAGMA secure_delete = ON` (001, constitution V) and
  `PRAGMA locking_mode = EXCLUSIVE` (research §2). These are behavior
  settings, not format.

  _Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): also `PRAGMA journal_size_limit = 0`, and the file is in `auto_vacuum = INCREMENTAL` mode ([the database](../../../docs/architecture/database.md))._

  _Amended 2026-12-23: a copy that is only read has `secure_delete` off (#455; [commands and session](../../../docs/architecture/commands-and-session.md))._
- **(format)** The data-layout version is the set of names in
  `schema_migrations`. A file naming a migration the running build does not
  know is refused, and not modified (FR-014). `PRAGMA user_version` is not
  used, because `sqlcipher_export` does not copy it (research §2).

## What is inside, and what travels

| Travels in the file | Table | Counts as a change (FR-025) |
|---|---|---|
| Collection: firearms, photos, documents, disposition history, policies, types | 001/002 tables | yes |
| Backup settings, lock settings | `collection_settings` | yes |
| Identity, open marker, backup record, dismissed note, backup stamp | `app_state` | no |
| Pending changes | `pending_changes` | no |
| Data-layout version | `schema_migrations` | no |

_Amended by [spec 043](../../043-lock-per-computer/data-model.md): `collection_settings` no longer holds lock settings; they are this computer's, in `machine.json`._

Columns and constraints: [data-model.md](../data-model.md).

Nothing about a database is kept on a computer except what FR-013 lists
there: the recent entry and a saved passphrase. Neither is needed to open the
file (SC-002).

## Open marker protocol (FR-032)

1. At open, after the passphrase is accepted and before anything is written:
   `open_machine_id` is empty, or equals this machine's id → go on;
   otherwise refuse with the machine name and time, unless the user takes over.
2. The open sets the marker to this machine's id, its display name and the
   current UTC time.
3. At every normal close, the marker is cleared in the same transaction as
   the final backup-record write. At sleep and OS shutdown it is cleared only
   as part of the pending-changes write, if there is one (research §14, §16).
4. A copy made as a backup has the marker cleared.

## Backup files

- Same format as the database, protected by the passphrase current when the
  backup was made (FR-023).
- Name: `<database name> <YYYY-MM-DD HHMMSS> <first 8 hex digits of database_id>.hoplodex`
- `app_state.backup_made_at` and `backup_of_name` set, marker cleared,
  `pending_changes` empty.
- Default folder: `HoploDex backups`, next to the database. The folder is stored
  as `default` in `collection_settings.backup_location`, so it resolves on
  every computer.
- While being written: `<final name>.partial`.

_Amended by [spec 009](../../009-upgrade-readiness/contracts/database-file.md#backup-files-amends-backup-files): a backup made before an upgrade is named `<name> <YYYY-MM-DD HHMMSS> <id8> before <version>.hoplodex` and its stamp also sets `backup_before_upgrade_to` (009 FR-013)._

_Amended 2026-11-23: a custom `backup_location` is used only on a computer that recorded the user choosing it for this database; elsewhere backups go to the default folder (code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder)._

## Replacing the file (passphrase change, restore)

_Amended 2026-12-10: the rewrite after a delete (#417) replaces the file this way too. Behind a link all three replace the link's target, so the link stays (#420), both cases below are looked for beside the target as well, and the new file keeps the old one's own permissions, its access list included._

Temporary names in the database's folder: `.<file>.new` (the verified copy)
and `.<file>.old` (the previous content, until securely deleted). A reader
that finds the database path missing and `.<file>.new` present completes the
replacement. One that finds only `.<file>.old` renames it back. Both cases
are handled at the next open of that path (research §4).

_Amended 2026-10-09 ([#63](https://github.com/exodious/HoploDex/issues/63)): these files are created exclusively and acted on only when they are plain files of ours (one name, not a link, on Unix owned by the user); anything else at those names is left alone and fails the operation. The tidying of a leftover `.new` or `.old` waits until the passphrase has opened the database. See research §4._

_Amended 2026-12-26: a stopped passphrase change's half-made copy is moved to a third name, `.<file>.stopped`, while it is overwritten; one left there is tidied like a leftover `.new` ([commands and the session](../../../docs/architecture/commands-and-session.md#a-lock-during-a-passphrase-change-or-a-new-linked-copy))._
