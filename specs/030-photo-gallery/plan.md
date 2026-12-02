# Implementation Plan: Photo Slideshow

**Branch**: `fm/hoplodex-015-photo-gallery` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

## Summary

A "Slideshow" button on the Collection page opens a full-window slideshow of every photo of every included item. The order is made in the page by a small, pure module; photos are read with the existing `get_photo_original` command. One new read-only command, `list_photo_refs`, says which photos belong to which record (ids only). The two remembered options join this computer's appearance settings in `machine.json`. True full screen uses Tauri's own window commands, granted by two new permissions.

## Technical Context

**Language/Version**: Rust (backend), TypeScript and React 18 (page)

**Primary Dependencies**: none added

**Storage**: no schema change. `machine.json`'s `appearance` gains `slideshowSeconds` and `slideshowAccessories` ([data-model.md](data-model.md))

**Testing**: `cargo test` on a real SQLCipher database, Vitest with fake timers and an injected random source, WebdriverIO E2E

**Target Platform**: Linux (packages and Flatpak), macOS, Windows

**Performance Goals**: spec SC-001, SC-002; constitution's actions ≤ 1 s at 10,000 items

**Constraints**: no new way to read an image; photos up to 15 MiB each, one on screen and one loading at a time

**Scale/Scope**: one new screen, one new command, one option group

## Constitution Check

- **Code quality**: reuses the record services, the shared `Button` and `Menu`, the appearance settings and the shell's back trail. Pass.
- **Testing**: every acceptance scenario has a test (Test Levels); the order is tested with an injected random source, the timing with fake timers. Pass.
- **UX consistency**: shared buttons and radio menu; dark surface in both themes (spec FR-008); keyboard and accessible names (FR-024); the screen joins the screenshot walk. Pass.
- **Performance**: the list is one query over three integer columns; each pick is linear in the number of items; originals are read one at a time and their blob URLs revoked. Pass.
- **Security and data handling**: nothing written to a database; no new file or image reading; the caption's fields are fixed (FR-020). Pass.

**Attack surface** (`docs/attack-surface.md`): `ipc-commands` changes: the scoped `list_photo_refs` is added; the capability gains `core:window:allow-set-fullscreen` and `core:window:allow-is-fullscreen` (the owner's choice, spec Q7); `set_appearance` takes two more values, each limited in Rust ([research.md](research.md) §3, §4).

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `photos-documents.e2e.ts`: press Slideshow, a photo shows, it advances by itself at 5 s, never the same firearm twice running; Close returns | the idle lock during a slideshow leaves nothing of it on screen and ends full screen (`locking.e2e.ts`: needs the real lock and window) | US1-2 to 8: Vitest (`order.test.ts`, `Slideshow.test.tsx`); US1-9, 10, 12: Vitest; US1-11: Rust (`appearance` read/write) and Vitest; US1-13: E2E |
| US2 | same file: →, ←, Space, F (asks the window whether it is full screen: needs the real capability), Esc | none | US2-1 to 6, 8: Vitest |
| US3 | same file: I, the caption's fields, Open record, Back returns to the same photo paused | none | US3-2 to 8, 10: Vitest; SC-004: Vitest (`captionInk.test.ts`); SC-005: Vitest (`AppShell.test.tsx`), since WebDriver's keys are synthetic and neither move focus nor press a button |
| US4 | same file: turn accessory photos on in Options, see the accessory, open its record | what the option leaves in `machine.json` after a restart: covered by the Rust test, no E2E | US4-1 to 4: Vitest; persistence: Rust |

`list_photo_refs` (ids and owners, session scoping, ACL): Rust (`photo_test.rs`, `session_scope_test.rs`, `acl_manifest_test.rs`). SC-001: Rust timing of `list_photo_refs` at 10,000 items in `performance_test.rs` and Vitest timing of the order over 10,000 items.

## Project Structure

```text
specs/030-photo-gallery/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  tasks.md
├── contracts/tauri-commands.md
└── checklists/requirements.md

src-tauri/
├── src/commands/photos.rs        # list_photo_refs
├── src/models/photo.rs           # PhotoRef
├── src/models/appearance.rs      # two more fields
├── src/commands_list.rs, src/main.rs, capabilities/default.json, permissions/ (generated)
└── tests/photo_test.rs, session_scope_test.rs

src/
├── features/slideshow/           # order.ts, captionInk.ts, Slideshow.tsx, SlideCaption.tsx, slideshow.css, tests
├── features/app/                 # navigation.ts (route), AppShell.tsx, appearance.ts
├── features/browse/CollectionPage.tsx   # the button
├── components/Icon.tsx           # play, pause, full-screen icons
└── services/tauriClient.ts       # full screen wrappers

e2e/specs/photos-documents.e2e.ts, e2e/specs/locking.e2e.ts, e2e/screenshots/screens.e2e.ts
docs/architecture/, docs/attack-surface.md
```

**Structure Decision**: one feature folder for the slideshow; everything else is a small change where the thing already lives.

## Close-out (at pull request time)

- **#15**: closed by the pull request (`Closes #15`).
- **#14** (photo filter) is closed: no comment.
- No other open issue is partly settled. Check the open issue list again when the pull request opens.

## Complexity Tracking

No violations.
