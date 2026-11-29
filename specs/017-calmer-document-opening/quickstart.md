# Quickstart: Calmer Document Opening

How to check 017 works. The automated checks are merge gates. The native dialog's screenshots (M1) are taken by hand for the pull request, since nothing automated can show that dialog (research.md §4).

Run every command from the repository root, inside the dev container (`scripts/dev-container.sh ...`) unless a step names the macOS VM or the Windows VM.

## Automated

| What | Command | Expect |
|---|---|---|
| The text, its kind, the counts, the export unchanged (017 US2, US3, FR-006 to FR-010, SC-002) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^open_document_test::/) \| test(/^chosen_paths_test::/)'` | all pass |
| When consent is asked, unchanged (017 SC-004) | the same run: the once-per-session, lock, decline and setting tests | all pass, unchanged |
| The row and its menu, every row type under both settings, keyboard (017 US1, SC-001, SC-003) | `npx vitest run src/features/media/DocumentList.test.tsx` | all pass |
| The journeys in the real app (017 US1 to US3) | `npm run build && npm run test:e2e -- --spec e2e/specs/document-open-setting.e2e.ts --spec e2e/specs/document-open-elsewhere.e2e.ts --spec e2e/specs/document-preview.e2e.ts` | all pass |
| The specs that open documents through the row | `npm run test:e2e -- --spec e2e/specs/photos-documents.e2e.ts --spec e2e/specs/databases.e2e.ts` | all pass |
| The row before and after, and its open menu (contracts/ui-document-opening.md §3) | `npm run build && npm run screenshots` on `main` and on this branch, on each OS ([screenshots.md](../../docs/development/screenshots.md)) | the record page's document list; after: the "Purchase receipt.pdf" row's menu open |

## Manual

### Setup

1. Build the dialog example, once per checkout. On Linux, in the dev container: `scripts/dev-container.sh bash -c 'cd src-tauri && cargo build --profile e2e --example consent_dialog --features custom-protocol,e2e'`. On the macOS VM and the Windows VM, run the same `cargo build` in `src-tauri`.
2. For the before shots, build it a second time against `main`'s text. Replace `src-tauri/src/services/consent.rs` with `git show origin/main:src-tauri/src/services/consent.rs`, build, copy the binary (`src-tauri/target/e2e/examples/consent_dialog`, `.exe` on Windows) to a name ending `-before`, then restore the file with `git checkout -- src-tauri/src/services/consent.rs`.
3. Run each binary with a throwaway home: on Linux, under `xvfb-run` with `HOME` and every `XDG_*` folder in a new temporary folder, as `scripts/window-controls-check.sh` does; on macOS, with `HOME` in a new temporary folder; on Windows, as it is (the example puts its web view's data under its `--scratch` folder).

No database, setting or passphrase is used: the example shows only the dialog.

### M1. The native confirmation on each OS

Repeat on Linux (the dev container), the macOS VM and the Windows VM, with the before and the after binary.

1. Run `consent_dialog document --scratch <new temporary folder>`.
2. Expect a dialog over a blank window, titled "Open “Purchase receipt.pdf” in another app?". After: an informational dialog with 017 FR-006's two sentences. Before: a warning dialog with the four bullets.
3. Capture the dialog's window alone, not the screen: on macOS `screencapture -l <window id>`, on Windows the dialog window's bounds, and on Linux `import -window <window id>`. Save it as `after-consent-document-<os>.png` (or `before-…`).
4. Press Escape. Expect the example to print `answer: Cancel` and exit.
5. Repeat steps 1 to 4 with `document-first` (expect, after, the line "You won't be asked again until this database is closed or locked.") and `setting` (title "Open documents in another app?", after, 017 FR-008's text).
6. Repeat steps 1 to 4 with `export`. Expect the same warning dialog before and after ("Export to a folder that may be on another computer?", 017 FR-010).
