# Tasks: In-App Zoom

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md)

Tests are written first and fail before their implementation (constitution II). In this file bare IDs are this feature's; in code, cite them with `033`.

## Phase 1: Foundational

- [x] T001 [P] Test the steps in `src-tauri/src/models/appearance.rs`: `in` from each step to the next, `out` to the one before, `reset` to 100; `in` at 200 and `out` at 100 change nothing; a level between steps (US1-1 to 4, FR-001)
- [x] T002 [P] Test `machine.json`'s `zoom` in `src-tauri/src/services/machine_settings.rs`: absent reads 100; a step is kept across loads; "not one of 100, 110, 125, 150, 175, 200", a string or `null` reads 100 and keeps `appearance` (US2-1, US2-3, FR-007)
- [x] T003 `Zoom` and `ZoomStep` in `src-tauri/src/models/appearance.rs`, and the `zoom` field, its lenient reading and `step_zoom` in `src-tauri/src/services/machine_settings.rs` (research.md §2, §3)

## Phase 2: User Story 1 - Make Everything in the App Larger (P1)

- [x] T004 [P] [US1] `src/features/app/zoomKeys.test.ts`: which chords count on each OS (+, =, Shift, keypad, -, 0; not with Alt, not ⌃ on macOS, not Ctrl on macOS, not while composing), and that a taken chord is canceled and sent once (US1-1 to 4, US1-6)
- [x] T005 [US1] `src/features/app/zoomKeys.ts`, installed in `src/main.tsx` before React renders, in every build (research.md §4)
- [x] T006 [US1] The unscoped `zoom` command in `src-tauri/src/commands/appearance.rs`, registered in `src-tauri/src/main.rs`, `src-tauri/src/commands_list.rs`, `UNSCOPED_COMMANDS`, `capabilities/default.json` and the generated `permissions/` (contracts/tauri-commands.md)
- [x] T007 [US1] Test and add the macOS View menu's Zoom In, Zoom Out and Actual Size in `src-tauri/src/app_menu.rs` (ids map to the steps on every OS; items built on macOS) and their handling in `on_menu_event` in `src-tauri/src/main.rs` (US1-5, FR-003)
- [x] T008 [US1] E2E in `e2e/specs/browser-controls.e2e.ts`, `describe("033 US1 - Make Everything in the App Larger")`: the keys step up to 200% and stop, down to 100% and stop, 0 resets, read from `devicePixelRatio` and `innerWidth`; a zoom key in a text field types nothing; with real input on Linux, the real keys
- [x] T009 [US1] E2E in `e2e/specs/document-preview.e2e.ts`: the PDF surface lies over its frame at 150% (Linux, as #381's check), and follows it when the zoom changes while it is open (US1-7, FR-010, SC-004)

## Phase 3: User Story 2 - The App Remembers the Zoom on This Computer (P1)

- [x] T010 [US2] Set the remembered zoom on the main web view as it is built in `src-tauri/src/main.rs` (research.md §7)
- [x] T011 [US2] E2E in `e2e/specs/browser-controls.e2e.ts`, `describe("033 US2 - The App Remembers the Zoom on This Computer")`: zoom to 150%, relaunch, the chooser is at 150%; reset for the specs after it

## Phase 4: User Story 3 - The Layout Holds at Every Zoom (P1)

- [x] T012 [US3] E2E in `e2e/specs/browser-controls.e2e.ts`, `describe("033 US3 - The Layout Holds at Every Zoom")`: at 200% in an 800×600 window, the chooser, the collection in list and tiles, a record, the add firearm form, a dialog, insurance, storage locations, settings and the slideshow scroll no wider than the window and no control is cut off (FR-008, SC-002); at 1200 wide the page's width cap is 100rem of the zoomed page (US3-2, FR-009)
- [x] T013 [US3] Fix what T012 and the screenshot walk at 200% find overflowing, in the screens' CSS (research.md §6)

## Phase 4b: The trackpad pinch (FR-011, added 2026-12-05 from the owner's input)

- [x] T021 [US1] Find out, per OS, whether the app can return a pinch to 1×: WebKitGTK in the Linux dev container, WKWebView in the macOS VM, WebView2 in the Windows VM, with real or GTK-level input (research.md §8)
- [x] T022 [US1] `src-tauri/src/pinch.rs`: keep the pinch on Linux where `webkit_web_view_set_magnification` is found, turn it off otherwise; `install` from `main.rs`'s `setup()`, `reset` from `step_zoom`'s reset; the E2E-only `e2e-pinch` listener
- [x] T023 [US1] `PreviewSurface.tsx`: place the PDF surface in the visual viewport and follow its changes; `PreviewSurface.test.tsx`, `browser-controls.e2e.ts` and `document-preview.e2e.ts` cover it, and `docs/attack-surface.md` places `pinch.rs`

## Phase 4c: The owner's answers of 2026-12-06 (FR-011, FR-012)

The owner took the layout's choices as recommended, and asked for the pinch on every OS where it can be reset and for Ctrl + the mouse wheel on every OS (spec Clarifications, research.md §8).

- [x] T024 [US1] `src-tauri/src/pinch.rs`, macOS: `allowsMagnification` on at start and `magnification` 1 on the reset; the E2E-only `e2e-pinch` listener on every OS (research.md §8)
- [x] T025 [US1] `src-tauri/src/pinch.rs`, Windows: `IsPinchZoomEnabled` on at start and `Emulation.setPageScaleFactor(1)` on the reset, with the E2E check that fails if a WebView2 runtime stops taking it (research.md §8)
- [x] T026 [US1] `PreviewSurface.tsx`: allow for a pinch that is not in `devicePixelRatio` (WebView2, WKWebView); `PreviewSurface.test.tsx`, `document-preview.e2e.ts`
- [x] T027 [US1] `zoomKeys.ts` `installZoomWheel` from `main.tsx`, with `zoomKeys.test.ts` (FR-012)
- [x] T028 [US1] `e2e/scripts/x11-input.py` `wheel`, `realInput.ts` `realWheel`, and `browser-controls.e2e.ts`'s real wheel test on Linux
- [x] T029 [P] On macOS, the pinch E2E, the preview under a pinch and a real magnify gesture and ⌘ + wheel, in the macOS VM (research.md §8)
- [x] T030 [P] On Windows, the pinch E2E, the preview under a pinch, a real touch pinch and Ctrl + wheel, in the Windows VM (research.md §8)

## Phase 5: Documents and checks

- [x] T014 [P] `docs/architecture/` (the command, the menu, the key listener, `machine.json`'s `zoom`), `docs/attack-surface.md` (`ipc-commands`: `zoom` in `UNSCOPED_COMMANDS` with its question, `machine.json`'s fields; `webview-config`: the zoom hotkeys stay off, `zoomKeys.ts` in **Code**; **Since** lines)
- [x] T015 Format, lint, tests, E2E, dependency and license audit in the Linux dev container
- [x] T016 `npm run screenshots -- --zoom=<percent>` (`e2e/run-e2e.mjs`, `e2e/support/screenshots.ts`, `e2e/wdio.conf.ts`, `docs/development/screenshots.md`), and the pull request's before (main at 100%) and after (200% in the 800×600 window) shots, in the Linux dev container
- [ ] T017 [P] On macOS, tests and E2E through the pull request's CI, and quickstart.md M1 by hand where a macOS session is available
- [ ] T018 [P] On Windows, tests and E2E through the pull request's CI
- [ ] T019 Security review of the pull request's diff; description with `Closes #379`, security and performance notes, screenshots
- [ ] T020 Close-out (plan.md): recheck the open issues for any this partly settles

## Dependencies

Phase 1 before the rest; T005 and T006 before T008 and T009; T010 before T011; T012 and T013 together; Phase 5 last.
