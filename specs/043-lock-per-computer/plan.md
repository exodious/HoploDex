# Implementation Plan: Locking Is a Setting of This Computer

**Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

## Summary

The lock settings leave the database for this computer's settings file. The idle time is one of 1, 2, 5, 10, 15 or 30 minutes (default 10), the idle lock and the lock at sleep can't be turned off, and locking at a screen lock is on by default where the operating system reports it. `update_lock_settings` writes the file and no longer touches the database. A chooser notice says it once. A new migration step removes the three columns, and nothing reads or writes them. The settings dialog shows "Locking" beside "Documents", above the "This computer" heading, and saves it as chosen.

## Technical Context

**Language/Version**: Rust (backend and the shared core crate), TypeScript and React 18 (page)

**Primary Dependencies**: none new

**Storage**: `machine.json` gains `lock` and `lockNoticeShown` ([data-model.md](data-model.md)); one migration step, `0016_remove_lock_settings`, drops three columns of `collection_settings`

**Testing**: `cargo nextest` on real SQLCipher databases and real files in a temporary folder, Vitest, WebdriverIO E2E

**Target Platform**: Linux (packages and Flatpak), macOS, Windows

**Performance Goals**: none new; the lock reads the already-loaded settings (spec SC-005)

**Constraints**: the core crate is shared, so its change is the migration, the removal of the lock-column reads and writes, and the settings file's two fields with their accessors (`MachineSettings::lock_settings()`, `set_lock_settings()`) that the idle lock needs. No other core API changes. The file's two new fields are ignored by any build that doesn't know them.

**Scale/Scope**: one migration, two fields in a file, one command's input, one dialog section, one notice kind; tests and docs follow

## Constitution Check

- **Code quality**: deletes more than it adds: the three-column read and write, `restore`'s ended-locks, the screen-lock read at upgrade, the Off checkbox, the hand-kept default mirror. Pass.
  _As built: the mirror stays. `DEFAULT_SETTINGS` still holds the two lock defaults, which the guide shows beside this computer's values (FR-012)._
- **Testing**: tests first, on real persistence ([Test Levels](#test-levels)). Pass.
- **UX consistency**: Locking moves beside Documents and behaves as it does (saved as chosen, toast on failure, "Applies to every database on this computer"); the guide, the screenshot walk and the settings dialogs that show it are carried along. No form is added. Pass.
- **Performance**: nothing on a path with a budget changes. Pass.
- **Security and data handling**: see below. Pass.

**Security and data handling**: the settings hold no secret and are validated on write and on read (a listed time or the default). They stop being inside the encrypted file; that is a compromised-machine case (research.md §1). The lock itself is stricter: no Off, lock at sleep always, screen lock on by default. Logs gain nothing (no value is logged).

**Attack surface** (`docs/attack-surface.md`): `ipc-commands` changes (`update_lock_settings` is now one of the commands that write `machine.json`, with its validated values listed); the `machine.json` surface lists the two new fields and their lenient reads; `plaintext-lifetime` (locking, sleep and screen lock) changes behaviour but not reach, and its **Code** list is checked; the migrations surface gains a step. The pull request says the attack surface changed.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `locking.e2e.ts`, "043 US1 - A Computer Locks Safely Without Being Set Up": a computer with no settings locks at the default time (scaled), at a sleep and, where the OS reports it, when the screen locks, and shows that choice unavailable where it does not | none | US1-1 to 5: Rust (`lock_per_computer_test.rs`, `machine_settings_test.rs`: defaults, sleep, screen lock, unavailable, unknown time) |
| US2 | `locking.e2e.ts`: change the time in one database, open another | none | US2-1 to 7: Vitest (`DatabaseSettingsDialog.lock.test.tsx`: group, list, no Off, save at once, failure) and Rust (`lock_per_computer_test.rs`: no backup due, validation, both databases) |
| US3 | `locking.e2e.ts`, "043 US3 - Be Told Once That Locking Moved": a settings file from before shows the notice, it is dismissed and not shown again, and a new computer gets none | none | US3-1 to 4: Rust (`machine_settings_test.rs`, including the quit before it is first shown), Vitest (`DatabaseChooser.lockMoved.test.tsx`: the notice's text) |
| US4 | `locking.e2e.ts`, "043 US4 - The Database No Longer Holds Lock Settings": a database from an earlier release (the stored 0.1.0 one) upgrades and then locks by this computer's setting | none | US4-1 to 5: Rust (`release_upgrade_test.rs`: every stored release; `upgrade_steps_test.rs`; `lock_per_computer_test.rs`: new database has no columns; `upgrade_lock_test.rs`: screen lock at upgrade). An older build refusing the database (US4-3) can't be run in the real app, so it is Rust only |

Each story has its own E2E journey, as the constitution's Testing Standards require; its scenarios that need no real app are tested below it ("Test Levels", the plan template).

## Project Structure

```text
specs/043-lock-per-computer/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  tasks.md
├── contracts/tauri-commands.md
└── checklists/requirements.md

src-tauri/
├── core/src/db/migrations/0016_remove_lock_settings.sql, core/src/db/mod.rs
├── core/src/services/machine_settings.rs  # lock, lockNoticeShown, lockMoved notice
├── core/src/models/database.rs            # LockSettings, input, validation, ChooserNotice
├── core/src/session/{mod,lifecycle,upgrade}.rs, commands/{databases,backups}.rs
├── src/main.rs                            # queue the notice at start
├── examples/{human_seed,release_fixture}.rs
└── tests/ (lock, session, restore, upgrade, release_upgrade, machine settings, …)

src/features/databases/   # DatabaseSettingsDialog.tsx, DatabaseChooser.tsx, DatabaseGuide.tsx, settings.ts, types.ts
e2e/specs/locking.e2e.ts, e2e/screenshots/screens.e2e.ts
docs/attack-surface.md, docs/architecture/models-and-services.md, docs/development/data-layout.md
specs/003-database-protection-management/  # italic amendment notes
```

**Structure Decision**: everything changes where it already lives; nothing new but the step, the notice kind and two fields.

## Close-out (at pull request time)

- **#445**: closed by the pull request (`Closes #445`).
- **#446**: the periodic passphrase requirement stays open. Check its state first; a comment only if it is open and the pull request changes something it relies on (that the lock settings now live in this computer's settings file).
- No other open issue is partly settled. Check the open issue list again when the pull request opens.

## Complexity Tracking

No violations.
