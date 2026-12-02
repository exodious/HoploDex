# Contract: the import-from-database screens (spec 032)

Built from the app's own components (`Dialog`, `Button`, `Checkbox`, `TextField`, `Select`, `SegmentedControl`, the `hd-checklist` list of Add to location, `ConfirmDialog`). Every dialog that takes input is a `<form>` with a `type="submit"` primary button, and Enter follows the One Enter rule (CLAUDE.md, #44). The mockups are in `data/hoplodex-031-import-databases/mockups/png/` (`1c-entry-import-dialog-choice.png`, `2-choose-database.png`, `d1` to `d5`).

## Settled by the owner

**Import dialog (Q1, 1B).** The toolbar's Import dialog opens with `SegmentedControl` "Import from": "Spreadsheet files" | "Another HoploDex database". The first shows today's dialog unchanged. The second shows the databases this computer has opened (the open one left out), newest first: name, last opened, "(passphrase saved)"; a radio each; "Choose another database file…" (`choose_import_database_file`) and "Open" (`open_import_source`). A path the page cannot reach is shown as the recent list shows it today. Progress for an older layout's copy uses 031's `restore_source:progress`. A refusal is shown on the dialog in its own message.

**Policies step (Q5, 5A).** After "Import N records", the page calls `check_import`. If it returns policy questions, a step lists each policy once, with two radios and none chosen: "Copy those records unscheduled" and "Also copy the policy and its documents, and schedule them on it" (disabled with the reason when `check_import` says the policy can't be copied); an ended policy is a line saying its records arrive unscheduled. "Back" returns to the list with every choice kept. If any record is replaced, the standard confirmation (`ConfirmDialog`, non-destructive wording, focus on confirm) names how many and which kinds, and says nothing is removed from them.

**Result.** A toast with the counts and the notes (spelling changes, a nickname left empty, items left unmounted); the collection refreshes; the source is closed with the dialog (`close_restore_sources`).

## Pending the owner's answer (`decisions-2.md`)

Not built until answered; the proposal is what the mockups show.

**The selection screen (`d2` to `d4`).** Title "Import from <name>". Search `TextField` (make, model or serial number; a policy by name), a "Show" `SegmentedControl` (Firearms (n), Accessories (n), Policies (n)), a "Hide records already here" `Checkbox`, "Select all shown" (ticks the new records shown only), the `hd-checklist`, a line "Showing the first N of M. Search to find the rest." when `total` exceeds the rows drawn, and "Import N records" on the primary button (disabled until something is chosen and every ticked already-here record has an answer; a note by the buttons says how many need one). What is ticked is kept by `backupId` across searches, the switch and the filter. The page calls `list_import_records` on each change of search, switch or filter (debounced as the collection's search is) and on the dialog's first open.

- A **new** row: tick, label, hint "Serial … · n photos, n documents · New here".
- An **already-here** row: hint "Already here: <record>". Unticked is Keep existing. Ticked, a `Select` "It is already here: what to do with it" opens under it with "Replace existing" and "Add as new" and no value; "Add as new" is disabled with its reason where forbidden (P3).
- A **mounted item** sits indented under its firearm, disabled with "Comes with <firearm> when you choose it" until the firearm is ticked, then ticked and removable (P2).
- **How many rows are drawn at once** is P1: the page sends a `limit`; the proposal is 200 as Add to location does. No number is in the code until the owner answers.
- Empty states: no rows ("This database has no firearms."), nothing matches ("Nothing matches “…”.").
- Screens join the screenshot walk in `e2e/screenshots/screens.e2e.ts`: the source choice, the selection screen with a search, and the policies step.
