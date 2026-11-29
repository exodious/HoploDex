# Implementation Plan: Documents on an Insurance Policy

**Branch**: `fm/hoplodex-118-policy-documents` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/019-policy-documents/spec.md`

## Summary

A policy gets a Documents section on its own page, the same list, rows, viewer and dialogs a firearm has (007, 017). It goes in a column beside the policy card (owner's D1 B). In the backend, documents get an owner type of their own, `DocumentOwner` (firearm, accessory or policy), and `RecordRef` keeps its two kinds ([research.md §1](research.md)). `document_attachments` is rebuilt by the first upgrade step after 0.1.0, which adds `policy_id` (cascade on delete) and an exactly-one-of-three owner check ([§2](research.md)). Deleting a policy takes its documents and wipes them from the file. The delete dialog says how many go, only when there are some (owner's D2 A). Search and export are unchanged (owner's D3 A and D4 A): a policy's documents make no record match, and export writes no documents yet, with #290 (an Insurance page search) and #291 (exporting documents for every record) as their own issues ([§5](research.md), [§6](research.md)).

## Technical Context

**Language/Version**: Rust 1.97 (backend), TypeScript 5 with React 18 (frontend)

**Primary Dependencies**: Tauri 2, rusqlite with SQLCipher, serde. No new dependency.

**Storage**: The encrypted SQLite database. `document_attachments` is rebuilt by the upgrade step `0004_policy_documents`.

**Testing**: `cargo test` integration tests on real databases (no mocks), Vitest with jsdom, WebdriverIO E2E against the built app, and the screenshot walk

**Target Platform**: Linux (deb, AppImage, Flatpak), macOS, Windows

**Project Type**: Desktop app (Tauri: Rust backend, React web view)

**Performance Goals**: Search ≤500 ms and actions ≤1 s at 10,000 items. A policy's documents are listed through a new partial index on `policy_id`. A policy deleted with documents vacuums, as a firearm's delete does today, within the same budget.

**Constraints**: The upgrade step is pure SQL in the runner's single transaction, with a backup first (009). 007's controls are unchanged. No log line names a document or policy.

**Scale/Scope**: Up to 50 documents per policy. One schema step, about 4 Rust modules, 4 frontend components, and tests at three levels.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code quality**: reuses `DocumentList`, the document `ops`, the attachment helpers and the rebuild pattern. The one new type replaces nothing and widens nothing that shouldn't take a policy. **Pass.**
- **II. Testing (non-negotiable)**: every acceptance scenario has a test at the cheapest level that shows it (Test Levels below). The upgrade is tested against the stored 0.1.0 and 0.1.1 databases. Secure deletion is tested on the raw file. **Pass.**
- **III. UX consistency**: the same document list, rows, menu, viewer and dialogs. The record pages' grid. The delete dialog's new line uses the dialog's existing note style. Wording that names the owner says "policy". The screenshot walk covers the policy page and its delete dialog. **Pass.**
- **IV. Performance**: an indexed list per policy, and no new search work (D3 A). The delete with vacuum is as a firearm's. **Pass**, noted in the PR.
- **V. Privacy**: documents stay inside the encrypted file. Nothing new leaves it: no export (D4 A, #291), and the copy for another app is 007's, after the OS's consent. Deleted documents are wiped. **Pass.**
- **Security and data handling**: backup before the upgrade and the rebuild through the runner (009). Foreign keys and the link check after it. `secure_delete` plus the index merge and `VACUUM` on deletion. Owner kinds are checked in Rust as an enum plus an existing row. **Pass.**

**Attack surface** (`docs/attack-surface.md`): there are no new commands, paths outside existing globs or Cargo features. The wording changes in `ipc-commands` (the `owner` argument's `policy` kind), `plaintext-lifetime` (a deleted policy's documents) and `database-files` (the first post-release step is a table rebuild) ([research.md §10](research.md)). The list is updated in this feature's PR.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `photos-documents.e2e.ts`, `019 US1`: on a policy's page (the policy added through the Insurance page in a database of the file's own), attach a PDF by the chooser and a text file by a native drop, see a dropped photo refused, preview the text file in the viewer, open the PDF in another app through the native consent seam and check its copy, and delete the text file | None beyond the journey: the viewer and the consent seam are the same as a record's, which `document-preview.e2e.ts` and `document-open-elsewhere.e2e.ts` cover, and a policy's preview and copy are walked in the journey. | US1-1, US1-4, US1-7 (note), US1-9 → Vitest (`DocumentList`, `PolicyPage`). US1-2, US1-3, US1-6, US1-7, US1-8 → Rust `document_test.rs`. |
| US2 | `photos-documents.e2e.ts`, `019 US2`: delete that policy from its page, see the documents line, confirm, and check the Insurance page no longer lists it | — (the wipe is a file property, checked in Rust on the raw file) | US2-1, US2-4 → Vitest (`PolicyDeleteDialog`). US2-2 → Rust `policy_deletion_test.rs`. US2-3 → Rust `deletion_wipe_test.rs` (security, on the raw file). |
| US3 | — (the upgrade is a file property; `databases.e2e.ts` already walks the upgrade question with a test step) | — | US3-1, US3-2, US3-3 → Rust `release_upgrade_test.rs` (both stored releases, the declared change, the names index's integrity check, a failure leaves the file unchanged as the runner's existing tests show). The step's rules → `upgrade_steps_test.rs`. |
| US4 | — | — | US4-1 (FR-009) → Rust `fts_search_test.rs`. US4-2 (FR-010) → Rust `export_test.rs`. |

A new E2E file isn't needed: the journeys join the files whose setup they share. The screenshot walk (`e2e/screenshots/screens.e2e.ts`) already shoots the policy page (`10-policy-*`). It now shows the Documents column, and a shot of that policy's delete dialog is added.

## Project Structure

### Documentation (this feature)

```text
specs/019-policy-documents/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md
│   └── ui-policy-documents.md
├── checklists/requirements.md
└── tasks.md            (/speckit-tasks)
```

### Source Code (repository root)

```text
src-tauri/src/db/migrations/0004_policy_documents.sql   # new: the rebuild
src-tauri/src/db/mod.rs                                  # MIGRATIONS gets the step
src-tauri/src/models/record.rs                           # DocumentOwner
src-tauri/src/models/document_attachment.rs              # owner: DocumentOwner, COLUMNS
src-tauri/src/services/attachments.rs                    # helpers take DocumentOwner
src-tauri/src/commands/error.rs                          # attachment_limit_reached(DocumentOwner…)
src-tauri/src/commands/documents.rs                      # ops and commands take DocumentOwner
src-tauri/src/commands/photos.rs                         # passes owner.into()
src-tauri/src/commands/insurance.rs                      # documentCount, reclaim after delete
src-tauri/examples/support/main_collection.rs            # policy documents in the seed
src-tauri/tests/{document,policy_deletion,deletion_wipe,release_upgrade,upgrade_steps,fts_search,export}_test.rs
src/features/media/{types.ts,mediaService.ts,attachmentLimits.ts,DocumentList.tsx}   # DocumentOwner, policy wording
src/features/insurance/{PolicyPage.tsx,PolicyDeleteDialog.tsx,types.ts,insurance.css}
src/features/**/*.test.tsx
e2e/specs/{photos-documents,document-preview,document-open-elsewhere}.e2e.ts
e2e/screenshots/screens.e2e.ts
docs/attack-surface.md; docs/architecture/ (documents' owner and the step)
```

**Structure Decision**: The existing Tauri layout. The backend owns the rule and the schema, and the frontend reuses `DocumentList` on `PolicyPage`.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`), and comment only on an open one.

- **#118**: closed by the PR (`Closes #118`). No comment.
- **#54** (policy import and export), if still open: "Spec 019 (#118) settled the documents question here: policies can now have attached documents, and, like every firearm's and accessory's, an export doesn't write them yet (#291 tracks exporting documents for every record); an import that changes a policy's details keeps its documents." If spec 016 has already merged and closed #54, nothing is posted; 016's spec gets its one-line amendment note in this PR.
- **#290** (search on the Insurance page) and **#291** (export documents): not settled by this PR, no closing reference. If open, post on #291: "Spec 019 (#118) lets policies have documents too; like every record's, export doesn't write them yet, so they're part of this issue." Nothing on #290 unless something here changes what it needs (the names index already holds a policy's document names).
- **#53** (record identifiers): a policy's documents get a `uid` like every document. Nothing changes for the issue, so no comment.
- **#115** (table rebuilds in migrations): check its state. If it's open, post: "The first real rebuild step after 0.1.0 is `0004_policy_documents` (spec 019), which rebuilds `document_attachments` with the runner's support."

## Complexity Tracking

No constitution violations.
