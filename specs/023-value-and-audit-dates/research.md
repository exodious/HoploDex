# Research: Value and Verification Dates

The owner's decisions are in [spec.md](spec.md) under Clarifications. Each section records a design decision, why, and what else was weighed.

## §1 Storage: two nullable day columns and two periods

**Decision**: One upgrade step adds:

- `value_updated_on TEXT` and `verified_on TEXT` to `firearms` and to `accessories`, with `ALTER TABLE … ADD COLUMN`. Both are `YYYY-MM-DD` or NULL.
  - Each has a `CHECK` that a set value is ten characters of the shape `[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]`, so text comparison orders them as days.
  - `value_updated_on` also has a `CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL)` (spec FR-001).
- `value_review_months` and `verification_review_months` to `collection_settings`, `INTEGER NOT NULL DEFAULT 12 CHECK (… IN (3, 6, 12, 24, 36, 60))` (spec FR-013).

No index is added: research §6 shows why one wouldn't be used.

**Rationale**:

- `ADD COLUMN` with a `CHECK` and a NULL default needs no rebuild. SQLite checks the constraint against the existing rows, which all pass with NULL.
- It writes no row, so the upgrade's change-tracking stays untouched, and every existing record starts "not recorded" and "never verified" (spec FR-019).
- Days, not times, because the spec's dates are calendar days (spec Assumptions).
- The periods are collection settings, as the lock settings are (003 FR-025): they travel with the database, and changing one makes a backup due.
  _Amended by [spec 043](../043-lock-per-computer/spec.md): the lock settings are now this computer's; the periods are still the database's._

**Alternatives considered**:

- A separate `review_dates` table keyed by record. It needs a join in every list and a cleanup on delete, and gains nothing for one value per record.
- Storing datetimes: the spec rules out times.

**Step number**: the step is `0006_review_dates`, after spec 019's `0004_policy_documents` and spec 024's `0005_policy_search`, which merged first. It began as `0004`, and each renumbering changed only its file name, its `MIGRATIONS` entry (`db/mod.rs`) and its `declared_change` arm (`tests/release_upgrade_test.rs`). None of these steps is in `released.txt` until 0.2.0's first release candidate.

## §2 The value-date rule lives in the record's save

**Decision**: `FirearmInput` and `AccessoryInput` gain `value_updated_on: Option<String>` and `verified_on: Option<String>`. `ops::create_*` and `ops::update_*` work out what to store, with `today` the local calendar day (`chrono::Local::now().date_naive()`, as the date checks already use).

_Amended 2026-12-02 (#197): `today` is `review_dates::today()`, the local calendar day from `jiff`, which the date checks use as well._

- **Value date:**
  - With no amount: none. A date sent with no amount is a field error at `valueUpdatedOn` ("Value updated needs an estimated value.").
  - On create: the date sent, or today when none is sent.
  - On update: the date sent, even when it is the stored one. With none sent, today if the amount changed and the stored date if it didn't (spec FR-002, FR-021).
- **Verification date:** what is sent. Blank means never verified.
- **Both dates:** checked by `rules::checked_review_day`, by the saves and by Undo (§3), so they are not in the future and are exactly `YYYY-MM-DD` (spec FR-010).

**Rationale**:

- The form and both kinds of import reach the database only through these functions (`commands/import_export.rs` calls `ops::create_*` and `ops::update_*`).
- Putting the rule there makes the form, a new import row and a replacing import row behave the same.
- It also covers a client that sends no date at all, such as a draft kept from before the upgrade.

**Alternatives considered**:

- Only the frontend fills in today. That leaves imports and any other caller wrong.
- A database trigger on `estimated_value`. It can't tell "a date was given" from "none was", and it hides a rule the spec states in the save.

**Callers to check**: every frontend caller of `update_firearm` and `update_accessory` must send the record's current `verifiedOn`, or the record would lose it. They are the two forms and nothing else today (`grep updateFirearm\|updateAccessory src`). A test pins that an update sending the stored verification date keeps it.

## §3 Still current, Mark verified and Undo are their own commands

**Decision**: a new `commands/review.rs` with three scoped write commands (contracts/tauri-commands.md):

- **`confirm_value { record }`** sets an active, valued record's value date to today.
- **`mark_verified { records }`:**
  - It drops repeated entries and adds every active record mounted below each one, using the mount graph's `below`.
  - It leaves disposed records out and counts them.
  - It updates each kind with one statement over the ids, in one transaction.
  - It returns each changed record with the date it had before, how many were added because they were mounted, and how many were left out as disposed.
- **`restore_verified { changes }`** puts those previous dates back. It is the Undo.

Every list is capped at 50,000 entries, and each id must exist in the open database.

**Rationale**:

- These actions change one column and must not re-save the whole record, which would re-check every field and could trip an unrelated rule on an old record.
- The Undo takes the previous dates from what `mark_verified` returned. The dates are checked as any date is, so a hostile page can do no more with it than with the form, which can already set any past date.

**Alternatives considered**:

- Re-saving through `update_*`. It is slow for a selection, and it fails on records whose other fields an older version stored differently.
- Storing an undo journal in the database: more state, for an Undo that lasts only while the page is shown.

## §4 Bulk marking stays within the action budget

**Decision**: `performance_test` measures `mark_verified` and `restore_verified` on 10,000 firearms and 10,000 accessories (spec FR-022).

- **Every update fires two triggers per row:**
  - the full-text index's `AFTER UPDATE ON firearms` / `accessories` trigger (0002), which deletes and re-inserts the row's search entry;
  - the active-identity check's `BEFORE UPDATE ON firearms` (0001).
- **If the measurement is over 1 s:** the same upgrade step recreates the two full-text update triggers as `AFTER UPDATE OF <the columns they index> ON …`, copied word for word from 0002 apart from the column list. Updating a date then no longer re-indexes the row. A test pins that editing each indexed column still updates the index.

**Rationale**: measure first. Narrowing a trigger risks leaving a search column behind, so it is done only if it is needed, and then with the test.

**Measured** (Linux dev container, release build): with the triggers as 0002 made them, `mark_verified` over 20,000 records fit the budget but `restore_verified` took 1,112 ms. So the step narrows both full-text update triggers. `review_dates_test` edits each indexed column alone and checks that the search finds the new text and not the old, and that the index passes its integrity check.

## §5 Out-of-date is worked out in Rust, once

**Decision**: a new `services/review_dates.rs`:

- **The periods:** it reads them from `collection_settings`.
- **The cutoffs:** each is `today.checked_sub_months(Months::new(n))`. chrono clamps to the month's last day, so Feb 29 less 12 months is Feb 28 (spec Edge Cases).
- **What is out of date:** a record is when it has a value and its value date is before the value cutoff, or none. It is due when its verification date is before the verification cutoff, or none.
- **The list summaries:** `list_firearms` and `list_accessories` return:
  - `valueUpdatedOn` and `verifiedOn`;
  - `valueOverdue` and `verificationDue`, computed with these cutoffs;
  - the periods (`reviewPeriods`), so the page words them without a second call.

_Amended 2026-12-02 (#197): each cutoff is `review_dates::cutoff`, `today` less a `jiff` `Span` of `n` months; `jiff` clamps to the month's last day as `chrono` did, so Feb 29 less 12 months is still Feb 28._

_Amended 2026-12-06: summaries have no `verificationDue`, and only `list_firearms` returns `reviewPeriods`; nothing read the others (#314)._

**Rationale**:

- The Insurance page's line (spec FR-017) counts `valueOverdue` in the summaries it already holds (020 research.md §1).
- The filters (§6) bind the same cutoffs in SQL, so the list, the filter and the line agree (spec SC-002) without the date arithmetic written twice.

**Alternatives considered**: computing the cutoffs in TypeScript. That means two implementations of the month arithmetic, and the line and the filter could then disagree.

## §6 Filter and sort join 021's and 022's statements

**Decision**: these changes land after rebasing onto 021 and 022.

- **The filters:**
  - `ListFirearmsInput` and `ListAccessoriesInput` gain `valueUpdated: "any" | "over"` and `lastVerified: "any" | "over"`, both `any` when left out.
  - The list statement gains:
    `AND (:value_over = 0 OR (f.estimated_value IS NOT NULL AND (f.value_updated_on IS NULL OR f.value_updated_on < :value_cutoff)))`
    and
    `AND (:verify_over = 0 OR f.verified_on IS NULL OR f.verified_on < :verify_cutoff)`.
- **The sort:** 022's `SortBy` gains `ValueUpdatedOn` and `VerifiedOn`.
  - `order_by` sorts `{alias}.verified_on {dir}`, which puts NULL first going up and last going down: SQLite's own NULL order, and spec FR-016's.
  - For the value date it sorts `{alias}.estimated_value IS NULL, {alias}.value_updated_on {dir}`, which keeps records with no value last both ways.
  - The ties are 022's.
  - `sorted_value` is NULL for both, since the page's line for these dates comes from the summary's dates (§5).

**Why no index:**

- The list statement reads every active row already, for its grouping, the 021 shown value and the 022 sort.
- The new conditions are a comparison on a row already read, so they add no scan.
- An index on a column tested with `IS NULL OR <` inside an OR chain would not be used.
- `performance_test` measures every choice at 10,000 records against 500 ms.

## §7 The row selection is a page-level set of record keys

**Decision**:

- **The hook:** a `useSelection` hook (`src/features/browse/selection.ts`) holds the selected records as a `Set` of `kind:id` keys for its page. It keeps only the keys of records the latest list still holds (spec FR-007), and it is dropped with the page component when the page is left.
- **The list:** `GroupedTable` gains an optional `selection` prop. When given, the table has a first, narrow column with a `Checkbox` per row, named "Select <record name>", whose click doesn't open the record.
- **The tiles:** `BrowseTiles` and `AccessoryTiles` put the same checkbox in each tile's top corner.
- **Confirmation:** a selection's Mark verified is a bulk edit, so it asks first with `ConfirmDialog` (constitution III), as a non-destructive question since Undo restores. A record page's Mark verified changes one record and asks nothing.
- **The bar:** `SelectionBar` (`src/features/browse/SelectionBar.tsx`) sits between the toolbar and the list while anything is selected. It holds:
  - the count;
  - **Mark verified**, unavailable when no active record is selected;
  - **Select all <N>**, which uses the full list, not only the rows drawn so far;
  - **Clear selection**.

  After marking, it shows the result and **Undo** until the next selection, or until the page is left. A polite live region announces its count and its result.
- **Later bulk actions** add buttons to `SelectionBar`; nothing in the selection knows about verification.

**Rationale**: this is the owner's reason for choosing checkboxes ("sets up for other bulk changes in the future"). Keeping the bar's actions separate from the selection lets them be added without touching the lists.

**Alternatives considered**:

- A "Select" mode toggle that shows the checkboxes: one more control, and every bulk action needs it first.
- Shift-click ranges: left out for now, and noted with a `shortcut:` comment.

## §8 Record page: a note slot in the title block, aligned

**Decision**:

- `TitleCell` gains an optional `note`: a quiet line under its value, in `--text-sm` and `--ink-2`, as `.hd-record__stamp` is.
- **Replacement value** gets the note "Updated Mar 3, 2025" (or "Date not recorded"), with Still current on the line under it.
- A new **Last verified** cell comes after Coverage, with "Aug 14, 2025" or "Never" as its value and "Mark verified" in its note.
- The links are `hd-link` buttons named for the record.

**Alignment** (the owner's request):

- The title block's cells already align their label and value at the top of each grid row.
- The note sits under the value, so it lengthens only its own cell. The row's labels and values stay on one line: the label is one line, and the value is one line at the value's size.
- The mockup's misalignment came from drawing the new cell as a copy of the Coverage cell with its own border offset.
- Vitest checks the cells' structure. The screenshot walk's record shots on Linux, macOS and Windows show the alignment, and the screenshots are checked by eye before the pull request (spec SC-007).

## §9 Forms: a "Value and verification" section

**Decision**: the forms' Value section becomes **Value and verification**, with Estimated replacement value, **Value updated** and **Last verified** in an `hd-form-grid--4` row (the mockup the owner chose).

- **Filling in the value date:** while the user hasn't edited Value updated, changing the amount fills it with today, and putting the amount back to its saved value puts the saved date back. Clearing the amount clears it. Whether it was edited is part of the form's state (`valueDateEdited`), so a draft keeps it: a resumed day can't be told from a typed one by its value, since the form may have filled it in on an earlier date.
- **The dates' checks:** both use `DateField` and the same checks as Date acquired, plus Value updated's own two (contracts/ui-review-dates.md §3).
- **Drafts:** `FORM_VERSION` goes to 6 (FirearmForm) and 3 (AccessoryForm), so drafts kept from before are discarded rather than resumed without the fields (003 research.md §16).

## §10 Settings: a "Reviews" section in Database settings

**Decision**:

- `CollectionSettings` gains `review: { valueMonths, verificationMonths }`, read by `collection_settings`.
- A new `update_review_settings { valueMonths, verificationMonths }` command saves both. The values are checked against the six allowed.
- The dialog gains a **Reviews** fieldset after Locking, with two `Select`s:
  - "A value is out of date after"
  - "An item is due for a check after"

  Each offers 3 months, 6 months, 1 year, 2 years, 3 years and 5 years. They are saved with the dialog's Save, as the lock settings are, and show the 014 change markers.
- After saving, the collection store reloads the lists, so the filters and the Insurance line use the new periods at once (spec US4-3).

  _Amended by [spec 043](../043-lock-per-computer/spec.md): the lock settings are saved as soon as they are chosen, without Save; the periods still use Save._

_Amended 2026-12-14 (#423): the labels are now "Value out of date after" and "Check due after"._

## §11 The Insurance page's line

**Decision**: `InsurancePage` counts the active summaries with a value and `valueOverdue`, by kind. Under 020's line, it shows "<n firearms and m accessories> have values not updated in over <period>, so these totals may be out of date." in the same muted style. It uses the singular for one ("1 firearm has a value not updated …"). No new command is needed.

## §12 Import and export

**Decision**:

- **The columns:** `FIREARM_COLUMNS` and `ACCESSORY_COLUMNS` gain `value_updated` (after `estimated_value`) and `last_verified` (after `acquisition_price`). Export writes the stored days. Import reads them with the date reading 018 gave the other date columns (workbook date cells and written dates).
- **Blank cells** pass `None`, so §2's rule gives spec FR-021's results with no import-specific code.
- **The blank import spreadsheet** (015) gets both columns and a note for each.
- **Matching:** a missing column is read as blank cells, as import already reads any missing optional column.

## §13 Logging

**Decision**: the new commands log nothing beyond the command layer's existing fixed lines and error codes: no count of records marked and no date (`logging.rs` rules: no record values, no counts).

## §14 Attack surface

**Decision**:

- `docs/attack-surface.md`'s **ipc-commands** entry names `src-tauri/src/services/review_dates.rs`, and gains an Ask: are `mark_verified`'s and `restore_verified`'s lists bounded, each record checked to be in the open session's database, and each date checked as the form checks it?
- **import-export** notes the two new date columns among the dates it bounds.
- The commands are scoped, so `UNSCOPED_COMMANDS` is unchanged.

## §15 Order of work

1. **Independent of 021 and 022:**
   - the step;
   - §2, §3, §5 (summaries), §10, §11, §12;
   - the record page and the forms;
   - the selection and the bar, with Mark verified;
   - the seed and the import samples;
   - the tests.
2. **After rebasing onto 021 and 022:**
   - the filter groups and the sort entries (§6);
   - the list lines (spec FR-012);
   - Export's "Current results" with the new filters;
   - `_Amended by_` notes in 021 and 022.

If either is not yet merged when part 1 is done, the work waits for it, as the brief says, and the status says so.
