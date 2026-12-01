# Tasks: Photo Slideshow

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md)

Tests are written first and fail before their implementation (constitution II). In this file bare IDs are this feature's; in code, cite them with `030`.

## Phase 1: Foundational

- [x] T001 [P] Test `list_photo_refs` in `src-tauri/tests/photo_test.rs` (both owner kinds, disposed included, ids and owners only) and its session scoping in `src-tauri/tests/session_scope_test.rs`
- [x] T002 Add `PhotoRef` (`src-tauri/src/models/photo.rs`), `list_photo_refs` (`src-tauri/src/commands/photos.rs`), and register it (`main.rs`, `commands_list.rs`, `capabilities/default.json`, generated `permissions/`)
- [x] T003 [P] Test the two new appearance fields, their defaults and refused values (`src-tauri/src/models/appearance.rs` tests, `src/features/app/appearance.test.ts`)
- [x] T004 Add `slideshowSeconds` and `slideshowAccessories` to `src-tauri/src/models/appearance.rs` and `src/features/app/appearance.ts`

## Phase 2: User Story 1 - Watch the Collection as a Slideshow (P1)

- [x] T005 [P] [US1] `src/features/slideshow/order.test.ts`: balanced rounds show every photo once with the gap, over many seeds and sizes (1 to 25 items); reshuffle keeps the gap; unbalanced ends early, never twice in a row; one item; one photo; a pool that changes; 10,000 items within budget (SC-001, SC-003)
- [x] T006 [US1] `src/features/slideshow/order.ts` (research.md §1)
- [x] T007 [US1] `src/features/slideshow/Slideshow.test.tsx`: US1-1 to 3, 5, 9, 10, 12 and SC-002 (the next photo is read while the current one is up), with fake timers and an injected random source; the unreadable photo and the one-photo edge cases
- [x] T008 [US1] `Slideshow.tsx`, `slideshow.css`: loading and preloading originals, crossfade and reduced motion, timer, Options (time, Disposed), the empty message (research.md §6)
- [x] T009 [US1] The `slideshow` route: `navigation.ts`, `AppShell.tsx` (session state, no top bar, Escape and Ctrl+N left to it), the button in `CollectionPage.tsx`, icons in `Icon.tsx`; tests in `AppShell.test.tsx`

**Checkpoint**: the slideshow plays.

## Phase 3: User Story 2 - Move Through It by Hand (P1)

- [x] T010 [US2] Tests for US2-1 to 8 in `Slideshow.test.tsx`: keys, history, pause, fading controls, focused buttons, full screen entered and ended only when the slideshow started it
- [x] T011 [US2] Controls, keys and history in `Slideshow.tsx`; full screen wrappers in `src/services/tauriClient.ts`; the two permissions in `capabilities/default.json`

## Phase 4: User Story 3 - See What a Photo Is, and Open Its Record (P1)

- [x] T012 [P] [US3] `captionInk.test.ts`: light, dark and mixed samples; the letterbox; SC-004's contrast over black and white from the shade's stated color
- [x] T013 [US3] Tests for US3-1 to 10 in `Slideshow.test.tsx` and `AppShell.test.tsx`: fields shown and never shown, return paused on the same photo, a deleted or newly excluded photo
- [x] T014 [US3] `captionInk.ts`, `SlideCaption.tsx`, Open record and the return

## Phase 5: User Story 4 - Include Accessory Photos (P2)

- [x] T015 [US4] Tests for US4-1 to 5 in `Slideshow.test.tsx`
- [x] T016 [US4] "Accessory photos" in Options, kept with the appearance; the accessory caption

## Phase 6: Journeys, documents and checks

- [x] T017 E2E journeys for US1 to US4 (SC-005's keyboard-alone journey is in `AppShell.test.tsx`: WebDriver's keys neither move focus nor press a button) in `e2e/specs/photos-documents.e2e.ts`, and US1-13 in `e2e/specs/locking.e2e.ts`
- [x] T018 [P] Time `list_photo_refs` at 10,000 items in the backend's performance test (SC-001)
- [x] T019 [P] The slideshow, with and without its caption and Options, in `e2e/screenshots/screens.e2e.ts`; check the caption and controls don't cover each other at the smallest window
- [x] T020 [P] `docs/architecture/` (frontend, and the command where commands are described), `docs/attack-surface.md` (`ipc-commands`; the `slideshow` files where the page's files are placed), the amendment note in `specs/008-hardening-batch/contracts/tauri-commands.md`
- [x] T021 Format, lint, tests, E2E, dependency and license audit, and screenshots in the Linux dev container
- [ ] T022 [P] Tests and E2E on the macOS VM, with a look at the slideshow and full screen (Esc included)
- [ ] T023 [P] Tests and E2E on the Windows VM, with a look at the slideshow and full screen
- [ ] T024 Security review of the pull request's diff; description with `Closes #15`, security and performance notes, screenshots
- [ ] T025 Close-out (plan.md): recheck the open issues for any this partly settles

## Dependencies

Phase 1 before the rest; US1 before US2, US3 and US4; Phase 6 last.
