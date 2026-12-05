# Contract: a policy's documents in the UI (spec 019)

Builds on [017 contracts/ui-document-opening.md](../../017-calmer-document-opening/contracts/ui-document-opening.md) and [007 contracts/ui-document-preview.md](../../007-document-preview/contracts/ui-document-preview.md). What isn't said here is as those contracts say.

## §1 The policy's page

- **Layout.** The policy card sits in the main column and the Documents section in the side column, with the same grid as a firearm's page (`hd-record__grid`: main and a 340px side column, 40px apart). The grid has no top margin, because the page starts with the card. At 1000px and narrower it's one column, with Documents below the card. (Owner's D1 B.)
  _Amended 2026-12-04 (issue #363): the one-column breakpoint is now `max-width: 62.5em` in `record.css` (1000px at the default text size)._
- **The pinned strip.** The `RunningHead` with Edit and Delete is unchanged.
- **The Documents section.** This is `DocumentList` with `owner = { kind: "policy", id }`: the same heading, count, Attach button, rows, "More actions for {name}" menu, delete confirmation and viewer as a firearm's.

## §2 What differs for a policy owner

| Where | Firearm or accessory (unchanged) | Policy |
|---|---|---|
| Empty-state drop area | "Drop receipts, bills of sale, registration forms or service records here (PDF, TIFF, text, Word or spreadsheet), or choose files" | "Drop the policy, declarations pages, riders, schedules or letters from the insurer here (PDF, TIFF, text, Word or spreadsheet), or choose files" |
| A photo dropped on the window | Taken by Photos; Documents says nothing | Refused: "{name} wasn't attached. A policy has no photos; documents can be PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument files." Nothing is stored. |
| A photo picked in the chooser (backend `DOCUMENT_TYPE_NOT_ALLOWED`) | "{name} is a photo. Add it under Photos instead." | The same refusal as a dropped photo |
| Attach unavailable when full | "This firearm has 50 documents, the most it can have. Delete one to add another." | "This policy has 50 documents, …" |

## §3 The policy's delete dialog

- The title, description, choices, confirmation and buttons are unchanged.
- **New:** when `documentCount > 0`, a note below the description, inside the dialog's body, ahead of the scheduling choices. It has the file icon and the text "Its N documents are deleted with it, and can't be recovered." For one document: "Its document is deleted with it, and can't be recovered." (Owner's D2 A.)
- When `documentCount` is 0, there is no note.
- It's announced with the dialog's content. There's nothing to operate.

## §4 Unchanged

- The Insurance page's policy cards: no documents and no count (owner's D5 A).
- The policy form: it holds no documents.
- A firearm's or accessory's page.

## §5 Keyboard and screen reader

The section's controls are `DocumentList`'s and keep their accessible names ("Attach", "More actions for {name}", "Delete {name}"). The side column comes after the card in the reading and Tab order.
