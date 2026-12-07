# Contract: the import-from-database screens (spec 032)

Built from the app's own components (`Dialog`, `Button`, `Checkbox`, `TextField`, `Select`, `SegmentedControl`, the `hd-checklist` list of Add to location, `ConfirmDialog`). Every dialog that takes input is a `<form>` with a `type="submit"` primary button, and Enter follows the One Enter rule (CLAUDE.md, #44). The mockups are in `data/hoplodex-031-import-databases/mockups/png/` (`1c-entry-import-dialog-choice.png`, `2-choose-database.png`, `d1` to `d5`).

## Settled by the owner

**Import dialog (Q1, 1B).** The toolbar's Import dialog opens with `SegmentedControl` "Import from": "Spreadsheet files" | "Another HoploDex database". The first shows today's dialog unchanged. The second shows the databases this computer has opened (the open one left out), newest first: name, last opened, "(passphrase saved)"; a radio each; "Choose another database file…" (`choose_import_database_file`) and "Open" (`open_import_source`). A path the page cannot reach is shown as the recent list shows it today. Progress for an older layout's copy uses 031's `restore_source:progress`. A refusal is shown on the dialog in its own message.

_Amended 2026-12-07: a database never opened here is listed too, reads "never opened here" and comes after every database that has a time ([037 FR-012](../../037-export-database/spec.md))._

**Policies step (Q5, 5A).** After "Import N records", the page calls `check_import`. If it returns policy questions, a step lists each policy once, with two radios and none chosen: "Copy those records unscheduled" and "Also copy the policy and its documents, and schedule them on it" (disabled with the reason when `check_import` says the policy can't be copied); an ended policy is a line saying its records arrive unscheduled. "Back" returns to the list with every choice kept. If any record is replaced, the standard confirmation (`ConfirmDialog`, non-destructive wording, focus on confirm) names how many and which kinds, and says nothing is removed from them.

**Result.** A toast with the counts and the notes (spelling changes, a nickname left empty, items left unmounted); the collection refreshes; the source is closed with the dialog (`close_restore_sources`).

## The selection screen (owner's answers, Clarifications P1 to P3 and two changes)

The mockups are `d2` to `d4`; the two changes below are made on top of them and shown in the pull request's screenshots.

**Layout.** Title "Import from <name>". A `TextField` Search (make, model or serial number; a policy by name), a "Show" `SegmentedControl` (Firearms (n), Accessories (n), Policies (n)), then a **list-controls row** in the existing `hd-bulk` bar of the spreadsheet import's dialog: a label "n shown, m chosen", a small `Button` "Select all shown" and one "Choose none", and a small two-option `SegmentedControl` "Records already here: Show | Hide". These are list controls, not rows: no checkbox, a different weight, separated from the checklist by the bar's border (change 2: this replaces the two checkboxes above the list; the closest existing pattern, since the app has no switch component). Then the `hd-checklist`, the line "Showing the first 200 of M. Search to find the rest." when `total` exceeds the 200 drawn, and "Import N records" on the primary button, disabled until something is chosen and every ticked already-here record has an answer, with a note by the buttons of how many need one. "Select all shown" ticks only the new records drawn (P1 A). What is ticked is kept by `backupId` across searches, the switch and the filter. The page calls `list_import_records` with `limit: 200` (one exported constant, as `MAX_ROWS` in Add to location) on each change of search, switch or filter (debounced as the collection's search is) and on the first open.

- A **new** row: tick, label, hint "Serial … · n photos, n documents · New here".
- An **already-here** row: hint "Already here: <record>". Unticked is Keep existing (P3 A). Ticked, a `Select` opens under it with "Replace existing" and "Add as new" and no value, labeled with a plain question (change 1): "This record is already here. Replace it, or add it as a new record?". "Add as new" is disabled with its reason where forbidden. A policy offers Replace existing only.
- A **mounted item** sits indented under its firearm, disabled with "Comes with <firearm> when you choose it" until the firearm is ticked, then ticked and removable (P2 A). It is not listed on its own. Items nest to any depth, indented under the item that carries them; one carried by an already-here or blocked item is still offered, with a hint saying it mounts on the record here or arrives unmounted.
- A **blocked** row (`status: blocked`): disabled, with its reason.
- Empty states: no rows ("This database has no firearms."), nothing matches ("Nothing matches “…”.").
- Screens join the screenshot walk in `e2e/screenshots/screens.e2e.ts`: the source choice, the selection screen with a search, and the policies step.
