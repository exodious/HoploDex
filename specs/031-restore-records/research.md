# Research: Restore Individual Records from Backups

Decisions, with what was checked in the code on 2026-12-01 and what else was considered. "Owner" decisions are in the spec's Clarifications and are not reopened here.

## §1. Opening a backup, and its passphrase

**Decision.** `open_restore_source` first tries the open database's saved passphrase (`Keyring::load(database_id)`, only when the user chose to save one; owner 3B), and only if that fails with `PASSPHRASE_INCORRECT` asks in `passphrase_dialog::ask` with its retry loop, as `check_backup_typed` does. The passphrase is a `Passphrase` (zeroized on drop), held on the stack of the opening thread, and gone when the connection is keyed. It is never put in the session, never returned to the page, never logged. A wrong try with the saved passphrase is silent: it does not appear as the user's wrong entry (spec FR-003).

**Rationale.** The owner's reasoning stands: the saved passphrase already opens every old file made while it was current, so trying it adds no reach. SQLCipher keeps the derived key inside the connection while it is open; that is unavoidable and ends with the connection (`cipher_memory_security` is on for every connection through `db::connect`, so freed pages are filled with random bytes).

**Contrast with the held check.** `hold_backup_check` keeps the passphrase for the whole-database restore that follows its confirmation. This feature keeps no passphrase: an open source is a connection, not a secret, and going back to a backup needs no passphrase because its connection is still open (owner 4B).

**Alternatives.** Keep passphrases to reopen a source later (rejected by 4B's "the passphrases themselves are never kept"); ask always (the owner chose 3B).

## §2. A backup in an older layout

**Decision.** `source::open` calls `db::check_schema` and `db::upgrade::steps_due` on the keyed read-only connection, as `inspect_backup` does:

- no steps due: the read-only connection *is* the source;
- steps due: copy the backup in chunks (`backups::copy_chunked`, stoppable, with progress) to a new file in `<cache>/restore-sources/`, created exclusively (`scratch::create`, so nothing already there is overwritten, as `prepare_restored_copy` does), open it with the same passphrase (`db::check_copy`), run `db::upgrade::upgrade` on it, set `PRAGMA query_only = ON`, and use that as the source. The copy is a `TempCopy` whose `Drop` calls `secure_delete::secure_delete_file`.
- newer layout: refused (`DATABASE_NEWER_VERSION`), as the whole restore does.

_Amended 2026-12-23: the copy is opened with `db::check_read_copy`, not `db::check_copy`: it leaves out `cipher_integrity_check`, and a lock or a sleep interrupts its check and upgrade (#455; [commands and session](../../docs/architecture/commands-and-session.md))._

The copy is encrypted exactly as the backup is, so no plaintext of the collection is written. Free space the size of the backup is checked first (`services::disk_space`), and the refusal says how much is needed. The copy goes in the app's cache folder, not beside the backup (which may be on a USB drive or a read-only share) or the database.

**Leftovers.** A killed app leaves a copy. `services::backups::sweep_unfinished` already runs at start-up for unfinished backup files; it also clears `<cache>/restore-sources/` (securely, every file in it is ours). Only one copy of the app runs (the `single-instance` surface), so at start-up every file in the folder is ours and is removed.

**Rationale.** The alternative of reading an older layout directly would need a second set of queries per layout, forever. The upgrade runs the app's own steps on a throwaway copy, so the comparison is always against the current layout, and the backup itself is never written, so the upgrade question 009 asks for a whole restore (which backups to keep) does not arise.

**Alternatives.** Per-layout queries (rejected above); decrypting to a plaintext temporary file (rejected: constitution V and the security constraints); upgrading in memory with `:memory:` and `VACUUM INTO` (rejected: SQLCipher's `sqlcipher_export` to memory would hold the whole database as plaintext pages, and a backup can be gigabytes).

## §3. Never writing the backup and never taking a lock away

**Decision.**

- The source connection is `db::connect(path, SQLITE_OPEN_READ_ONLY)` (hardened like every connection), keyed, then `PRAGMA query_only = ON`, the default `locking_mode = NORMAL` (not `configure`'s exclusive mode, which `db::configure` sets for the open database only), `busy_timeout` zero. A read-only connection to a rollback-journal file takes shared locks while it reads and drops them after each statement, so another program can open the backup between our reads and nothing we do blocks it. No journal, WAL or shm file is created beside it (the backups are not in WAL mode: `db::connect` and `configure` never set `journal_mode`, and the default is a rollback journal).
- Before any open, the chosen path is checked against the open database's own file by **file identity** (`FileFingerprint`'s `FileIdentity`: device and inode on Unix, volume serial and file index on Windows), never by opening it, since closing any descriptor on a file drops every POSIX lock the process holds on it, including SQLite's exclusive lock on the open database. `backups::same_path` (canonical paths) runs too, and a path whose identity matches an already-open source is refused as already open. A file in use by another running HoploDex is reported as "in use" (`SQLITE_BUSY` at the first read), as the whole-database restore does.
- The same rule covers the listing: `list_backups` lists by file name and size only.
- The open database's lock is never touched: the source is a separate connection on a separate file.

**Verification.** A test opens the source, runs a comparison, and checks by `stat` that the file's length and modification time are unchanged and by a second connection that the backup can be opened `EXCLUSIVE` while the source is idle; another test tries the open database's own path, a symlink to it and a hard link to it, and then proves the open database still refuses a second exclusive connection (its lock survived).

## §4. Matching, and what crosses the IPC boundary

**Decision.** Records, photos and documents are matched by `uid`, which exists in every table of every layout since 0.1.0 (009 FR-001). The `uid` is never sent to the page ("No IPC output carries it", 009 FR-001), so the page names things by handles Rust understands:

- a current record by its ordinary row id, as every command does;
- a record that exists only in a backup by its row id **in that backup**, which means something only with the source id, and is checked against the source's table before use;
- a difference by a string key: `field:<group>`, `photo:<backup row id>`, `document:<backup row id>`, `main-photo`, `mount`, `coverage`, `mounted-item:<backup row id>` and `policy-record:<backup row id>`. Rust recomputes the comparison inside the apply and refuses a key it did not just produce.

A source id is a counter that only goes up within a session (like `SessionId`), so a stale id from before a lock never reaches a later source.

**Rationale.** It keeps the 009 rule that the page never holds identifiers, and recomputing at apply time means a comparison that went stale (an edit made in another window of the same session, which cannot happen today but must not be assumed) can't write the wrong thing.

## §5. The apply: one transaction, the same rules

**Decision.** `apply::run` runs inside `session.write_open` (so the fingerprint, storage-lost and pending-changes checks apply as for any write) and inside one `mounts::atomically` transaction (the same wrapper the form saves use). Order:

1. recompute the comparison; refuse unknown keys and a missing answer to the insurance question (`VALIDATION_ERROR` naming it);
2. if a policy is to be restored: `create_policy_with_uid` with the backup's values and `uid` (its `check_name_unique` and `check_blanket_overlap` apply), then its documents;
3. a deleted record: `create_firearm` or `create_accessory` with the backup's `uid` (as import passes the row's `record_id`); then set `created_at` to the backup's, copy `disposition_history`, copy chosen photos and documents, set the main photo, then the mounts chosen;
4. a changed record: `update_firearm`/`update_accessory` (or `update_policy`) with the current record's input overlaid with the chosen groups' backup values; then chosen photos and documents, main photo, mounts, coverage;
5. any failure rolls the transaction back; the cancel flag (`OperationGuard::is_canceled`) is checked between attachments, and a canceled apply returns `OPERATION_STOPPED` after the rollback.

**Confirmation.** The command takes `confirmed: bool`; an apply that replaces a current value without it is `CONFIRMATION_REQUIRED` (the pattern `delete_all_backups` uses), and the dialog uses `ConfirmDialog` (destructive: focus on Cancel).

**`created_at` and `updated_at`.** The restored record keeps the backup's `created_at` (spec FR-016); `updated_at` is now, so a restored record counts as saved today. A restored value keeps the backup's own "value updated" and "verified" days (spec decision 6A): the groups pass those dates through `review_dates::value_date_to_store`'s "the day sent" path, which `update_firearm` and `create_firearm` already take.

**Backup due.** The existing triggers mark a backup due on any write (`*_marks_backup_due_*`), so nothing is added (spec FR-020). The restored rows are in the search index through the same triggers.

## §6. Validation: the backup's own values are excused

**Decision.** `validate_firearm_input(input, stored)` excuses an entry-text value (make, model, caliber, cartridge, registration form, registered to, acquisition source) that equals the stored record's. It takes `stored: &[&Firearm]` (one signature change; the existing callers pass one or none) so a restore passes the current record and the backup's: a value is excused if it equals either. Accessories' validator gets the same change. Every other rule (uniqueness, fields that apply to the type, action allowed, registration class, original marks) runs unchanged; the original-marks *warning* (an overridable confirmation, 002 FR-009) is passed `confirmed_warnings: true` because the user confirmed the whole restore and a restore changes no identifying field the user didn't choose; if one is chosen and clashes, it is refused, not warned, since the comparison already shows what is replaced.

**Why not skip validation.** Constitution I and the spec: "a restore MUST save through the same rules".

## §7. Locking: what happens in each case

This is the owner's "be on the watch for issues that come up during locking". Read from `session/lifecycle.rs` and `session/operations.rs`.

| Event | What the code does today | What a restore source does |
|---|---|---|
| **Manual lock, idle lock** (`lock` → `close_normal`) | `session.take(id)` takes the session mutex, so it waits for a running `write` (an apply) to finish; the `OpenDatabase` is then dropped at the end of the close | The apply finishes whole or was never started; then `restore_sources` drops with the `OpenDatabase`: connections close, each `TempCopy` is securely deleted. The frontend gets `session:closing` and drops the dialog and its choices. Unlock opens a new session with no sources. |
| **Screen lock, "lock on screen lock" on** (`screen_locked` → `lock_with_staged`) | Dismisses prompts, drops the held backup check, then locks as above | The same, plus `restore_sources.close_all()` first, so the sources go even before the lock completes |
| **Screen lock, setting off** | The database stays open; the held backup check is dropped (it holds a passphrase) | `restore_sources.close_all()` is called there too: a source holds a decrypted view and a key, the same class of thing. The dialog is told by `restore_sources:closed` and says so, and offers to open them again (spec FR-029). |
| **Sleep, shutdown** (`close_immediate`) | `operations().stop()` first: sets cancel and interrupts the registered connection's statement; the session is taken after it ends; a few seconds' wait, the rest finishes on waking | The open and the apply are registered operations (`OpenRestoreSource`, `RestoreRecords`) with the interrupt handle of the connection that runs the long statement, so they stop; the apply's transaction rolls back (never committed); a copy in progress removes its partial file as it unwinds (`prepare_restored_copy`'s pattern); the sources drop with the `OpenDatabase`. A temporary copy that the few-second wait did not reach is cleared by the next start's sweep (§2). |
| **Close, switch database, restore (whole), take-over** | `OpenDatabase` dropped | Same drop. A whole-database restore replaces the file, so sources opened against the old file are gone with the old session. |
| **A lock while a source is being opened** (the passphrase dialog is up, or the copy is running) | the opening thread is outside the session mutex | The opening thread reads `session.lock_generation()` before the dialog and, as `hold_backup_check` does, installs the source only if no lock, screen lock or sleep came meanwhile and the `SessionId` is unchanged; otherwise it closes the connection, deletes the copy and returns `PASSPHRASE_CANCELED` / `OPERATION_STOPPED`. `session.prompts().dismiss_all()` already closes the native dialog at a screen lock. |
| **A lock during a comparison being built** | reads run under the mutex like any read | The comparison is a read of the source, under the mutex with the session; a lock waits for it (it is bounded by §8) and the result goes nowhere because the session id it carries is gone; the page ignores it by id. |
| **Unlock** | opens a new `SessionId` | There is never a resume: nothing of a restore is persisted, not even in `pending_changes` (the dialog holds no draft, so `Draft` staging is not used). |

_Amended 2026-12-23: a lock or a sleep interrupts an older copy's check and upgrade while it is being opened, and the stopped copy is securely deleted on a tracked thread, not as the open unwinds (#455; [commands and session](../../docs/architecture/commands-and-session.md))._

**Idle clock.** An open comparison is not activity by itself; the user's clicks and key presses reach `note_activity` as everywhere. An open or an apply is a registered operation, which pauses the idle clock (003 research.md §15), so a long open is not cut by idle time but is by a manual or screen lock.

**Tests.** `restore_lock_test.rs` makes the whole table a test: for each row, set up two sources (one with a temporary copy), start the event, and assert no source remains (`restore_sources` empty, the cache folder empty, no connection to the backup, the backup file unchanged); for the apply, interrupt at each attachment and assert the collection equals its state before. Real-app: a manual lock with two backups open in `locking.e2e.ts`.

## §8. Budgets

**Decision.** The list of deleted records is one query on each source table `WHERE uid NOT IN (SELECT uid FROM main.…)`, which cannot cross connections, so it is two passes: read the source's `uid`s and labels (an indexed full scan of narrow columns), read the database's `uid`s into a hash set (the same), and difference them in memory. At 10,000 firearms and 10,000 accessories that is two scans of about 40,000 small rows. A comparison is by `uid`, one row each side, plus the photo and document **rows without their bytes** (`length(original_bytes)` for size, `uid`, name, date): bytes are read only for what is chosen. Thumbnails are fetched one at a time, on request. The apply copies bytes within one transaction, within the per-record limits (50 photos, 50 documents, 1 GiB per record: `attachments::require_room`, `require_size`, `require_total_room`).

**Test.** `restore_budget_test.rs`, release-gated like `performance_test.rs`, at 10,000 + 10,000 records in both the database and the backup, with 1,000 deleted and 1,000 changed: listing under 1 s, a comparison under 1 s, a restore of a record without large attachments under 1 s. Opening, key derivation and any older-layout copy are outside the budget and show progress (spec SC-004).

_Amended 2026-12-02: a photo's name, date and thumbnail follow its original in the row, so the comparison's photo rows read every original after all (1.4-2.8 s for a record of 50 photos of 15 MiB); `0011_photo_list_indexes.sql` makes them read indexes alone ([database](../../docs/architecture/database.md))._

## §9. Logging

Log lines: "restore source opened" with the layout (older or current) and duration; "restore source closed" with why (the close reason enum); "restore applied" with counts of nothing user-visible beyond fixed text; refusals with HoploDex's own codes. No path (`logging::place` only), no record value, no name of a backup, no count of the user's records (`CLAUDE.md`'s logging rule, 013 FR-016). The existing `log_contents_test.rs` and `log_lines_test.rs` are extended with these lines.

## §10. The insurance question

**Decision.** The comparison carries, per restored record or per coverage choice, an `insuranceQuestion` when the backup's policy uid is not in the database and the policy's end date is today or later (owner 12A): `{ policyName, canRestorePolicy, reason? }`. `canRestorePolicy` is false when `check_name_unique` or `check_blanket_overlap` would refuse the policy, with their messages as `reason` (spec FR-023). The apply requires `answer: "withoutPolicy" | "alsoRestorePolicy"` when the question exists, with neither preselected in the dialog (the Restore button is disabled until answered; owner 11A). An ended policy: no question, the record is unscheduled and the comparison says so. A policy present in the database: the coverage choice sets it with the backup's amount. A policy restored along with a record brings its documents and schedules only that record (spec FR-024).

"Active by the dates" is the date of the restore (`review_dates::today()`), compared as text dates like `insurance_status.rs` does.

## §11. Mounts

**Decision.** "Mounted on" is a difference when the backup's host exists in the database (by uid) and differs from the current host. For a deleted record the same applies to its host, and the records that were mounted on it and still exist and are active are offered (owner 14A; spec FR-013); each is a choice, never automatic, applied with `mounts::set_mount` so the loop and depth rules (`would_loop`, `too_deep`) refuse what they refuse today. A disposed record is in no mount (006 FR-014), so restoring a disposed record offers none.

## §12. Photos and documents

**Decision.** Copy rows, not re-add: `photos` (uid, owner, `original_bytes`, `original_filename`, `mime_type`, `thumbnail_bytes`, `sort_order`, `created_at`) and `document_attachments` likewise (including `policy_id` for a policy's), inserted with the backup's `uid`, so the restore is byte for byte (spec SC-001) and a later restore from the same backup sees them as present. Each insert is checked with `require_room`, `require_size` and `require_total_room`; the whole apply is refused saying which limit if one fails. `sort_order` is kept when free, else placed last. The main photo is `thumbnail_photo_id` mapped by photo uid. A photo or document uid already present (it was not removed) is never touched. A restore never deletes one (owner 7A).

## §13. Status and disposition

**Decision.** Status, disposition type, recipient, date and price are one group (spec FR-010). Applying it turning a disposed record active goes through the logic `reverse_disposition` uses (one `disposition_history` row for the disposition it reverses, so the history stays true); turning an active record disposed uses `save_disposed`'s rules (a disposed record is in no mount and its mounted items are handled as `dispose_with_mounted` does). Both are existing functions; the restore calls them rather than writing the columns, so the history and mount invariants hold. A deleted record's `disposition_history` rows are copied whole (it has no uid; copied by owner and position).

## §14. The frontend

**Decision.** One dialog, `RestoreDialog`, with three steps (choose a backup, the list of deleted records or the comparison, the result), built from `Modal`, `ConfirmDialog` and the table classes the other dialogs use. A page button opens it already focused on that record, so the page's journey is: button → choose a backup → comparison. The Database menu's entry opens it at the list. The native passphrase dialog is invoked by the command, as `check_backup` does. The dialog holds the choices in component state only (never in the session, never in `pending_changes`), so closing it, a lock or a switch loses them, by design (spec FR-029). Wording reuses the record page's labels.

## §15. Constitution V

Spec FR-026 is the statement; the owner chose no amendment (15A). Nothing in this feature adds an index of deleted things, a trash or a recently-deleted list. The listing of "deleted since" is computed from a file on every open and kept nowhere.
