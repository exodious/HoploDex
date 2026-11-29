---

description: "Tasks for 017 calmer document opening"
---

# Tasks: Calmer Document Opening

**Input**: Design documents from `specs/017-calmer-document-opening/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ui-document-opening.md, quickstart.md

**Tests**: The constitution's Testing Standards principle is NON-NEGOTIABLE. Every user story's test tasks come first and are expected to fail, then the implementation makes them pass. Each runs at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story. 007's tests of when the confirmation is asked stay as they are and must keep passing (SC-004).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1, US2, US3)
- In this file, bare IDs (FR-001, US1, T012) mean 017's. In code, comments and test names, cite them as `017 FR-001`, `017 US1-2`, `017 T012`, `017 research.md §3`; `npm test` fails on a bare one
- Work that must be built, tested or run on a specific platform gets one task per platform

---

## Phase 1: Setup (the before shots)

**Purpose**: Before anything changes, take the before shots: the screenshot walk shows the row, and the dialog example shows the native confirmation. This branch's code is still `origin/main`'s.

- [x] T001 Write the dialog example in src-tauri/examples/consent_dialog.rs (research.md §4):
  - It opens an incognito, blank main window titled "HoploDex consent dialog", 900×600. On Windows its web view's data folder is under `--scratch`, as `window_controls_check.rs` does.
  - It takes one argument, `document`, `document-first`, `setting` or `export`, and builds that `ConsentRequest`: "Purchase receipt.pdf" of kind "PDF"; or `Setting`; or `NetworkExport` to a folder named "Shared drive" with 3 records.
  - It shows that request through `hoplodex_lib::services::consent::DialogConsent`, prints `title: …` before showing and `answer: Open|Cancel` after, then exits.
  - It reads and writes no database, setting or keyring. Its header comment says how to build and run it (quickstart.md Setup).
  - It uses only the API `origin/main` already has, so the same file builds against the before text.
- [x] T002 On Linux (the dev container), take the before shots into e2e/screenshots-out/before:
  - `npm run build && npm run screenshots`, keeping the record page's document-list shots;
  - quickstart.md M1 with the example built on this tree (still `origin/main`'s `consent.rs`): `document`, `document-first`, `setting`, `export`.
- [x] T003 [P] On macOS (the VM, under its lock, in the task's folder), take the same before shots: the screenshot walk's document-list shots, and quickstart.md M1 with the example built on `origin/main`'s `consent.rs`.
- [x] T004 [P] On Windows (the VM, under its lock, in the task's folder), take the same before shots: the screenshot walk's document-list shots, and quickstart.md M1 with the example built on `origin/main`'s `consent.rs`.

---

## Phase 2: Foundational

**Purpose**: The E2E helper every story's specs use to reach the row's actions.

- [x] T005 Replace `clickRowButton` with `chooseRowAction(documentName, item)` in e2e/support/documentPreview.ts (research.md §6):
  - It opens the row's menu with `openMenu('button[aria-label="More actions for <name>"]')` from e2e/support/ui.ts.
  - It finds the `[role="menuitem"]` whose text starts with `item`, and fails if it is missing or has `aria-disabled="true"`. Then it clicks it and settles.
  - Export a `rowMenuItems(documentName)` too. It returns each item's text and whether it is unavailable, then closes the menu with Escape.

**Checkpoint**: the helper exists. Specs that use it fail until US1's menu is built.

---

## Phase 3: User Story 1 - Open a document from its row without a crowd of controls (Priority: P1) 🎯 MVP

**Goal**: Each row has its name, a "More actions for {name}" menu holding "Preview" and "Open in another app…", and delete (FR-001 to FR-005).

**Independent Test**: Under each setting, every row type has exactly three controls, and both ways of opening are reachable from the row by mouse and by keyboard (SC-001, SC-003).

### Tests for User Story 1

> Write these first, and check they fail before T008.

- [x] T006 [P] [US1] Vitest in src/features/media/DocumentList.test.tsx. The existing row-button tests move to the menu: the "Preview" button tests and the `describe("DocumentList: Open in another app…")` block. Each is cited `017 US1-n`. Under both settings (`"preview"` and `"external"`), for each row type:
  - **The matrix** (a previewable PDF, a TIFF, a text document, a Word document, a PDF with `previewAvailable: false`, and a pre-007 JPEG with `openable: false`):
    - the row has exactly the name, "More actions for {name}" and "Delete {name}" (US1-1 to US1-6, SC-001);
    - the menu's items, in order: "Preview" only where `previewKind` is set, then "Open in another app…";
    - the unavailable ones (`aria-disabled`) with their notes, "PDFs can't be previewed on this computer." and "This can't be opened: it is not a document type." (FR-003);
    - the meta line, unchanged (FR-004).
  - **Choosing**: "Preview" opens the viewer and calls no `open_document`. "Open in another app…" calls `open_document` once (US1-2, US1-4). The name still follows the setting (US1-1, US1-3).
  - **Keyboard** (FR-005, US1-7): Tab reaches the name, the menu's button and delete. Enter, Space or ↓ on the menu's button opens the menu on its first item that can be used; ↓ skips an unavailable item; Enter chooses; Escape closes with focus back on the menu's button.
  - **Busy**: the menu's button is `aria-busy` while `open_document` is pending, from the menu or from the name with "Open in another app" set.
- [x] T007 [P] [US1] The E2E journey, `describe("017 US1 - Open a document from its row without a crowd of controls")`, in e2e/specs/document-open-setting.e2e.ts. On the Glock 19 Gen5:
  - With "Preview in HoploDex": every row has three controls, and each row's menu button and delete button are on the name's line (SC-001). Focus "More actions for Purchase receipt.pdf" and press Enter, ↓ and Enter to choose "Open in another app…". The consent log gains one line for "Purchase receipt.pdf".
  - With "Open in another app": choose "Preview" from the PDF's menu. The viewer opens and the consent log gains nothing.
  - Also, in e2e/specs/document-preview.e2e.ts's PDF-preview-off test, beside its meta-line check: `rowMenuItems("Purchase receipt.pdf")` shows "Preview" unavailable and "Open in another app…" available.

### Implementation for User Story 1

- [x] T008 [US1] Build the row's menu in src/features/media/DocumentList.tsx (contracts/ui-document-opening.md §1):
  - Replace the "Preview" and "Open in another app…" buttons with `<Menu align="end" trigger={<Button variant="ghost" size="sm" icon="more" aria-label={`More actions for ${name}`} pending={opening === doc.id} />}>`.
  - The menu holds a `MenuItem icon="eye"` "Preview" when `previewKind !== null` (`disabled` and `note={PDF_OFF}` when `!previewAvailable`), and a `MenuItem icon="open"` "Open in another app…" (`disabled` and `note={NOT_OPENABLE}` when `!openable`).
  - Update the comment above `nameOpensExternally` to cite 017 FR-001, FR-002.
  - In src/features/media/media.css, update `.hd-doc`'s wrap comment: two icon buttons now fit beside the name, and the row still wraps in a narrower column.
- [x] T009 [US1] Move every spec that pressed the row's buttons to `chooseRowAction`:
  - e2e/specs/document-open-elsewhere.e2e.ts, e2e/specs/document-open-setting.e2e.ts and e2e/specs/flatpak.e2e.ts (`clickRowButton`);
  - e2e/specs/photos-documents.e2e.ts (`clickButton("Open in another app…")` on "receipt.pdf") and e2e/specs/databases.e2e.ts (on the planted document's row).

  Keep each test's consent and opened-log counts as they are (SC-004).
- [x] T010 [US1] In e2e/screenshots/screens.e2e.ts, add the shot of the "Purchase receipt.pdf" row's menu open, after the record page's document-list shot (contracts/ui-document-opening.md §3). Open the menu with `openMenu`, take the shot, then press Escape.

**Checkpoint**: US1 works: T006 and T007 pass, and the specs T009 moves still pass.

---

## Phase 4: User Story 2 - A short, calm confirmation before opening in another app (Priority: P1)

**Goal**: The per-document confirmation says 007 FR-009's (a) and (d) in two sentences, as an informational dialog (FR-006, FR-007, FR-009).

**Independent Test**: The dialog's text is FR-006's word for word, at most 60 words. It is informational, and it is asked exactly when it was.

### Tests for User Story 2

- [x] T011 [P] [US2] Rust tests in src-tauri/tests/open_document_test.rs. Rewrite `the_text_for_a_document_is_the_contracts_word_for_word` (drop `FOUR_CONSEQUENCES`) to cover US2-1 and US2-3:
  - the title, unchanged;
  - the body exactly "HoploDex will put a copy of this document on this computer, where other apps can read it, and open it in the app this computer uses for Word documents.\n\nHoploDex deletes its copy when this database is closed or locked, so changes saved to it aren't kept.";
  - with `first_of_session_with_external`, that body plus "\n\nYou won't be asked again until this database is closed or locked.";
  - none of "unprotected", "internet", "recent-files" or "cloud" (FR-006).

  Add tests for:
  - the kind in a sentence: "Plain text" becomes "plain text", "Spreadsheet" becomes "spreadsheet", and "PDF", "Word" and "OpenDocument text" keep their case;
  - at most 60 whitespace-separated words for every document type's label with the session's line (SC-002);
  - `dialog_kind()` being `MessageDialogKind::Info` (FR-007, US2-4).
- [x] T012 [P] [US2] E2E, `describe("017 US2 - A short, calm confirmation before opening in another app")`, in e2e/specs/document-open-elsewhere.e2e.ts. Choosing "Open in another app…" for "Purchase receipt.pdf" logs one consent line. The line is the title followed by FR-006's two sentences for "PDF" documents, with the line breaks as spaces (the log's form). The existing 007 US2 cancel test still shows nothing written and nothing started.

### Implementation for User Story 2

- [x] T013 [US2] In src-tauri/src/services/consent.rs (research.md §2, §3):
  - Remove `CONSEQUENCES`. Build `Document`'s body from FR-006's two sentences with a private `kind_in_sentence`, which follows the rule of `kindInSentence` in src/features/media/documentKind.ts.
  - Add `pub fn dialog_kind(&self) -> MessageDialogKind`: `Info` for `Document` and `Setting`, `Warning` for `NetworkExport`. Use it in `DialogConsent::ask` in place of the fixed `Warning`.
  - Update the module's and `DialogConsent`'s doc comments, citing 017 FR-006, FR-007.

**Checkpoint**: US2's tests pass. The once-per-session and decline tests pass unchanged.

---

## Phase 5: User Story 3 - Choosing the setting asks with the same short wording (Priority: P2)

**Goal**: The setting's confirmation shares FR-006's wording, adding only its scope and when the user is asked (FR-008). The export confirmation is unchanged (FR-010).

**Independent Test**: The setting's dialog text is FR-008's word for word, at most 70 words, and informational. The export's is unchanged and still a warning.

### Tests for User Story 3

- [x] T014 [P] [US3] Rust tests. In src-tauri/tests/open_document_test.rs, rewrite `the_text_for_the_setting_is_the_contracts_word_for_word` (US3-1). Its body must be exactly "Each document you open will be copied to this computer, where other apps can read it, and opened in the app this computer uses for its type. HoploDex deletes its copies when the database is closed or locked, so changes saved to them aren't kept.\n\nThis applies to every database on this computer. You'll be asked once each time a database is opened or unlocked.", with at most 70 words (SC-002), and `dialog_kind()` must be `Info`. In src-tauri/tests/chosen_paths_test.rs, the export confirmation's existing test also checks `dialog_kind()` is `Warning` and the body is unchanged (FR-010).
- [x] T015 [P] [US3] E2E, `describe("017 US3 - Choosing the setting asks with the same short wording")`, in e2e/specs/document-open-setting.e2e.ts. Changing "Open documents" to "Open in another app" logs one consent line, "Open documents in another app?" followed by FR-008's text. Cancelling keeps "Preview in HoploDex" (US3-2, as the 007 US3 test does).

### Implementation for User Story 3

- [x] T016 [US3] In src-tauri/src/services/consent.rs, build `Setting`'s body from FR-008's text, with the same sentences as `Document`'s where they are shared. `NetworkExport`'s body and label stay as they are (depends on T013: same file).

**Checkpoint**: All three stories work, and the 007 tests of when the confirmation is asked pass unchanged.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [x] T017 [P] Add one-line `_Amended by [spec 017](../017-calmer-document-opening/spec.md): …_` notes in specs/007-document-preview/spec.md beside:
  - FR-008 (from the row's menu, and an informational dialog);
  - FR-009 (the dialog says only (a) and (d); (b) and (c) are no longer said anywhere);
  - FR-012 (the setting's dialog uses 017 FR-008's wording);
  - FR-013 ("one choice away" restated by 017 FR-001 to FR-003);
  - US2's narrative and US2-1;
  - US3's narrative, US3-2, US3-3 and US3-5.

  Add the same kind of note in specs/007-document-preview/contracts/ui-document-preview.md beside §1's items 3 and 4 and at §4, linking to ../../017-calmer-document-opening/contracts/ui-document-opening.md.
- [x] T018 [P] Add a "The native confirmation" subsection to docs/development/screenshots.md: the example (`consent_dialog`), its build and throwaway-home run, and capturing only the dialog's window on each OS. Check docs/architecture/models-and-services.md's `consent` line is still accurate.
- [x] T019 Confirm docs/attack-surface.md is unchanged (research.md §5): `npm test` runs `scripts/attack-surface.mjs` and `scripts/citations.mjs`, and must pass with no edit to it.
- [x] T020 On Linux (the dev container), run the whole gate: `npm run lint`, the Rust format check and clippy as docs/development/lint.md says, `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf`, `npm test`, `npm run build && npm run test:e2e`, and the dependency and license audit.
- [x] T021 On Linux (the dev container), take the after shots into e2e/screenshots-out/after: the screenshot walk's document-list shots and the new menu shot, and quickstart.md M1 with this branch's example.
- [x] T022 [P] On macOS (the VM, under its lock, in the task's folder), run `cargo nextest` for `open_document_test` and `chosen_paths_test`, `npx vitest run src/features/media/DocumentList.test.tsx`, and the E2E specs quickstart.md names. Then take the after shots: the walk's document-list and menu shots, and M1.
- [x] T023 [P] On Windows (the VM, under its lock, in the task's folder), do the same as T022.
- [x] T024 Push the before and after shots to `evidence/017-calmer-document-opening-screenshots` (docs/development/screenshots.md), and write the PR description's `## Screenshots` section: the row on each OS, and the native confirmation on each OS, before and after.
- [ ] T025 At pull request time, do plan.md's Close-out: check #118's state, and if it is open, post its note.

---

## Dependencies & Execution Order

- **Setup (T001 to T004)**: first, while the code is still `origin/main`'s. T002 to T004 need T001. T003 and T004 run on the VMs while the next phases go on locally.
- **Foundational (T005)**: before the E2E tasks T007, T009, T012 and T015.
- **US1 (T006 to T010)**: T006 and T007 first, then T008, then T009 and T010.
- **US2 (T011 to T013)** and **US3 (T014 to T016)** touch only Rust and E2E text checks, so they are independent of US1, except that their E2E specs reach the action through US1's menu. T013 comes before T016 (the same file).
- **Polish (T017 to T025)**: after the stories. T021 to T023 need the implementation done. T024 needs T002 to T004 and T021 to T023.

## Parallel Example

```bash
# Tests first, in parallel (different files):
Task: "T006 Vitest matrix in src/features/media/DocumentList.test.tsx"
Task: "T011 Rust text tests in src-tauri/tests/open_document_test.rs"
Task: "T007 E2E 017 US1 journey in e2e/specs/document-open-setting.e2e.ts"
# Then T008 (DocumentList.tsx) and T013/T016 (consent.rs) in parallel.
```

## Implementation Strategy

1. Take the before shots (Phase 1) while the code is `origin/main`'s, with the VMs running in the background.
2. US1 is the MVP: the row's menu, with every existing spec moved to it.
3. US2 and US3 change `consent.rs`'s text and kind together.
4. Polish: the 007 notes, the docs, the whole gate, and the after shots on each OS.
