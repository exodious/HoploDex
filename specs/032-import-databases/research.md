# Research: Import Records from Other HoploDex Databases

Decisions, with what was checked in the code on 2026-12-02 and what else was considered. The owner's decisions are in the spec's Clarifications and are not reopened here. Items once marked **pending** waited for the owner's answer on the selection screen (`data/hoplodex-031-import-databases/decisions-2.md`); they are answered (see the spec's Clarifications), and what was built follows those answers.

## §1. The source: 031's, with an origin

**Decision.** `RestoreSource` and `RestoreSources` are used as they are. `Candidate::open` takes the id check as a parameter: `Origin::Backup { database_id }` keeps 031's refusal (`RESTORE_NOT_THIS_DATABASE`), `Origin::Other` skips it and accepts any HoploDex database, including a backup or copy of the open one (owner Q7, 7A). `Candidate::check` is unchanged: it refuses the open database's own file by `FileId` identity, which holds for any origin. `RestoreSourceInfo` gains `origin` and `name` (the file name without its extension, as `RecentEntry.name`), so a dialog can say "Dad's collection". One pool of five holds both kinds; a sixth closes the least recently used and is never refused (owner Q8; 031 FR-006).

**Rationale.** The spec's FR-002 to FR-005 are 031's behaviour with a different origin; 031's plan said so ("What #31 would add"). The database-level checks (`check_schema`, `steps_due`, `query_only`, the temporary upgraded copy) do not depend on whose file it is.

**Alternatives.** A second pool for other databases (rejected: the owner counts them in the five, and two pools double the lock and sweep code). A new source type (rejected: nothing differs once open).

## §2. The other database's passphrase

**Decision.** The saved passphrase is `Keyring::load(<the other database's id>)`, where the id comes from the recent entry for that file path (`RecentEntry.database_id`, with `passphrase_saved`). 031 used the open database's id; here it is the recent entry's. A file with no recent entry, or an entry with no saved passphrase, goes straight to the native dialog (`passphrase_dialog::ask`, the same retry loop, the message naming the file's name). A saved passphrase that does not open the file falls through to the dialog without showing as the user's wrong entry (031's `open_chosen` already does this). Nothing keeps a passphrase: an open source is a connection.

**Rationale.** Owner Q6 (6A). The saved passphrase is stored per database id and only opens that database's file; a file replaced at a recent path simply fails the attempt and asks.

**Alternatives.** Always ask (rejected, Q6). Try the open database's saved passphrase first (rejected: it opens a database only when they share one).

## §3. Choosing the file

**Decision.** The Import dialog already holds the page's recent list (`list_databases` returns `RecentDatabase` rows with path, name, last opened, `passphraseSaved`; the open one is left out by the page). `open_import_source(databasePath)` accepts a path that is in `machine.recent()` or one `choose_import_database_file` picked. The chooser is `Pick::DatabaseFile` with a new `PickKind::ImportDatabase` held under the session (as `PickKind::BackupFile` is), taken once by `take_pick_at`, put back if the open fails. Every path then goes through `session.reach().check(path, Need::ReadFile)`, as a backup's does.

**Rationale.** No command takes a path from the page that the backend did not list or the user did not pick (FR-001); the recent list is the backend's own, and the pick is the OS chooser in Rust.

**Alternatives.** Reuse `choose_database_file` (rejected: it is unscoped and its pick is held for opening a database, not a source).

## §4. Listing and searching the other database

**Decision.** One scoped command, `list_import_records(sourceId, query, kind, hideHere, limit)`, runs in the backend against the source connection:

- `kind` is one of firearms, accessories, policies (the page's "Show" switch). The search is a case-insensitive substring over make, model and serial number (policies: name), with `LIKE` wildcards escaped; a firearm also matches when one of the items mounted on it does, and is then shown with its items.
- Per-kind totals for the switch come from three `count(*)`s that ignore the query, so the counts are stable while typing.
- Each returned row is matched against the open database now (§5), so the row says new here or already here, naming the record; "Hide records already here" removes the matched rows from the result, so it needs the matching for every row that passes the query. That is two indexed lookups per row (`uid`, then the identity index `idx_firearms_identity_key`, 008 research.md §19), about 20,000 at the most.
- Mounted items are returned under their host (their own rows are not listed on their own), photos and documents counts come from `count(*)` on the attachments' owner columns, and no bytes are read.
- The reply is the first `limit` rows by name, plus `total` (the rows the query and filter matched). `limit` is a required parameter the page sends (200, the owner's answer P1, as Add to location draws) and the backend does not default or cap. The owner chose "Select all shown" over the drawn rows (1A), so the apply takes ids, not a query (§6).

**Rationale.** FR-009 and SC-003: the page never holds 20,000 rows, the search is a scan of one table's text columns (about 20,000 rows is tens of milliseconds), and the matching is the same code the apply uses, so the list and the save agree.

**Alternatives.** Send every row to the page and search there, as Add to location does (rejected: its rows are already in the page's store because it is this database; here they would be 20,000 rows crossing the boundary and held in the page). A full-text index on the source (rejected: the source is read-only and may be an upgraded temporary copy; the scan is cheap enough, and a test at 10,000 + 10,000 holds it to the budget).

## §5. Matching, and the three choices

**Decision.** `services/import_db/matching.rs` finds the record here for a source record: `import_matching::find_by_record_id` first (among its own kind; a uid held by a record of another kind makes the row unimportable with that reason), then, for a firearm with a serial number, `import_matching::find_match` (`FIND_MATCH_SQL`: lower(trim) make, model, serial, the year-of-manufacture exception), and, for a policy, `trim(name) = trim(:name) COLLATE NOCASE` (`POLICY_LOOKUP_SQL` in `commands/import_export.rs`, used as it is, so it keeps using `idx_insurance_policies_name`). An accessory matches by uid only (the spreadsheet import has no accessory identity key beyond that; 006). A firearm with no serial number matches by identifier only.

The three choices map onto the restore's mechanism:

| Choice | What it is | How it runs |
|---|---|---|
| Keep existing | a matching record left unticked (owner, P3) | nothing |
| New (no match) | bring the record in | `compare` in `Mode::Deleted` shape for a backup id, then `apply::bring_back` with the source's `uid` kept (006 FR-022's rule) |
| Replace existing | the matching record takes the source's values, as the owner's 3A says: all fields, and the photos and documents the record lacks, none removed | `compare` with an explicit pair (`record_id` and `backup_id` both given, today an error), then every field-group, photo and document difference chosen; the record's mount, its scheduled policy (coverage) and its main photo are not among them, so Replace leaves where it is mounted and how it is insured as they are; the record keeps its identifier here |
| Add as new | a second record | as New, but with a fresh `uid` (`create_firearm(..., None)`), refused where 001 FR-032 forbids a duplicate; the row says so ahead of time and the page does not offer it |

`compare` and `apply` gain parameters, not copies: an explicit pair, a flag for a fresh uid, and the words (the notes say "the other database", not "the backup"). A test checks they never read a file path (031's plan promised it).

**Rationale.** One comparison and one apply for restore and import: a record's fields, photos, documents, mount, coverage and history can only be written one way. The match rules are the spreadsheet import's, as the owner chose (Q3, 3A).

**Alternatives.** A parallel import writer (rejected by the brief: "don't build a parallel mechanism"). Per-field choices (3B, not chosen).

## §6. Applying a batch

**Decision.** `apply_import(sourceId, choices, answers, confirmed)` runs in one `mounts::atomically` transaction (the one `apply` uses), as the operation `ImportRecords` (new `OperationKind`), stoppable between records (`cancel()` is checked as `apply::run` does), so a lock or sleep stops it with nothing saved (031 FR-029; spec FR-016). Within it:

1. Policies are brought in first (a chosen policy, then any a record's answer asks for), then firearms, then accessories, so a host exists before its items and a policy before the records scheduled on it.
2. A per-run map from the source's `uid` to the id here replaces `id_by_uid(conn, kind, uid)` where `apply::run` resolves a mount host, a mounted item or a covering policy. Without it a record added with a fresh uid could not be found by its source uid. It is a small struct passed down; the single-record restore passes an empty one and behaves as before.
3. A mounted item whose host is neither in the batch nor here (found by uid, or by the serial match) is brought in unmounted, and `check_import` lists it so the window says so (spec FR-012).
4. A firearm's nickname that is already used here arrives without one and the result says so, since a many-record import cannot stop to ask (the restore's single-record prompt, 031 `answers.nickname`, does not apply). This is an addition to the spec (edge case, below).
5. Two chosen records that clash with each other (the same make, model, serial) are caught by the save rules as the second one is saved: the batch is refused whole, naming the first (spec edge case). Counts of photos, documents and bytes use `require_room`, `require_size`, `require_total_room` as `copy_photo` does, so a record over a limit is refused naming which (spec edge case, FR-019).
6. Entry text is snapped to the spellings in use here by the save rules and the changes are returned in `notes` (spec FR-013), as the spreadsheet import reports them; values newer rules refuse are excused when unchanged (031 research.md §6).

`check_import(sourceId, choices)` runs the same planning without writing, and returns what the page shows before it asks: the policy questions (one per policy, 031's `InsuranceQuestion`), the records Replace existing would change (for the confirmation), what arrives unmounted, what a choice refuses (a clash, a duplicate, a limit) and the notes. `apply_import` recomputes it, refuses an unanswered policy question (`VALIDATION_ERROR`) and `confirmed: false` when anything is replaced (`CONFIRMATION_REQUIRED`).

**Rationale.** All-or-nothing in one transaction is spec FR-014 and SC-004; reusing `apply::run` keeps the save rules in one place.

**Alternatives.** One transaction per record (rejected: a half import, and "all or nothing" is the spec). Ids sent from the page for the matched record (rejected: the backend recomputes the match, so a record changed between listing and import is caught, not trusted).

## §7. Locking and lifetime

**Decision.** Nothing new beyond the apply's operation. Sources live in `OpenDatabase::restore_sources` and so close, with any temporary copy, on every path that drops the open database: lock, idle lock, screen lock, close, switch, take-over, sleep, shutdown (031 research.md §7; `lifecycle::{lock, screen_locked, will_sleep, close_immediate}`). `open_import_source` is registered as `OpenRestoreSource` and records `lock_generation` as `open_chosen` does, including the recheck right after `begin` (the first commit on this branch, `891088c3`). `close_restore_sources` and the event `restore_sources:closed` are reused. The Import dialog calls `close_restore_sources` when it closes.

**Verification.** `import_db_lock_test.rs` repeats 031's `restore_lock_test.rs` cases with an other-database source: each of the eight paths leaves no source and no temporary file; a lock landing during the apply leaves nothing saved.

## §8. Performance

**Decision.** The budgets are tests: `import_db_budget_test.rs` (release-gated like `restore_budget_test.rs`) with 10,000 firearms and 10,000 accessories in both databases: listing and a search within 1 s (SC-003), one record's copy under 1 s, and `hideHere` over all rows within the same second. The temporary upgraded copy shows progress as 031 does.

## §9. Logging

**Decision.** Fixed text, durations and `logging::place` shapes only: "opening an import source", "import saved", counts are not logged (013 FR-016: no count of a user's records). Nothing of the other database's name or path beyond its shape; no passphrase; no SQLite message (`logging::db_error`).

## §10. Storage locations (spec 029, pull request 320)

**Decision.** Not built here. `bring_back` is shared, so when pull request 320's rule (029 FR-016: the location here with the source's location uid, otherwise none) is in `bring_back`, a copied record gets it with no change of ours; a test asserts it only if 320 has merged. If this feature lands second, merge main (never rebase published commits) and run `restore_locations_test.rs`-style cases through the import; if it lands first, 320 carries the rule to the import and the Assumptions bullet is amended there. At pull request time check `gh pr view 320 --json state`.

_Amended 2026-12-03: 320 merged, and the owner chose to match a location by uid, then by name, for an import only (`Plan.by_name`), so it is built here: see spec.md FR-021 and the Clarifications, and [models-and-services.md](../../docs/architecture/models-and-services.md)._

## §11. What is not built

Move (owner Q2, 2A): no writable source, no exclusive lock on the other file, no delete or `reclaim_deleted_record` of the other database, no destructive confirmation. The source stays read-only by type (`query_only` is on the connection), and `FR-015` is tested by the file's bytes and modification time. "Select all matching", a mounted item listed on its own and a select on every already-here row were options the owner did not choose (P1 B, P2 B, P3 B) and are not built.

## §12. What this added to the spec

One edge case, added to the spec: a nickname already used here arrives empty and is reported (§6.4). No owner decision is needed to build it; it follows from "all or nothing, without stopping to ask" and 031's rule that a nickname is unique.
