# Implementation Plan: Restore Individual Records from Backups

**Branch**: `fm/hoplodex-030-restore-records` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/031-restore-records/spec.md`

## Summary

A restore opens a backup of the open database as a **read-only second source** that lives inside the open session, compares it with the collection by the records' hidden identifiers, shows only what differs, and writes the chosen differences back through the same save rules as editing, in one transaction. Nothing is added to the schema.

The mechanism has four parts, each small because the code already has the piece:

1. **Restore source** (`services/restore/source.rs`): one backup opened read-only, with its own connection. A backup in an older layout is read through a temporary encrypted copy that is upgraded and securely deleted ([research.md §2](research.md)). Sources live in a new `OpenDatabase::restore_sources`, as `imports` does, so every path that drops the open (lock, idle lock, screen lock, close, switch, restore, take-over, sleep, shutdown) closes them and deletes their copies.
2. **Comparison** (`services/restore/compare.rs`): matches by `uid`, builds the list of differences ([data-model.md](data-model.md)).
3. **Apply** (`services/restore/apply.rs`): writes the chosen differences through `create_firearm`, `update_firearm`, `create_policy_with_uid`, `mounts::set_mount` and the photo and document limit checks, inside one transaction.
4. **Dialog** (`src/features/restore/`): the chooser of backups, the comparison table, the insurance question, the list of deleted records.

Seven new commands, all scoped to the session ([contracts/tauri-commands.md](contracts/tauri-commands.md)). The decisions the owner made are in the spec's Clarifications; this plan builds exactly those.

### What #31 would add (not built here)

_Amended by [spec 032](../032-import-databases/spec.md): #31 is built there on this mechanism, with a source of origin `other`, the matching beside `uid`, a passphrase asked for the other database, and copy only (move is out)._

#31 (import records from other HoploDex databases) reuses parts 1 to 4 and adds only:

- **Where the source comes from**: a chosen `.hoplodex` file of *another* database, where this feature accepts only a backup or copy of this one. The id check in `open_source` becomes a choice (`SourceKind::Backup` or `SourceKind::OtherDatabase`).
- **Matching**: this feature matches by `uid`. Another database's records have other uids, so #31 adds a matcher by make, model and serial number beside it, and "add as new" (a new uid), which this feature never does.
- **Moving**: "move" writes the other file (deleting from it). #31 would need a writable source, with the lock caveat in [research.md §3](research.md); this feature's source is read-only by type.
- **A different passphrase source**: the other database's saved passphrase is not this database's, so #31 asks for it (3B's saved-passphrase attempt applies only when the ids match).
- **Wording**: the dialog's headings say "backup"; #31 would pass them in.

Everything in this feature that #31 would reuse is written against `RestoreSource`, not against backups: the comparison, the apply and the dialog never read the backup's path or file name. A test checks the first two ([tasks.md](tasks.md) when written).

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18
**Primary Dependencies**: none added (rusqlite with SQLCipher, already linked)
**Storage**: the open database only. No schema change: every table and `uid` this needs exists since 0.1.0 (009 FR-001), so no migration step, no `released.txt` change and no human-seed column. A temporary copy of an older-layout backup lives in the app's cache folder and is securely deleted ([research.md §2](research.md))
**Testing**: Rust integration tests against real SQLCipher databases and real backups (`src-tauri/tests/restore_*.rs`), Vitest for the dialog, WebdriverIO E2E for the journeys and locking
**Target Platform**: Linux, macOS, Windows (the tests run on all three)
**Project Type**: desktop app (Tauri 2)
**Performance Goals**: constitution IV and the spec's SC-004: the list of deleted records within 1 s of opening, a comparison or a restore without large attachments within 1 s, at 10,000 records in both
**Constraints**: the backup is never written and its lock never taken from anything; the open database's own file is refused as a source; a passphrase is never kept ([research.md §1, §3](research.md))
**Scale/Scope**: 10,000 firearms and 10,000 accessories (constitution IV); up to five backups open at once

## Constitution Check

*GATE: passes before research, and again after design.*

- **I. Code quality**: no new dependency; the save rules are reused, not copied (`update_firearm`'s validation takes the backup's stored record as a second excuse, one signature change; [research.md §6](research.md)). New code sits in its own module. Pass.
- **II. Testing**: every acceptance scenario has a test at the level the Test Levels table gives, against real persistence (real backups made by the app's own `backups::make_backup`, never a hand-built file except for the refusal cases). The tests are written first and fail first. Pass.
- **III. UI consistency**: the dialog is built from the shared components (`Modal`, `ConfirmDialog` for the destructive confirmation, the native passphrase dialog, the same table and checkbox styles, `hd-field--*` widths); labels, roles and keyboard operation follow the One Enter rule. It adds a screen, so it joins `e2e/screenshots/screens.e2e.ts`. Pass.
- **IV. Performance**: the list and the comparison are indexed lookups on `uid` (a unique index in each table) and read only the rows asked for; photo and document bytes are not read until chosen; the apply is one transaction. The 10,000-record budget is a test ([research.md §8](research.md)). Opening an older-layout backup shows progress and is stoppable. Pass.
- **V. User Privacy**: **no amendment** (owner, decision 15A). Delete works as it does today and leaves no list of deleted things. "Deleted" means only that a backup, a file the user keeps and 003 FR-029 already tells them holds deleted records, has something the database lacks. Restoring writes a new copy of that content into the database. The only new copy of collection content outside the database is the temporary upgraded copy of an older backup, which is encrypted as the backup is and securely deleted when the source closes, at the next start if the app was killed ([research.md §2](research.md)). No analytics, no network. Pass.
- **Security & data handling**: encryption at rest is unchanged; a passphrase is typed only in the native dialog, tried from the saved passphrase first if the user saved one (owner, 3B), and wiped when the source is open ([research.md §1](research.md)); logs hold no values ([research.md §9](research.md)). Pass.
- **Development workflow gates**: the pull request carries before and after screenshots, a persistence and security note, a performance note against the budgets, and updates `docs/attack-surface.md` ([Attack surface](#attack-surface) below). It is a UI and persistence change, so it is not exempt.

**Attack surface** (`docs/attack-surface.md`): changed. The list is updated in this feature's pull request:

- **`ipc-commands`**: seven new commands, all scoped (none added to `UNSCOPED_COMMANDS`), named in **Code** with `src-tauri/src/commands/restore.rs`; the **Ask** gains: "does every restore command act only in the session the request names, and does a lock, close or switch leave no source, comparison or copy behind?". **Since**: 031.
- **`database-files`**: a backup is now also opened *read-only as a second connection while the database is open*, and an older-layout one is copied to a temporary file and upgraded. **Code** gains `src-tauri/src/services/restore/**`. **Ask** gains: the open database's own file is refused by file identity before any open; a source never writes, locks or journals the backup; the temporary copy is created exclusively in the app's cache folder, encrypted, deleted securely at close and at the next start; a malformed or foreign file is refused without harming the open database. **Accepted**: unchanged, since a crafted backup stays out of the threat model (owner, 2026-11-23); a damaged or older one is in scope and tested.
- **`paths`**: one new file read from a path the web view cannot name: "Choose another backup file…" picks through the OS chooser in Rust (`Pick::BackupFile`), as the database chooser does; the listed backups come from `list_backups`' folder. **Ask**: no command takes a backup path from the page except one listed by the backend or picked.
- **`key-passphrase`**: the saved passphrase is read to try a backup (the keyring's `load`), never returned to the page, never logged. **Ask**: no restore command returns, stores or keeps a passphrase; the native dialog's retry loop is the only place one is typed.
- **`plaintext-lifetime`**: open sources hold a decrypted view of another file, so they end with the session like `imports` and the preview, and a screen lock ends them even when the database stays open. **Ask**: after each of lock, idle lock, screen lock, close, switch, restore, take-over, sleep and shutdown no source, copy or comparison remains (the locking tests in [research.md §7](research.md)).
- **`logging`**: the new log lines hold fixed text, durations and `logging::place` shapes only.

## Test Levels

Every scenario below is tested; the table places each at the cheapest level that shows it. `tests/restore_*.rs` use real backups made by `backups::make_backup` from a real database, in throwaway folders (`docs/development/test-isolation.md`).

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 Put a changed record back | From a firearm's page: open a listed backup, tick the notes and a removed receipt, confirm, see the record changed, in `backups.e2e.ts` | the restore's confirmation is the standard destructive one: one test in the same journey; a refused restore (clash) shows its message on the dialog: one test (error mechanism: a domain refusal turned into the dialog's own message) | US1-1, US1-2, US1-5 → `restore_compare_test.rs`, `restore_apply_test.rs` (fields, groups, clashes); US1-3, US1-4 → `restore_apply_test.rs` (photos and documents byte for byte, nothing removed); the table, "Choose all" and the keyboard operation → Vitest |
| US2 Bring back a deleted record | From the Database menu: restore a deleted firearm with its photos, in `backups.e2e.ts` | none | US2-1 → `restore_deleted_test.rs` (list); US2-2 to US2-4 → `restore_deleted_test.rs` (same record, history, nickname, identity clash); the list and the nickname prompt → Vitest |
| US3 Look further back | Open a second, older backup whose passphrase differs (the dialog asks, the first stays open), in `backups.e2e.ts` | the saved passphrase opens a backup without asking, and a wrong one asks again: one test in `passphrase-dialog.e2e.ts`, which owns the native-dialog setup; **locking**: with two backups open, a manual lock then unlock leaves none open, in `locking.e2e.ts` (real app only) | US3-1 → `restore_sources_test.rs` (listing); US3-2 to US3-4 and US3-6 → the same (several open, older passphrase, saved passphrase first, wrong passphrase); US3-7 → `restore_compare_test.rs`; US3-8 → `restore_sources_test.rs` (damaged, foreign database, newer version, the open database's own file, in use); US3-5 → `restore_lock_test.rs` |
| US4 Decide about a policy that is gone | Restore a firearm scheduled on a deleted policy, answer both ways, in `value-insurance.e2e.ts` | none | US4-1 to US4-5 → `restore_insurance_test.rs` (both answers, an ended policy, a present policy, a name in use, an unscheduled-coverage overlap); the in-place question and its disabled answer → Vitest |
| US5 Restore a policy on its own | Restore a deleted policy and choose which records to schedule, in `value-insurance.e2e.ts` | none | US5-1 to US5-3 → `restore_insurance_test.rs`; the page's wiring → Vitest |

**Security and the lock, all in Rust where the property is enforced, and the ones that need the real app in E2E:**

- The backup's bytes and modification time are unchanged after every operation, including a failed apply, and the backup can still be opened exclusively by another process during and after (`restore_sources_test.rs`; SC-002).
- The open database's own file, and a symlink or second name to it, is refused before it is opened, and the open database's lock survives (`restore_sources_test.rs`; a second connection attempt still gets "in use" afterwards).
- Malformed input fails cleanly: a truncated backup, a non-database file, a backup of another database, a newer-layout backup, an empty file: refused with the reason and the open database unaffected, with a following normal save still working.
- Locking ([research.md §7](research.md)): `restore_lock_test.rs` (and `restore_upgrade_test.rs`, a program of its own because the stored release database is keyed with the pinned KDF) drives `lifecycle::lock`, `close_immediate` (sleep and shutdown), `screen_locked` and a switch, with sources open, a temporary copy present and an apply in flight, and checks that no source, connection or temporary file remains, and that an apply interrupted at any point leaves no partial change.
- The budgets: `restore_budget_test.rs` (release-gated like `performance_test.rs`) at 10,000 firearms and accessories.
- `docs/attack-surface.md` is checked by `scripts/attack-surface.mjs` (`npm test`); the commands by `acl_manifest_test.rs` and `session_scope_test.rs`.

The screenshot walk gets the three new screens (the chooser, a comparison, the deleted-records list) in `e2e/screenshots/screens.e2e.ts`. E2E journeys join `backups.e2e.ts` (it already makes and lists backups), `value-insurance.e2e.ts` (its policies), `passphrase-dialog.e2e.ts` and `locking.e2e.ts`; no new file is started.

## Project Structure

### Documentation (this feature)

```text
specs/031-restore-records/
├── plan.md              # This file
├── research.md          # Decisions and alternatives
├── data-model.md        # The comparison's shapes and the source's lifetime
├── quickstart.md        # How to check it works
├── contracts/
│   └── tauri-commands.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src-tauri/
├── src/
│   ├── commands/restore.rs            # new: the seven commands, thin, with `pub mod ops`
│   ├── commands/mod.rs, main.rs, commands_list.rs   # register, ACL manifest, capabilities
│   ├── services/restore/              # new
│   │   ├── mod.rs                     # RestoreSources (kept in OpenDatabase), limits
│   │   ├── source.rs                  # open one backup read-only; the temporary upgraded copy
│   │   ├── compare.rs                 # matching by uid, differences, tied groups
│   │   └── apply.rs                   # one transaction through the save rules
│   ├── session/mod.rs                 # OpenDatabase::restore_sources; closed with the open
│   ├── session/lifecycle.rs           # screen_locked and will_sleep close sources
│   ├── models/database.rs             # OperationKind::OpenRestoreSource, ::RestoreRecords
│   ├── services/mod.rs                # Pick::BackupFile
│   ├── models/firearm.rs, commands/firearms.rs      # validate with up to two stored records
│   └── services/backups.rs            # sweep leftover temporary copies at start
├── tests/restore_*.rs                 # new, see Test Levels
├── capabilities/, permissions/        # the new commands
src/
├── features/restore/                  # new: RestoreDialog, BackupChooser, ComparisonTable,
│                                      #   AttachmentChoices, InsuranceQuestion, DeletedRecordsList,
│                                      #   restoreService.ts, types.ts, restore.css, *.test.tsx
├── features/firearms/…RecordPage, features/accessories/…RecordPage,
│   features/insurance/PolicyPage     # a "Restore from backup…" button each
├── features/databases/DatabaseMenu.tsx            # "Restore records from a backup…"
e2e/specs/backups.e2e.ts, value-insurance.e2e.ts, passphrase-dialog.e2e.ts, locking.e2e.ts
e2e/screenshots/screens.e2e.ts
docs/attack-surface.md, docs/architecture/*.md, docs/development/testing.md
```

**Structure Decision**: the existing layering (thin commands over `pub mod ops`, services, `OpenDatabase` state) is kept; the new code is one command file and one service module, and the dialog is a new frontend feature folder.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`); comment only on an open one.

- **#30** (open now): closed by the pull request (`Closes #30` on its own line near the top of the description). No comment; confirm with `gh pr view <n> --json closingIssuesReferences`.
- **#31** (open, "Import records from other HoploDex databases"): this work builds the mechanism it shares. Comment, once the pull request is open: "Part of #31: #<pr> adds the read-only second source, the comparison and the apply that #31 reuses. What #31 still needs: other databases' files (not only this database's backups), matching by make, model and serial number, 'add as new', and 'move', which writes the other file. See `specs/031-restore-records/plan.md` 'What #31 would add'." Its open questions are brought up to date in the same comment.
- **#16, #261, #285, #302 to #306** (open, about storage locations, unscheduled-coverage policies and import): this work settles no part of any. No comment.
- If #31 is closed by then, no comment.

## Complexity Tracking

No constitution violations. One limit worth naming: at most five backups open at once, which bounds memory held by decrypted pages and keys. It is the owner's choice (Clarifications, 2026-12-02): a sixth closes the least recently used one and is never refused.
