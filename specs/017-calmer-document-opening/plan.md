# Implementation Plan: Calmer Document Opening

**Branch**: `fm/hoplodex-119-calmer-document-opening` | **Date**: 2026-11-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/017-calmer-document-opening/spec.md`

## Summary

- **The row**: each document row keeps its name, which opens the document the way this computer's setting says, and its delete button. Its "Preview" and "Open in another app…" buttons move into a "More actions for {name}" menu, the shared `Menu` the recent-databases list uses (research.md §1).
- **The dialog**: the native confirmation's text shrinks to 007 FR-009's (a) and (d), in two sentences (research.md §2). Opening a document and choosing the setting become informational dialogs, and the export confirmation stays a warning (§3).
- **Unchanged**: when the confirmation is asked, who can answer it, what it names, the commands and the stored data.
- **A dialog example**: `src-tauri/examples/consent_dialog.rs` shows the real dialog in isolation, so it can be screenshotted on each OS (§4).

## Technical Context

**Language/Version**: Rust (edition 2024, the workspace's toolchain); TypeScript 5 with React 18

**Primary Dependencies**: Tauri 2, `tauri-plugin-dialog` 2 (the native message dialog), Radix dropdown menu through `src/components/Menu.tsx`. No new dependency.

**Storage**: none changed (no schema, setting or stored value)

**Testing**: `cargo test` (`src-tauri/tests/open_document_test.rs`, `chosen_paths_test.rs`), Vitest (`DocumentList.test.tsx`), WebdriverIO E2E (`e2e/specs/document-open-*.e2e.ts` and the specs listed in research.md §6), the screenshot walk

**Target Platform**: Linux (GTK 3), macOS, Windows desktop, and the Flatpak

**Project Type**: desktop app (Tauri: Rust backend, React web view)

**Performance Goals**: none new. The menu opens from page state the list already holds (constitution IV's 100 ms feedback).

**Constraints**: the confirmation stays the OS's dialog, from Rust, naming `display_name`'s cleaned and cut stored name; the web view still can't answer it (017 FR-009)

**Scale/Scope**: one component (`DocumentList`), one service (`services::consent`), their tests, one example, and the spec record

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: no new dependency, layer or component. The menu is the shared `Menu`, and the example follows the existing `*_check` examples. PASS.
- **II. Testing**: each story has tests at the levels below. The tests of when consent is asked stay as they are and keep passing (017 SC-004). The example and the E2E runs touch no real data (research.md §4). PASS.
- **III. UX Consistency**: the row's menu is `RecentDatabaseRow`'s pattern: the same trigger, the same accessible-name form and the same items with notes. Confirming a copy leaving the app stays `services::consent`'s native dialog (CLAUDE.md). The screenshot walk gains the open menu. PASS.
- **IV. Performance**: no new work on any path. PASS.
- **V. Privacy**: the dialog still asks before any copy leaves the database, in every case it did. PASS.
- **Security gates**: the per-PR AI review runs before the PR. No persistence change.

**Attack surface** (`docs/attack-surface.md`): unchanged (research.md §5). The `document-copies` entry's question, "Is consent asked by the OS, never by the web view?", still holds. No command, capability or Cargo feature changes, and the example isn't built into the app.

**Post-design re-check**: the contract ([contracts/ui-document-opening.md](contracts/ui-document-opening.md)) adds no component and no command. PASS.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `document-open-setting.e2e.ts`, `describe("017 US1 - Open a document from its row without a crowd of controls")`. Under each setting: the Glock's rows have three controls each. "Open in another app…" is chosen from the PDF's menu by keyboard (focus the menu's button, Enter, arrows, Enter) and asks the native confirmation. "Preview" is chosen from the menu with "Open in another app" set and asks nothing. | `document-preview.e2e.ts`, PDF preview off (already checks the meta line): the PDF's menu shows "Preview" unavailable with its reason, and "Open in another app…" available. This needs the real app's PDF-off state. Every spec that pressed the row's buttons moves to the menu (research.md §6). | Vitest: US1-1 to US1-7 for each row type (previewable PDF, TIFF and text; a Word document; a PDF with preview off; a pre-007 file that isn't a document type) under both settings: the controls, the items, their order and notes, keyboard use, the trigger's `pending`, and focus back on the trigger (017 FR-001 to FR-005, SC-001, SC-003). |
| US2 | `document-open-elsewhere.e2e.ts`: the 007 US2 tests choose "Open in another app…" from the menu. The consent log's line for the PDF is 017 FR-006's text, and cancelling writes and starts nothing (as before). | The consent count tests (asked every time with "Preview in HoploDex", once per session with "Open in another app", again after a lock) keep their counts through the menu (017 SC-004). | Rust: US2-1, US2-3 and US2-4 in `open_document_test.rs`: the text word for word, the session's line, the kind in a sentence ("plain text", "Word", "PDF", "spreadsheet"), at most 60 words (SC-002), `dialog_kind()` informational (FR-007). US2-2 is the existing decline tests. |
| US3 | `document-open-setting.e2e.ts`, the 007 US3 test that changes the setting: its consent line is now 017 FR-008's text. | — | Rust: US3-1 the text word for word, at most 70 words, informational. US3-2 and US3-3 are the existing setting tests. `chosen_paths_test.rs`: the export confirmation's text and its warning kind are unchanged (FR-010). |

The native dialog itself is shown only by the example, by hand, on each OS, for the pull request (quickstart.md, research.md §4).

## Project Structure

### Documentation (this feature)

```text
specs/017-calmer-document-opening/
├── spec.md
├── plan.md                         # this file
├── research.md
├── data-model.md                   # no stored data changes
├── quickstart.md
├── contracts/
│   └── ui-document-opening.md      # the row and the native confirmation
├── checklists/requirements.md
└── tasks.md                        # /speckit-tasks
```

### Source Code

```text
src-tauri/src/services/consent.rs           # the text, kind_in_sentence, dialog_kind
src-tauri/tests/open_document_test.rs       # the text, counts, kind
src-tauri/tests/chosen_paths_test.rs        # the export confirmation unchanged
src-tauri/examples/consent_dialog.rs        # new: the real dialog for screenshots
src/features/media/DocumentList.tsx         # the row's menu
src/features/media/DocumentList.test.tsx
src/features/media/media.css                # the row's wrap comment
e2e/support/documentPreview.ts              # chooseRowAction replaces clickRowButton
e2e/specs/document-open-setting.e2e.ts      # 017 US1, US3
e2e/specs/document-open-elsewhere.e2e.ts    # 017 US2
e2e/specs/document-preview.e2e.ts           # the PDF-off row's menu
e2e/specs/photos-documents.e2e.ts, databases.e2e.ts, flatpak.e2e.ts   # through the menu
e2e/screenshots/screens.e2e.ts              # the row's menu, open
docs/development/screenshots.md             # the native confirmation's shots
specs/007-document-preview/spec.md, contracts/ui-document-preview.md  # _Amended by_ notes
```

**Structure Decision**: the existing layout. The row stays in `DocumentList.tsx`, and the text stays in `services::consent`, where 007 put them.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`), and comment only on an open one.

- **#118** (attach documents to an insurance policy, open): its "Reuse 007 unchanged" question names the consent before opening in another app and the document list. Post: "Spec 017 (#119) changed what a policy's documents section would reuse. Each document row now has its name, a 'More actions' menu holding 'Preview' and 'Open in another app…', and delete. The confirmation before opening in another app is now a short informational dialog. When it is asked is unchanged."
- **#13** (007's issue, whose review raised the finding on HTML and SVG opened in another app) is closed: no comment. The controls that answered the finding stay (research.md §2).

## Complexity Tracking

None.
