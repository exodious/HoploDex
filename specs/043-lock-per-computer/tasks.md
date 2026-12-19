# Tasks: Locking Is a Setting of This Computer

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md), [quickstart.md](quickstart.md)

Tests are written first and fail before their implementation (constitution II). They are committed and wait for the owner's approval; **nothing after Phase 1 starts until then**, and an approved test is never changed to make it pass.

## Phase 1: Tests (written first, failing)

- [ ] T001 [P] `src-tauri/core/src/services/machine_settings.rs` unit tests: no `lock` reads as the defaults (10, on); a time not in the list, a wrong type and a missing `onScreenLock` read as the defaults; `version` stays 1; the file's other fields survive; a file with `lock` set reads it back; `lockNoticeShown` absent in an existing file queues `lockMoved` once and never again, and a new file queues none (US1-5, US3)
- [ ] T002 [P] `src-tauri/tests/lock_test.rs`: with no lock settings the idle lock fires at 10 minutes, sleep and wake lock with no setting, a screen lock locks; `update_lock_settings` takes only the six times, refuses 0, 7 and 240 with the field message, writes `machine.json` and not the database, makes no backup due, restarts the idle time, and applies to a second database opened afterwards (US1, US2)
- [ ] T003 [P] `src-tauri/tests/restore_lock_test.rs`, `upgrade_test.rs`, `lock_held_test.rs`, `import_db_lock_test.rs`: the same scenarios without the columns: a restore, an upgrade's screen lock and a lock while opening follow this computer's settings (US4-4, US4-5, FR-007, FR-008)
- [ ] T004 [P] `src-tauri/tests/release_upgrade_test.rs`: every stored release gains the step, `collection_settings` has no lock column and every other setting and record is as it was; a database made new has none either; `upgrade_steps_test.rs` accepts the step (US4-1, US4-2)
- [ ] T005 [P] `src/features/databases/DatabaseSettingsDialog.test.tsx`: Locking is under "This computer" with the sentence, offers the six times and no idle checkbox, saves as chosen without Save, shows the error and keeps the old value when saving fails, says what a lock does and the saved-passphrase statement (US2)
- [ ] T006 [P] `src/features/databases/DatabaseChooser.test.tsx`, `DatabaseGuide.test.tsx`: the `lockMoved` notice's text and dismissal; the guide shows this computer's lock settings (US3, FR-012)
- [ ] T007 [P] `e2e/specs/locking.e2e.ts`: one journey for the stories: default time locks, the setting applies across two databases (US1, US2)

**Checkpoint**: the owner has approved the tests.

## Phase 2: Foundational

- [ ] T008 `src-tauri/core/src/db/migrations/0016_remove_lock_settings.sql`, registered in `src-tauri/core/src/db/mod.rs`: three `DROP COLUMN`s; `released.txt` unchanged until the release candidate (research.md §3)
- [ ] T009 `src-tauri/core/src/services/machine_settings.rs`: the `lock` field, its lenient reader, `lock()` and `set_lock()` (no write when unchanged), `lockNoticeShown`, `queue_lock_moved_notice()`; `src-tauri/core/src/models/database.rs`: `LockSettings` without `idle_enabled`, the times list, `validate_lock_settings_input`, `ChooserNotice::LockMoved`; drop `idle_minutes_in_range` and `MAX_IDLE_MINUTES`
- [ ] T010 `src-tauri/src/main.rs`: queue the notice at start, beside the troubleshooting log's

## Phase 3: User Story 1 - Safe Without Setup (P1)

- [ ] T011 [US1] `src-tauri/core/src/session/mod.rs` and `lifecycle.rs`: `OpenDatabase::new` no longer reads the columns; `prepare` fills `lock_settings` from `machine.lock()`; `will_sleep` and `finish_on_wake` lock whenever a database is open (`idle_enabled` is gone)
- [ ] T012 [US1] `src-tauri/core/src/session/upgrade.rs`: `screen_lock_closes` reads `machine.lock()`

**Checkpoint**: a computer with no settings locks at the defaults.

## Phase 4: User Story 2 - Choose How This Computer Locks (P1)

- [ ] T013 [US2] `src-tauri/core/src/commands/databases.rs`: `update_lock_settings` validates, writes `machine.set_lock`, updates the open copy, restarts the clock, with no `session.write`; `collection_settings()` fills `lock` from `machine.lock()` and no longer selects the columns; `src-tauri/src/commands/databases.rs`: `idle_enabled` argument removed
- [ ] T014 [US2] `src-tauri/core/src/session/mod.rs`, `lifecycle.rs`, `commands/backups.rs`: remove `lock_due_since`'s and `honor_locks`'s `replaced` parameter and the restore's `ended_locks`
- [ ] T015 [P] [US2] `src/features/databases/types.ts`, `settings.ts` (the guide's rows and `DEFAULT_SETTINGS`), `DatabaseGuide.tsx`: `lock` is `{ idleMinutes, onScreenLock }`; the times
- [ ] T016 [US2] `src/features/databases/DatabaseSettingsDialog.tsx`: `LockingSection` moves under "This computer" beside `DocumentsSection`, saved as chosen, no idle checkbox, six times; the Save payload and its change count no longer carry the lock; the existing fixtures drop `idleEnabled`

## Phase 5: User Story 3 - Told Once (P1)

- [ ] T017 [US3] `src/features/databases/types.ts`, `DatabaseChooser.tsx`: the `lockMoved` notice's text from spec.md

## Phase 6: User Story 4 - The Database Holds No Lock Settings (P1)

- [ ] T018 [US4] Remove every other writer and reader: `src-tauri/examples/human_seed.rs` (seed the lock in the sandbox's `machine.json`, add it to the samples the coverage test checks), `release_fixture.rs`, the tests that set `idle_lock_minutes` directly (research.md §7)

## Phase 7: Polish

- [ ] T019 `docs/attack-surface.md`, `docs/architecture/models-and-services.md`, `docs/development/data-layout.md` (the step, the computer's settings), `specs/003-database-protection-management/` italic `_Amended by [spec 043](../043-lock-per-computer/spec.md): …_` notes on FR-013, FR-034, FR-036, FR-037, FR-038, Key Entities, the clarification, `data-model.md` and `contracts/tauri-commands.md`
- [ ] T020 `e2e/screenshots/screens.e2e.ts`: the walk shows Locking under "This computer" and the notice; `RELEASING.md`/release-note text per spec.md
- [ ] T021 Format, lint, `cargo nextest`, Vitest, E2E, `npm test` (citations, attack surface) in the dev container; screenshots before and after
