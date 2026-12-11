# Tasks: How a Database Stores Photos

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md), [quickstart.md](quickstart.md)

Tests are written first and fail before their implementation (constitution II). They are committed and wait for the owner's approval; **nothing after Phase 1 starts until then**, and an approved test is never changed without the owner's say. In this file bare IDs are this feature's; in code, cite them with `040`.

## Phase 1: Tests (written first, failing)

- [x] T001 [P] `src-tauri/tests/photo_storage_test.rs` (new, a module of `tests/integration.rs`): the answers, the refusal, the details answers, videos, smaller copies and thumbnails on a real database (US1 to US4)
- [x] T002 [P] `src-tauri/tests/release_upgrade_test.rs`: a stored release gains both settings empty with its photos unchanged, and the new step's declared change (FR-008)
- [x] T003 [P] `src/features/media/PhotoStorageQuestion.test.tsx` (new): the question for a batch, the chooser, Cancel, existing photos, one answer preselected (US1)
- [x] T004 [P] `src/features/databases/DatabaseSettingsDialog.photos.test.tsx` (new): unanswered questions marked, answered, Save only on a change (US5)

**Checkpoint**: the owner has approved the tests (2026-12-10).

## Phase 2: Foundational

- [x] T005 `src-tauri/core/src/db/migrations/0013_photo_storage.sql`, registered in `src-tauri/core/src/db/mod.rs`: `photo_size` TEXT nullable, `full` or `smaller`; `photo_details` TEXT nullable, `keep`, `remove_location` or `remove`; both with a `CHECK` and NULL for an existing database
- [x] T006 `src-tauri/core/src/models/database.rs`: `PhotoSize`, `PhotoDetails`, `PhotoSettings` in `CollectionSettings.photos`, `PhotoSettingsInput` (`null` leaves an answer as it is)
- [x] T007 Read the settings in `collection_settings()` and add `update_photo_settings` in `src-tauri/core/src/commands/databases.rs`; register it in `src-tauri/src/commands/databases.rs`, `commands_list.rs`, `main.rs`, `capabilities/` and the generated `permissions/`
- [x] T008 [P] `src/features/databases/types.ts` (`PhotoSettings`) and `updatePhotoSettings` in `databasesService.ts`; add `photos` to the settings in the existing frontend tests' fixtures

## Phase 3: User Story 1 - Choose How the Database Stores Photos (P1)

- [x] T009 [US1] `src-tauri/core/src/commands/photos.rs`: refuse with `PHOTO_STORAGE_UNDECIDED` (`size`, `details`, `hasPhotos`), after owner, limits and type for `add_photo`, and before the drop is taken for `add_photo_from_path` (research.md §2)
- [x] T010 [US1] `src/features/media/PhotoStorageQuestion.tsx` (new): the dialog of FR-002 to FR-006 with `Dialog` and two `ChoiceCards`, a form with a submit button
- [x] T011 [US1] `src/features/media/PhotoGallery.tsx`: on the refusal, ask once, save, send the refused add again and the rest; Cancel ends the batch with nothing added
- [x] T012 [US1] Answer the question in the shared test setup (`src-tauri/tests/support/mod.rs`), the examples that add photos (`src-tauri/examples/`) and the E2E support (`e2e/support/`), changing no existing assertion

**Checkpoint**: a database asks once and remembers.

## Phase 4: User Story 2 - Store Full Size or Smaller Copies (P1)

- [x] T013 [US2] `src-tauri/core/src/services/photo_files.rs` (new): the smaller copy (research.md §7), stored only when smaller; the stored type follows the stored bytes
- [x] T014 [US2] `src-tauri/core/src/commands/photos.rs`: store what the answers make of the picked file, between the two session holds and under `DECODING`
- [x] T015 [US2] `src-tauri/core/src/models/photo.rs`: upright thumbnails (research.md §8)

## Phase 5: User Story 3 - Keep or Remove the Details Saved Inside Photos (P1)

- [x] T016 [US3] `photo_files.rs`: walk JPEG segments; "Remove all" and "Remove location only" with refusal where it can't be done safely (research.md §4)
- [x] T017 [US3] `photo_files.rs`: the same for PNG chunks (research.md §5)
- [x] T018 [US3] The refusal's message (FR-020)

## Phase 6: User Story 4 - Never Store a Video (P1)

- [x] T019 [US4] `photo_files.rs`: keep the still and its listed further pictures, drop the rest, redo the multi-picture offsets and clear the video note (research.md §6)

## Phase 7: User Story 5 - Change the Answers in Database Settings (P2)

- [x] T020 [US5] `src/features/databases/DatabaseSettingsDialog.tsx`: both questions under the heading "Photos" with the line below each (FR-007), "Not chosen yet" and dashed borders, changed marks and revert as the other settings, saved with Save

## Phase 8: Journeys, documents and checks

- [x] T021 The E2E journey `040 US1` in `e2e/specs/photos-documents.e2e.ts`
- [x] T022 [P] The question and the unanswered settings in `e2e/screenshots/screens.e2e.ts`
- [x] T023 [P] Seed both settings: both databases answered, so seeding adds photos: "Main collection" Full size and Keep all, "Shared collection" Smaller copies and Remove location only (`src-tauri/examples/human_seed.rs`, `examples/support/`); `tests/human_seed_coverage_test.rs` passes
- [x] T024 [P] Time adding a 50 MP photo in `src-tauri/tests/performance_test.rs` (SC-004); a result over 1 s goes to the owner
- [x] T025 [P] `docs/architecture/`, `docs/attack-surface.md` (`untrusted-images`, `ipc-commands`), and amendment notes beside `add_photo` in `specs/001-firearms-inventory/contracts/tauri-commands.md` and FR-007 and FR-008 in its `spec.md`
- [ ] T026 Format, lint, tests, E2E, dependency and license audit, and screenshots in the Linux dev container
- [ ] T027 [P] On macOS, read the tests and E2E of the pull request's CI run
- [ ] T028 [P] On Windows, read the tests and E2E of the pull request's CI run
- [ ] T029 Security review of the pull request's diff; description with `Closes #418`, security and performance notes, screenshots
- [ ] T030 Close-out (plan.md): recheck the open issues for any this partly settles

## Dependencies

Phase 1 → approval → Phase 2 → US1 → US2, US3, US4 (all in `photo_files.rs`, so one after another) → US5 → Phase 8. US5 needs only Phase 2.

**Parallel**: T008 beside T005 to T007; T022 to T025 beside each other.

**Smallest first step**: Phase 2 and US1.
