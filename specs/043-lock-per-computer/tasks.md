# Tasks: Locking Is a Setting of This Computer

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md), [quickstart.md](quickstart.md)

Tests are written first and fail before their implementation (constitution II). They are committed and wait for the owner's approval; **nothing after Phase 1 starts until then**, and an approved test is never changed to make it pass.

## Phase 1: Tests (written first, failing)

New tests go in new files (or an existing file the implementation doesn't otherwise change), so each approved file stays as approved; the existing tests that name the three columns are updated in Phase 4 and 6.

- [x] T001 [P] `src-tauri/tests/machine_settings_test.rs`: no `lock` reads as the defaults (10, on); a time not in the list, a wrong type or a non-object reads as the default; `version` stays 1 and the file's other fields survive; each of the six times is kept; `lockNoticeShown` absent in an existing file queues `lockMoved` once and never again, a new file queues none, and the notice waits across a restart (US1-5, US3)
- [x] T002 [P] `src-tauri/tests/lock_per_computer_test.rs` (new): the default idle lock at 10 minutes, sleep and wake always lock, a screen lock locks by default and not when switched off; `update_lock_settings` takes only the six times and refuses the rest with the field message, writes this computer's file and not the database, makes no backup due, restarts the idle time, and applies to a second database; a restore and an open follow this computer's choice and leave it as it was; a new database has no lock columns (US1, US2, US4-2, US4-4, FR-008)
- [x] T003 [P] `src-tauri/tests/upgrade_lock_test.rs` (new): a screen lock while a database is upgraded follows this computer's choice (US4-5, FR-007)
- [x] T004 [P] `src-tauri/tests/release_upgrade_test.rs`: the declared change of `0016_remove_lock_settings` and a test that every stored release loses the three columns and keeps every other setting (US4-1)
- [x] T005 [P] `src/features/databases/DatabaseSettingsDialog.lock.test.tsx` (new): Locking among this computer's settings with its sentence, the six times and no idle checkbox, saved at once without Save, a failed save keeps the old value, the statements remain (US2)
- [x] T006 [P] `src/features/databases/DatabaseChooser.lockMoved.test.tsx` and `DatabaseGuide.lock.test.tsx` (new): the notice's text and dismissal; the guide shows this computer's lock settings (US3, FR-012)
- [x] T007 `e2e/specs/locking.e2e.ts`: one new journey, "043 US2 - Choose How This Computer Locks, For Every Database": the default time locks, the setting applies across two databases. Not locked: the file's older journeys change with the code (Phase 4)

**Checkpoint**: the owner has approved the tests.

## Phase 2: Foundational

- [x] T008 `src-tauri/core/src/db/migrations/0016_remove_lock_settings.sql`, registered in `src-tauri/core/src/db/mod.rs`: three `DROP COLUMN`s; `released.txt` unchanged until the release candidate (research.md §3)
- [x] T009 `src-tauri/core/src/services/machine_settings.rs`: the `lock` field, its lenient reader, `lock_settings()` and `set_lock_settings()` (no write when unchanged), `lockNoticeShown`, `queue_lock_moved_notice()`; `src-tauri/core/src/models/database.rs`: `LockSettings` without `idle_enabled`, the times list, `validate_lock_settings_input`, `ChooserNotice::LockMoved`; drop `idle_minutes_in_range` and `MAX_IDLE_MINUTES`
- [x] T010 `src-tauri/src/main.rs`: queue the notice at start, beside the troubleshooting log's

## Phase 3: User Story 1 - Safe Without Setup (P1)

- [x] T011 [US1] `src-tauri/core/src/session/mod.rs` and `lifecycle.rs`: `OpenDatabase::new` no longer reads the columns; `prepare` fills `lock_settings` from `machine.lock_settings()`; `will_sleep` and `finish_on_wake` lock whenever a database is open (`idle_enabled` is gone)
- [x] T012 [US1] `src-tauri/core/src/session/upgrade.rs`: `screen_lock_closes` reads `machine.lock_settings()`

**Checkpoint**: a computer with no settings locks at the defaults.

## Phase 4: User Story 2 - Choose How This Computer Locks (P1)

- [x] T013 [US2] `src-tauri/core/src/commands/databases.rs`: `update_lock_settings` validates, writes `machine.set_lock_settings`, updates the open copy, restarts the clock, with no `session.write`; `collection_settings()` fills `lock` from `machine.lock_settings()` and no longer selects the columns; `src-tauri/src/commands/databases.rs`: `idle_enabled` argument removed
- [x] T014 [US2] `src-tauri/core/src/session/mod.rs`, `lifecycle.rs`, `commands/backups.rs`: remove `lock_due_since`'s and `honor_locks`'s `replaced` parameter and the restore's `ended_locks`
- [x] T015 [P] [US2] `src/features/databases/types.ts`, `settings.ts` (the guide's rows and `DEFAULT_SETTINGS`), `DatabaseGuide.tsx`: `lock` is `{ idleMinutes, onScreenLock }`; the times
- [x] T016 [US2] `src/features/databases/DatabaseSettingsDialog.tsx`: `LockingSection` moves beside `DocumentsSection`, above the "This computer" heading, saved as chosen, no idle checkbox, six times; the Save payload and its change count no longer carry the lock; the existing fixtures drop `idleEnabled`

## Phase 5: User Story 3 - Told Once (P1)

- [x] T017 [US3] `src/features/databases/types.ts`, `DatabaseChooser.tsx`: the `lockMoved` notice's text from spec.md

## Phase 6: User Story 4 - The Database Holds No Lock Settings (P1)

- [x] T018 [US4] Remove every other writer and reader: `src-tauri/examples/human_seed.rs` (it seeds no lock, since the lock is not a database column), `release_fixture.rs`, the tests that set `idle_lock_minutes` directly (research.md §7)

## Phase 7: Polish

- [x] T019 `docs/attack-surface.md`, `docs/architecture/models-and-services.md`, `specs/003-database-protection-management/` italic `_Amended by [spec 043](../043-lock-per-computer/spec.md): …_` notes on FR-013, FR-034, FR-037, FR-038, Key Entities, the clarifications, the edge case, `data-model.md` and `contracts/tauri-commands.md`
- [x] T020 `e2e/screenshots/screens.e2e.ts`: the walk shows the Locking section; a fresh sandbox never queues the notice, so its screenshot starts the sandbox from an older release's `machine.json` (test sandbox only); `DatabaseChooser.lockMoved.test.tsx` covers its text; the release note goes in the pull request description
- [x] T021 Format, lint, `cargo nextest`, Vitest, E2E, `npm test` (citations, attack surface) in the dev container; screenshots before and after

## Phase 8: Convergence

- [x] T022 Change the other E2E specs that chose a lock setting and clicked Save (`e2e/specs/document-preview.e2e.ts`, `e2e/specs/flatpak.e2e.ts`) to the save-as-chosen flow per US2/AC3, FR-010 (partial)
- [x] T023 Regenerate `src-tauri/tests/fixtures/portable-v1.hoplodex` with `cargo run --example portable_fixture` for `0016_remove_lock_settings` per FR-014 (missing)
- [x] T024 Build, run the full E2E and the screenshot walk (including the "lock moved" notice, started from an older release's `machine.json`), and take before/after shots from an evidence branch per T021 (missing)

## Phase 9: Convergence

- [x] T025 `e2e/specs/locking.e2e.ts`: one E2E journey per story, each its own `describe("043 US<n> - <heading>")`: add US1 (defaults: idle, sleep, screen lock), US3 (the notice shown once and dismissed, none for a new computer) and US4 (a database from an earlier release upgrades and locks by this computer's setting) beside US2's, and correct plan.md's Test Levels per the constitution's Testing Standards, plan template and tasks template (partial)
