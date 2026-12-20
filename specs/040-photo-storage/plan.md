# Implementation Plan: How a Database Stores Photos

**Date**: 2026-12-10 | **Spec**: [spec.md](spec.md)

## Summary

The database gains two settings, photo size and the details answer, both empty until chosen. While either is empty the backend refuses to add a photo (`PHOTO_STORAGE_UNDECIDED`); the page shows the question, saves the answers with the new `update_photo_settings` command and sends the add again. Adding a photo then makes what is stored from what was picked: the video is cut off, details are cut or blanked in the file's own structure without re-compressing, and under "Smaller copies" a photo over a limit is re-encoded. Thumbnails are turned upright.

## Technical Context

**Language/Version**: Rust (backend), TypeScript and React 18 (page)

**Primary Dependencies**: `image` for resizing and JPEG encoding; `flate2`, already in the dependency tree, becomes a direct one to inflate a PNG's compressed text and compute chunk checksums

**Storage**: one migration step adds two nullable columns to `collection_settings` ([data-model.md](data-model.md)). The step is `0013_photo_storage`: `0012_incremental_reclaim` belongs to #417

**Testing**: `cargo nextest` on a real SQLCipher database, Vitest, WebdriverIO E2E

**Target Platform**: Linux (packages and Flatpak), macOS, Windows

**Performance Goals**: constitution's actions ≤ 1 s; adding a photo measured with the downscale (spec SC-004)

**Constraints**: photos up to 15 MiB and the existing pixel limits; decodes one at a time and without holding the session; declined originals and removed details only in memory (spec FR-022)

**Scale/Scope**: one dialog, one settings group, one new command, one new service module

## Constitution Check

- **Code quality**: the file rewriting is one module beside the photo model; the question reuses `Dialog` and `ChoiceCards`. No crate new to the build. Pass.
- **Testing**: the tests are written first and fail ([Test Levels](#test-levels)). Pass.
- **UX consistency**: shared dialog, radio cards, badge and buttons; one Enter rule (#44): the question is a form with a submit button; the new screens join the screenshot walk. Pass.
- **Performance**: the only new work is on adding a photo; measured against the 1 s budget in `performance_test.rs`. Pass, subject to that measurement.
- **Security and data handling**: the details answer removes data before it is stored; nothing declined is written anywhere; the parsing added runs on untrusted image bytes in the app process, bounded as decoding is ([research.md](research.md) §10). Pass.

**Attack surface** (`docs/attack-surface.md`): `untrusted-images` changes (the new code that walks and rewrites JPEG and PNG files, a new **Code** path and **Ask** questions); `ipc-commands` changes (the scoped `update_photo_settings` is added; `add_photo` and `add_photo_from_path` can refuse for a missing answer). The reasoning stays in [research.md](research.md).

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `photos-documents.e2e.ts`, `describe("040 US1 - …")`: a new database, drop a photo, answer the question, the photo appears; Database settings shows the answers and changes one | none | US1-1 to 5: Rust (`photo_storage_test.rs`) and Vitest (`PhotoStorageQuestion.test.tsx`) |
| US2 | in the US1 journey | none | US2-1 to 5: Rust |
| US3 | in the US1 journey | none: what is stored is decided and tested in Rust | US3-1 to 5: Rust |
| US4 | none | none | US4-1 to 3: Rust |
| US5 | in the US1 journey | none | US5-1 to 3: Vitest (`DatabaseSettingsDialog.photos.test.tsx`, `PhotoStorageQuestion.test.tsx`) and Rust |

_Amended 2026-12-19: each story now has a journey of its own in `photos-documents.e2e.ts`, `describe("040 US1 - …")` to `describe("040 US5 - …")`, so the table's US2 to US5 rows and the paragraph below no longer apply, and the US1 journey no longer changes an answer in Database settings (the US5 journey does)._

One E2E journey covers the stories, as the approved test plan has it, rather than one per story: what differs between stories is what the backend stores, which the Rust tests show more cheaply. The upgrade is in `release_upgrade_test.rs`.

## Project Structure

```text
specs/040-photo-storage/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  tasks.md
├── contracts/tauri-commands.md
└── checklists/requirements.md

src-tauri/
├── core/src/db/migrations/0013_photo_storage.sql, core/src/db/mod.rs
├── core/src/models/database.rs     # PhotoSize, PhotoDetails, settings and input
├── core/src/models/photo.rs        # upright thumbnails
├── core/src/services/photo_files.rs  # new: the still, its details, the smaller copy
├── core/src/commands/photos.rs     # refuse undecided; store what the answers say
├── core/src/commands/databases.rs  # read and update the answers
├── src/commands/databases.rs, src/commands_list.rs, src/main.rs, permissions/ (generated)
├── examples/                       # seed and fixtures answer before adding photos
└── tests/photo_storage_test.rs, release_upgrade_test.rs, performance_test.rs

src/
├── features/media/                 # PhotoStorageQuestion.tsx (new), PhotoGallery.tsx
└── features/databases/             # DatabaseSettingsDialog.tsx, databasesService.ts, types.ts

e2e/specs/photos-documents.e2e.ts, e2e/support/, e2e/screenshots/screens.e2e.ts
docs/architecture/, docs/attack-surface.md
```

**Structure Decision**: the file rewriting gets its own service module; everything else is a change where the thing already lives.

## Close-out (at pull request time)

- **#418**: closed by the pull request (`Closes #418`).
- No other open issue is partly settled. Check the open issue list again when the pull request opens.

## Complexity Tracking

No violations.
