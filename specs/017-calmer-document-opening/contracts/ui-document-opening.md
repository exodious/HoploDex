# Contract: Document Opening UI

017's user-facing contract. It replaces two sections of 007's [contracts/ui-document-preview.md](../../007-document-preview/contracts/ui-document-preview.md):
- §1, the document list's row actions (its meta line, kind labels, busy state and results are unchanged);
- §4, the native confirmation's text and kind.

Every other section of that contract still applies. No command changes; `contracts/tauri-commands.md` is untouched.

**Wording**: as 007's, with "Preview" and "Open in another app…" (with the ellipsis, because it asks first).

## 1. The document row (`DocumentList.tsx`)

Each row, left to right:

1. **The icon**, unchanged.
2. **The name and the meta line**, unchanged (007 contracts/ui-document-preview.md §1, items 1 and 2):
   - The name previews the document with "Preview in HoploDex", or calls `open_document` with "Open in another app".
   - With "Open in another app", a row whose `openable` is `false` shows its name as plain text, with the reason as its `title`.
   - The meta line says which documents can't be previewed and which can't be opened.
3. **"More actions for {name}"**: a ghost, small, icon-only `Button` with the `more` icon, opening a shared `Menu` aligned to its end. It shows `pending` while `open_document` waits on the native dialog, whichever control started the open. Its items:

   | Item | Icon | Shown | Unavailable, with its note |
   |---|---|---|---|
   | Preview | `eye` | `previewKind` is set | `previewAvailable` is `false`: "PDFs can't be previewed on this computer." |
   | Open in another app… | `open` | always | `openable` is `false`: "This can't be opened: it is not a document type." |

   - "Preview" opens the viewer (007 contracts/ui-document-preview.md §2) and asks nothing.
   - "Open in another app…" calls `open_document`, which asks the native confirmation (§2) where `needs_consent` says, as before.
   - Neither the items nor their order change with the setting.
4. **Delete**, unchanged: an icon button, "Delete {name}", with the same `ConfirmDialog`.

Every row has exactly these three controls, whatever its type and the setting (017 SC-001).

The row is one line at the record page's Documents column width. It still wraps rather than squeezing the name to nothing in a narrower column.

**Keyboard**:
- **Opening the menu**: Tab reaches the name, the menu's button and delete in that order. Enter, Space or ↓ on the menu's button opens the menu on its first item that can be used.
- **In the menu**: ↑ and ↓ move between the items that can be used, wrapping (unavailable ones are skipped). Enter or Space chooses an item.
- **Closing the menu**: Escape closes it with focus on its button. Choosing "Open in another app…" closes it with focus on its button too.
- **After "Preview"**: the viewer takes focus. When the viewer closes, focus goes back to the menu's button (`currentOpener`, #114).

**Accessibility**: the menu's button is named "More actions for {name}", has `aria-haspopup="menu"` and `aria-expanded`, and its menu has `role="menu"` with `menuitem`s, as every shared `Menu` does. An unavailable item has `aria-disabled="true"`, and its note is part of its text.

## 2. The native confirmation (shown by Rust)

A system message dialog, **informational kind** (`MessageDialogKind::Info`), with two buttons: **"Open in another app"** (default) and **"Cancel"** (Escape). It is parented to the main window and modal. The PDF surface is hidden while it is up. Only the kind changed from 007's; the rest is as before.

**For a document** (`open_document`):

> **Title**: Open “{original filename}” in another app?
>
> **Body**:
> HoploDex will put a copy of this document on this computer, where other apps can read it, and open it in the app this computer uses for {kind in a sentence} documents.
>
> HoploDex deletes its copy when this database is closed or locked, so changes saved to it aren't kept.

When the setting is "Open in another app" and this is the session's first external open, one more paragraph follows: "You won't be asked again until this database is closed or locked."

**For the setting** (`set_document_opening("external")`):

> **Title**: Open documents in another app?
>
> **Body**:
> Each document you open will be copied to this computer, where other apps can read it, and opened in the app this computer uses for its type. HoploDex deletes its copies when the database is closed or locked, so changes saved to them aren't kept.
>
> This applies to every database on this computer. You'll be asked once each time a database is opened or unlocked.

**Kind in a sentence**: 007's rule (007 contracts/ui-document-preview.md §3). "Plain text" and "Spreadsheet" are lower-cased. PDF, TIFF, CSV, RTF, the OpenDocument names and Word keep their case.

**The export confirmation** ("Export to a folder that may be on another computer?") is unchanged: its text, its "Export" button and its **warning** kind.

The text is built in Rust (`services::consent`). The file name is the stored one, with control and text-reordering characters replaced, and cut to 120 characters with an ellipsis, as before.

## 3. Screens walk (`e2e/screenshots/screens.e2e.ts`)

On the seeded record with documents ("Glock 19 Gen5"):
- the record page's document list (as before), now with each row's menu button;
- **new**: the "Purchase receipt.pdf" row's menu open, showing "Preview" and "Open in another app…".
