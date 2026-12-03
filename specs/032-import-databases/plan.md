# Implementation Plan: Import Records from Other HoploDex Databases

**Branch**: `fm/hoplodex-031-import-databases` | **Date**: 2026-12-02 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/032-import-databases/spec.md`

## Summary

An import opens another HoploDex database as the **read-only second source** that spec 031 built, lists and searches its firearms, accessories and policies against the open collection, and copies the chosen ones in through the same comparison, apply and save rules as a restore, in one transaction. Nothing is added to the schema, and nothing is ever written to the other file (the owner chose copy only: Move is out, Clarifications Q2).

Everything 031 built is reused rather than rebuilt ([research.md](research.md)):

1. **Source** (`services/restore/source.rs`, `mod.rs`): `Candidate::open` takes its id check as a parameter (`Origin::Backup` keeps 031's refusal, `Origin::Other` accepts any HoploDex database). The pool of five, the older-layout temporary copy, the sweep and the lock behaviour are unchanged. [§1, §7]
2. **Passphrase** (`commands/restore.rs`'s `open_chosen`, `passphrase_dialog`): the saved passphrase is tried from the *other* database's id (the recent entry's), then the native dialog. [§2]
3. **Listing and matching** (new `services/import_db/`): a backend search over the source, and matching by `uid` then make, model and serial number then policy name, using `import_matching` and `POLICY_LOOKUP_SQL` as the spreadsheet import does. [§4, §5]
4. **Apply** (`services/restore/compare.rs`, `apply.rs`): the comparison gains an explicit pair and the apply a fresh-uid flag and an id map, so a batch of new, replaced and added-as-new records, with their mounts and policies, runs in one transaction through `create_firearm`, `update_firearm`, `create_policy_with_uid`, `mounts::save_form_mount` and the attachment limits. [§5, §6]
5. **Dialog** (`src/features/import-export/`): the Import dialog's source choice (Q1, 1B), the list of databases this computer has opened, then the selection screen and the policies step. The selection screen follows the owner's answers ([contracts/ui.md](contracts/ui.md)).

Five new commands, all scoped ([contracts/tauri-commands.md](contracts/tauri-commands.md)). The decisions the owner made are in the spec's Clarifications; this plan builds exactly those.

### The selection screen's answers (owner, 2026-12-02)

**P1** at most 200 rows drawn, as Add to location draws (the list command still takes a required `limit` from the page, which sends 200 from one constant; the backend has no default and no cap of its own). **P2** a mounted item only under its firearm. **P3** an unticked already-here record is Keep existing, and ticking it asks Replace existing or Add as new; the question label is plain ("This record is already here. Replace it, or add it as a new record?"), and "Hide records already here" and "Select all shown" are list controls, not checkboxes (the `hd-bulk` bar and a `SegmentedControl`, existing patterns).

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18
**Primary Dependencies**: none added (rusqlite with SQLCipher, already linked)
**Storage**: the open database only. No schema change, so no migration step, no `released.txt` change and no human-seed column (the seed's "Shared collection" still gains a firearm scheduled on a policy "Main collection" lacks, for the screenshot walk's policies step). The other database is read, never written; an older-layout one is read through 031's temporary encrypted copy in the app's cache folder, securely deleted at close and at the next start ([research.md §1](research.md))
**Testing**: Rust integration tests against real SQLCipher databases made by the app's own code (`src-tauri/tests/import_*.rs`, with `restore_*.rs` kept green), Vitest for the dialog, WebdriverIO E2E for the journey, the passphrase cases and locking
**Target Platform**: Linux, macOS, Windows (the tests run on all three: Linux in the dev container, macOS and Windows on the VMs)
**Project Type**: desktop app (Tauri 2)
**Performance Goals**: constitution IV and the spec's SC-003: the list and a search within 1 s of opening, one record's copy within 1 s, at 10,000 firearms and 10,000 accessories in both databases
**Constraints**: the other file is never written, its lock never taken from anything, and the open database's own file refused by identity; a passphrase is never kept ([research.md §1, §2](research.md)); no limit of the feature's own (Q8), the row count drawn being the owner's call
**Scale/Scope**: 10,000 firearms and 10,000 accessories (constitution IV); up to five sources open at once, backups and other databases together

## Constitution Check

*GATE: passes before research, and again after design.*

- **I. Code quality**: no new dependency; the comparison, apply, matching and save rules are reused with small parameter additions, not copied. New code sits in `services/import_db/` and one command file. Pass.
- **II. Testing**: every acceptance scenario has a test at the cheapest level in the Test Levels table, against real persistence (databases made by the app's own code; a hand-built file only for refusal cases). Tests are written first and fail first. The first commit on this branch, the lock fix, carries its own regression test. Pass.
- **III. UI consistency**: built from the shared components, reusing Add to location's list pattern as the owner asked; labels, roles and keyboard follow the One Enter rule; the new screens join `e2e/screenshots/screens.e2e.ts`. The change to the Import dialog is carried to its siblings where a pattern is shared (Export, Blank spreadsheet keep their layout). Pass.
- **IV. Performance**: the search is a scan of one table's text columns and the matching is indexed (`uid`, `idx_firearms_identity_key`, `idx_insurance_policies_name`); no bytes are read until chosen; the apply is one transaction. The budget is a test ([research.md §8](research.md)). Pass.
- **V. User Privacy**: **no amendment**. Copy never deletes from the other database (Move is out), so the principle's "deleting must actually remove data" is not touched. Importing writes a new copy of the other database's content into this database; the only other copy outside either database is 031's temporary encrypted upgraded copy, deleted securely. No analytics, no network. Pass.
- **Security & data handling**: encryption at rest unchanged; the other database's passphrase is typed only in the native dialog, tried from its own saved passphrase first, wiped when the source is open, never logged or kept; logs hold no values or names ([research.md §9](research.md)). Pass.
- **Development workflow gates**: the pull request carries before and after screenshots, a security note, a performance note against the budgets, and updates `docs/attack-surface.md`. It is a UI and persistence change, so it is not exempt.

**Attack surface** (`docs/attack-surface.md`): changed. The list is updated in this feature's pull request:

- **`ipc-commands`**: five new commands, all scoped (none in `UNSCOPED_COMMANDS`), named in **Code** with `src-tauri/src/commands/import_database.rs`; the **Ask** gains: "does every import command act only in the session the request names, and does a lock, close or switch leave no source, list, check or apply behind?". **Since**: 032.
- **`database-files`**: a source may now be *any* HoploDex database file, not only a backup of the open one, opened read-only as a second connection while the database is open. **Code** gains `src-tauri/src/services/import_db/**`. **Ask** gains: the other file is never written, locked or journaled (its bytes and modification time are checked); the open database's own file is refused by file identity before any open; a malformed, foreign or newer file is refused without harming the open database. **Accepted**: unchanged, a crafted database stays out of the threat model (owner, 2026-11-23); a damaged or older one is in scope and tested.
- **`paths`**: one more file read from a path the web view cannot name: `choose_import_database_file` picks through the OS chooser in Rust (`PickKind::ImportDatabase`), and the recent list is the backend's own. **Ask**: no command takes a database path from the page except one in the recent list or one picked.
- **`key-passphrase`**: the other database's saved passphrase is read from the keyring by its database id to try the file, never returned to the page, never logged. **Ask**: no import command returns, stores or keeps a passphrase; the native dialog's retry loop is the only place one is typed.
- **`plaintext-lifetime`**: open sources hold a decrypted view of another file, so they end with the session as 031's do. **Ask**: after each of lock, idle lock, screen lock, close, switch, take-over, sleep and shutdown no source, copy, list or check remains.
- **`logging`**: the new log lines hold fixed text and `logging::place` shapes only.

## Test Levels

Every scenario is tested; each is placed at the cheapest level that shows it. The Rust tests use databases made by the app's own code in throwaway folders (`docs/development/test-isolation.md`): a second database with records, photos, documents, mounts, policies and an older-layout one.

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 Copy records from another database | From the toolbar's Import: choose "Another HoploDex database", pick a listed one, tick records, import, see them with their photos, in `export-import.e2e.ts` | a wrong passphrase asks again and the right one opens it: one test in `export-import.e2e.ts` (its queue answers the native dialog); **locking**: with the selection screen open a manual lock then unlock leaves no source and no window, in `locking.e2e.ts` (real app only) | US1-1 → `import_db_sources_test.rs` (open, listing, saved passphrase by the recent entry, no entry asks, a copy of this database accepted, the open file refused, damaged, foreign, newer, in use, older layout); US1-2, US1-3 → `import_db_apply_test.rs` (every field, photo, document and history byte for byte, the other file's bytes and modification time unchanged); US1-4 → `import_db_sources_test.rs` (the saved passphrase opens a listed database without asking, through `mock-keyring`) and Vitest (`ImportDialog.test.tsx`, a refused file shows its message on the dialog); US1-5 → `import_db_apply_test.rs` (a refusal changes nothing, names the clash); US1-6 → `import_db_list_test.rs` (search, counts, `hideHere`, `limit` as given, ticks are the page's) and Vitest (`ImportSelection.test.tsx`) |
| US2 Records that are already here | none beyond US1's journey | none | US2-1, US2-2 → `import_db_list_test.rs` (by identifier, by serial, the year exception, no serial, disposed matches, kind isolation); US2-3, US2-4 → `import_db_apply_test.rs` (Replace adds missing photos and documents and removes none, keeps the record's identifier; Add as new makes a fresh identifier and is refused where 001 FR-032 forbids it); US2-5 → `import_db_apply_test.rs` (Keep existing changes nothing) |
| US3 Policies and mounts | none beyond US1's | none | US3-1 to US3-3 → `import_db_policy_test.rs` (both answers, an ended policy, a matching policy here with the other amount, a policy copied on its own, a name in use, an unscheduled-coverage overlap); US3-4 → `import_db_policy_test.rs` (mounts resolved in a batch, host here or copied or neither, an item unticked, the id map for a fresh uid) |

**Edge cases** (spec): a lock or sleep during a list, a check or an apply, `import_db_lock_test.rs`; the open database's own file, `import_db_sources_test.rs`; a backup or copy of this database, `import_db_sources_test.rs`; a limit passed (50 photos, 50 documents, 1 GiB), a clash between two chosen records, a nickname used here, a spelling snapped (004 FR-026), and a value newer rules refuse, `import_db_apply_test.rs`.

**Security and the lock, in Rust where the property is enforced; E2E where the real app is needed:**

- The other file's bytes and modification time are unchanged after every operation, including a failed apply, and the file can still be opened exclusively by another process during and after (`import_db_sources_test.rs`; spec SC-002).
- The open database's own file, a symlink or second name to it, is refused before it is opened, and the open database's lock survives.
- Malformed input fails cleanly: a truncated file, a non-database file, an empty file, a newer-layout database: refused with the reason, the open database unaffected, a following normal save working.
- A path that is neither in the recent list nor picked is `NOT_FOUND`; a pick is taken once and put back after a refused open.
- A lock landing after the apply's operation begins stops it with nothing saved; one landing before it registers is caught by `lock_generation` (the regression test `a_lock_before_the_open_registers_stops_it`, first commit on this branch).
- The budgets: `import_db_budget_test.rs` (release-gated like `restore_budget_test.rs`).
- `docs/attack-surface.md` is checked by `scripts/attack-surface.mjs` (`npm test`); the commands by `acl_manifest_test.rs` and `session_scope_test.rs`; citations by `scripts/citations.mjs`.

The screenshot walk gets the new screens (the source choice, the selection screen with a search, the policies step) in `e2e/screenshots/screens.e2e.ts`. E2E journeys join `export-import.e2e.ts` and `locking.e2e.ts`; no new file is started.

## Project Structure

### Documentation (this feature)

```text
specs/032-import-databases/
├── plan.md              # This file
├── research.md          # Decisions and alternatives
├── data-model.md        # The row, choice and check shapes; the source's added fields
├── quickstart.md        # How to check it works
├── contracts/
│   ├── tauri-commands.md
│   └── ui.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src-tauri/
├── src/
│   ├── commands/import_database.rs      # new: the five commands, thin, with `pub mod ops`
│   ├── commands/mod.rs, main.rs, commands_list.rs   # register, ACL manifest, capabilities
│   ├── commands/restore.rs              # open_chosen shared; the recheck after begin (done, 891088c3)
│   ├── services/import_db/              # new
│   │   ├── mod.rs                       # list and search over a source; the row and check shapes
│   │   ├── matching.rs                  # by uid, serial, policy name, over import_matching
│   │   └── apply.rs                     # a batch through restore::apply's run, with the id map
│   ├── services/restore/source.rs       # Candidate::open takes an Origin; the saved id for the key
│   ├── services/restore/compare.rs, apply.rs        # an explicit pair, a fresh uid, an id map, words
│   ├── session/grants.rs, services/chooser.rs       # PickKind::ImportDatabase
│   ├── models/database.rs               # OperationKind::ImportRecords
│   ├── models/restore.rs                # RestoreSourceInfo gains origin and name
│   └── models/import_database.rs        # ImportRow, ImportChoice, ImportCheck, ImportResult
├── tests/import_*.rs                    # new, see Test Levels
├── capabilities/, permissions/          # the five commands
src/
├── features/import-export/              # ImportDialog gains the source choice and the databases list;
│   │                                    #   ImportDatabaseList, ImportSelection, ImportPolicies,
│   │                                    #   importDatabaseService.ts, types.ts, importExport.css, tests
e2e/specs/export-import.e2e.ts, locking.e2e.ts
e2e/screenshots/screens.e2e.ts
docs/attack-surface.md, docs/architecture/*.md, docs/development/testing.md
```

**Structure Decision**: the existing layering (thin commands over `pub mod ops`, services, `OpenDatabase` state) is kept; the new code is one command file and one service module, and the dialog grows inside the Import feature folder next to the spreadsheet dialog it shares a button with.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`); comment only on an open one.

- **#31** (open, "Import records from other HoploDex databases"): closed by the pull request (`Closes #31` on its own line near the top of the description; the no-mistakes run passes `--closes 31`). No comment; confirm with `gh pr view <n> --json closingIssuesReferences`. The pull request notes that Move was left out by the owner (Q2) as a possible follow-up, so a new issue for it is offered to the owner, not opened.
- **#30**: closed by pull request 318. No comment.
- **Storage locations (#16) and pull request 320** (spec 029): if 320 has merged, the pull request says the import carries 029 FR-016's location rule through `bring_back` and cites the test; if not, it says whichever lands second carries it. No comment on the issue unless this work settles part of it.
- **#306, #314, #315** (open now: import's saving version, an unused flag, selection-bar focus): this work settles none of them. No comment.
- If #31 is closed by then, no comment.

## Complexity Tracking

No constitution violations. Limits: none of its own (owner, Q8). The one limit is the owner's answer to the selection screen (decisions-2 question 1, answered 1A): the list draws at most 200 rows at a time (`MAX_ROWS`), and a search finds the rest. The five open sources are 031's, shared with backups.
