# Research: Calmer Document Opening

Spec: [spec.md](spec.md). The owner's choices, with the options they were chosen from, are in spec.md's Clarifications. This file records the technical decisions that follow from them.

## §1 The row's menu

**Decision**: The row's "Preview" and "Open in another app…" buttons become items of the shared `Menu` (`src/components/Menu.tsx`, Radix's dropdown menu), opened by a ghost icon button with the `more` icon and the accessible name "More actions for {name}", aligned to its end. It is the same trigger `RecentDatabaseRow` uses ("More actions for {database}"), so nothing new is added to the design system (constitution III).

- **Items**: "Preview" (`eye` icon), only when `previewKind` is set, as the button was; then "Open in another app…" (`open` icon), always. The order is the same under either setting, so the setting changes only what the name does.
- **Unavailable items** use `MenuItem`'s `disabled` and `note`, the note being the sentence the disabled button had as its `title`:
  - "Preview" while `previewAvailable` is `false`: "PDFs can't be previewed on this computer."
  - "Open in another app…" while `openable` is `false`: "This can't be opened: it is not a document type."

  A `title` is shown only on hover, so the note puts the reason in view for everyone. Radix skips disabled items in arrow-key movement. The row's meta line already says the same reason ("can't be previewed on this computer", "can't be opened: not a document type"), and a screen reader reads it with the row (017 FR-004, FR-005).
- **Busy state**: while `open_document` waits on the native dialog, the menu's button shows `pending`, as the "Open in another app…" button did. That button also showed `pending` when the name started the open, so the row's busy state is unchanged.
- **Focus**: when the menu closes, focus returns to its button, unless the chosen item moved it (the viewer's dialog). The viewer is opened from a menu item, so when it closes it returns focus to the menu's button: `currentOpener` (`src/components/placeFocus.ts`, #114) already finds the button behind a menu item.
- **The name** keeps its element and class (`button.hd-doc__name`, or the plain-text `span` when the setting is "Open in another app" and the document can't be opened). E2E specs and the screenshot walk find rows by it.

**Rationale**: It is the owner's choice (D1 C). The shared menu provides its roles, arrow-key movement, Escape and focus return, which 017 FR-005 asks for, and it has been tested since 003.

**Alternatives considered**: a new row-menu component (rejected: the shared one already does this); hiding the menu's button on a row with nothing to open (rejected: 017 FR-003 wants the reason shown, and each row keeps the same three controls, 017 SC-001).

## §2 The confirmation's text

**Decision**: `services::consent` drops `CONSEQUENCES` and builds the two sentences of 017 FR-006 and FR-008 word for word. The title, the buttons, `display_name` and `NAME_LIMIT` stay as they are.

- **Per document**: "HoploDex will put a copy of this document on this computer, where other apps can read it, and open it in the app this computer uses for {kind} documents." A blank line, then "HoploDex deletes its copy when this database is closed or locked, so changes saved to it aren't kept." With `first_of_session_with_external`, a blank line and "You won't be asked again until this database is closed or locked." follow, as today.
- **The setting**: "Each document you open will be copied to this computer, where other apps can read it, and opened in the app this computer uses for its type. HoploDex deletes its copies when the database is closed or locked, so changes saved to them aren't kept." A blank line, then "This applies to every database on this computer. You'll be asked once each time a database is opened or unlocked."
- **The export confirmation** (`NetworkExport`) is unchanged (017 FR-010).

**Kind in the sentence**: `{kind}` is lower-cased by the rule 007 already set for the page (007 contracts/ui-document-preview.md §3, "Kind in a sentence", and `kindInSentence` in `src/features/media/documentKind.ts`). "Plain text" and "Spreadsheet" become "plain text" and "spreadsheet". The acronyms (PDF, TIFF, CSV, RTF), the OpenDocument names and the product name Word keep their case. A private `kind_in_sentence` in `consent.rs` follows the same rule. Today's dialog says "for Plain text documents".

**Word counts** (017 SC-002, counted as whitespace-separated words): per document 47 words, 59 with the session's line, one more for a two-word kind ("plain text", 60); the setting 65. The tests pin the limits (60 and 70) as well as the text.

**Rationale**: 007 FR-009's (a) and (d) are what is specific to HoploDex: a copy exists outside the database, and it goes away with the user's edits. (b) and (c) are true of any file opened in any app, and the owner chose not to say them anywhere new (D3 C).

**Security**: (c) was part of 007's answer to #13's finding on HTML and SVG that loaded remote content once opened in another app. The controls that closed it stay: 007 FR-016 refuses those types when attached, and FR-017 refuses them again, by content, when opened. Office files with outside links or embedded objects are refused as well. Dropping the sentence removes a warning, not a control. Who can answer the dialog, what it names and when it is asked don't change, so `docs/attack-surface.md` is unchanged (§5).

## §3 The dialog's kind

**Decision**: `ConsentRequest::dialog_kind()` returns `MessageDialogKind::Info` for `Document` and `Setting`, and `MessageDialogKind::Warning` for `NetworkExport`. `DialogConsent` passes it to the builder in place of the fixed `Warning`.

How each OS draws it (tauri-plugin-dialog 2 on rfd):
- **Windows**: TaskDialog's information icon in place of the warning triangle.
- **macOS**: NSAlert's informational style, which draws the app icon just as the warning style does, so there is no visible change.
- **Linux**: GTK 3's message dialog of type info in place of warning. Recent GTK 3 draws no icon for either type. The PR's screenshots confirm what each OS shows.

**Rationale**: The owner's choice (D4 A), and it matches the calmer text. Keeping the kind in `ConsentRequest`, beside the text, lets the integration tests pin it without showing a dialog.

## §4 Screenshots of the native dialog

The screenshot walk can't show the native dialog: the web view doesn't draw it, and an E2E build answers it through `E2eConsent` without showing it. `scripts/human-testing.sh` also runs an E2E build, which answers "open" without asking. A release build run by hand would use the real data folders, which no session may do (CLAUDE.md).

**Decision**: a small example, `src-tauri/examples/consent_dialog.rs`, alongside the other `*_check` examples. It does this:
- opens a blank, incognito main window. On Windows its web view's data folder is under a scratch folder;
- shows one request through the app's own `DialogConsent`, chosen by an argument (`document`, `document-first`, `setting` or `export`);
- prints the title and then the answer.

It reads and writes no database, settings or keyring. Like `window_controls_check`, it runs with throwaway `HOME` and `XDG_*` folders. For the before shots it is built against `origin/main`'s `consent.rs`, so before and after are the same program. Each shot is taken of the dialog's window alone (macOS: `screencapture -l <window id>`; Windows: the dialog window's bounds; Linux: `import -window <id>` under Xvfb). The steps are in [quickstart.md](quickstart.md), and `docs/development/screenshots.md` says how to take them.

**Alternatives considered**: an environment variable that makes `E2eConsent` show the real dialog (rejected: it changes what an E2E build does, which `docs/attack-surface.md` asks about); adding `rfd` as a direct dependency for a dialog-only program (rejected: a new direct dependency for screenshots).

## §5 Attack surface

Unchanged. The `document-copies` entry asks "Is consent asked by the OS, never by the web view?", and it still is. The text and the dialog's kind are built in Rust from the stored name, exactly where they were. No command, capability, argument or stored value changes. The row's menu is page markup that calls the same `openDocument` and the same viewer. The new example isn't built into the app or its packages.

## §6 Tests that pin today's behaviour

- **Rust** (`src-tauri/tests/open_document_test.rs`): `the_text_for_a_document_is_the_contracts_word_for_word` and `the_text_for_the_setting_is_the_contracts_word_for_word` pin the four consequences. They are rewritten to 017's text, and tests are added for the kind in a sentence, the word counts and the dialog's kind. The tests of when consent is asked (`needs_consent`, the once-per-session tests, and the ones checking that a declined dialog writes nothing) don't change: they are the check that it is asked exactly as before (017 SC-004).
- **Vitest** (`src/features/media/DocumentList.test.tsx`): the tests that find the row's "Preview" and "Open in another app…" buttons move to the menu's items.
- **E2E**: the specs below press the row's buttons. They move to a helper, `chooseRowAction(document, item)` in `e2e/support/documentPreview.ts`, which opens the row's menu with `openMenu` and picks the item, failing if it is unavailable. It replaces `clickRowButton`:
  - `document-open-elsewhere.e2e.ts`, `document-open-setting.e2e.ts` and `flatpak.e2e.ts` (`clickRowButton`);
  - `photos-documents.e2e.ts` and `databases.e2e.ts` (`clickButton("Open in another app…")`).

  The consent log's title-and-body line lets the specs check the new text in the real app.
