# Contract: Value and Verification Dates in the UI

## §1 Words

- **Dates** are formatted as elsewhere (`formatDate`, "Mar 3, 2025").
- **Periods** are worded as:

  | Months | Words |
  |---|---|
  | 3 | 3 months |
  | 6 | 6 months |
  | 12 | a year |
  | 24 | 2 years |
  | 36 | 3 years |
  | 60 | 5 years |

- **"Over <period> ago"** reads "Over a year ago", "Over 6 months ago" and so on.

## §2 Record page (firearm and accessory)

The title block (`TitleCell`) gains an optional `note`: one quiet line under the value, in `--text-sm` and `--ink-2`. The cell's label and value keep their positions, so they line up with their row's (spec FR-011, SC-007).

**Replacement value** (only when the record has a value):

| State | Note |
|---|---|
| active, dated | "Updated Mar 3, 2025", then "Still current" on a line of its own |
| active, not dated | "Date not recorded", then "Still current" on a line of its own |
| disposed, dated | "Updated Mar 3, 2025" |
| disposed, not dated | "Date not recorded" |

"Still current" sits under the date, as Mark verified sits under the Last verified date, so no separator is left hanging where a narrow cell wraps the note. It is an `hd-link` button with the accessible name "Mark the value of <record name> as still current". It calls `confirm_value`, then the toast "Marked the value of <record name> as still current."

_Amended by [spec 036](../../036-audit-mode/contracts/ui-audit.md): each action leaves a Changed tag with a revert beside the cell's label, and its button is hidden while the tag shows._

**Last verified**, a new cell after Coverage:

| State | Value | Note |
|---|---|---|
| verified | "Aug 14, 2025" | "Mark verified" (active only) |
| never verified | "Never" | "Mark verified" (active only) |

"Mark verified" is an `hd-link` button named "Mark <record name> verified". It calls `mark_verified` with the record. Its toast is:

- "Marked <record name> verified."
- "Marked <record name> verified, with 2 records mounted on it." when records were mounted on it.

## §3 Forms (FirearmForm, AccessoryForm)

- **The section:** Value becomes **Value and verification**, with one `hd-form-grid--4` row:
  - Estimated replacement value (the existing field);
  - **Value updated** (a `DateField`), with the hint "Filled in with today when the value changes.";
  - **Last verified** (a `DateField`), with the hint "When you last saw it in person."
- **Filling in the value date:** while the user hasn't edited Value updated in this form, it follows the amount:
  - a changed amount fills in today's date;
  - the saved amount puts back the saved date;
  - a cleared amount clears it.

  Leaving the field without changing it isn't an edit. Reverting the amount with its change marker follows the same rule, and reverting Value updated makes it follow the amount again, showing at once what the three rules above give for the current amount, so after a changed amount it shows today and keeps its marker.
- **Errors** are shown at the field (contracts/tauri-commands.md). The form checks the same rules before sending, and also refuses a blank Value updated ("Value updated needs a date while there is an estimated value.") wherever it would have filled in a day: only a record with no saved value date, its amount unchanged, may be saved with the field blank.
- **Change markers:** both fields show the 014 markers as every other field does.

The form keeps the same widths and grid as the forms' other date fields (`DateField` in an `hd-form-grid--4` row, as Date acquired).

The row's three inputs stay level when a label wraps, as "Estimated replacement value" does in a quarter column (`hd-form-grid--level`): each label rests on its input, and the hints start on one line.

## §4 Selection (Collection and Accessories pages, list and tiles)

- **The list:**
  - The table's first column is a narrow checkbox column. Each row's `Checkbox` is named "Select <record name>".
  - Clicking or pressing Space on it selects the record without opening it.
  - The header cell is empty: Select all is in the bar.
- **Tiles:** each tile has the same checkbox in its top-left corner, over the picture, reachable by Tab before the tile's own link.
- **The bar:** while anything is selected, a `SelectionBar` sits between the toolbar and the list. It is a region named "Selection", and holds:
  - "<n> selected";
  - **Mark verified** (primary, small, check icon), disabled with the title "Only disposed records are selected" when every selected record is disposed;
  - **Select all <N>**, when not all the list's records are selected;
  - **Clear selection** (ghost).
- **Confirmation:** Mark verified first opens `ConfirmDialog` (a bulk edit, constitution III): the title "Mark <n> records verified today?", the text "Their Last verified becomes today, and so does that of anything mounted on them. You can undo this right after.", and the buttons **Mark verified** and **Cancel**. It is not destructive, since Undo restores, so it opens with focus on Mark verified and Enter confirms (#44).
- **After Mark verified:**
  - The selection clears.
  - The bar reads "Marked 3 verified." or "Marked 3 verified, with 2 records mounted on them.", and adds "1 disposed record was left out." when one was.
  - It offers **Undo**, which calls `restore_verified` and then reads "Undone." Undo is offered until the next selection or the page is left.
  - The list reloads, so a record that no longer meets the filters leaves it.
- **Announcements:** a polite live region in the bar announces the count and the result.
- **Clearing:**
  - A search or filter change drops selected records the list no longer holds.
  - Leaving the page clears the selection.
  - Changing the grouping, the sort or the view keeps it.

## §5 Lists' lines (after 021 and 022; spec FR-012)

While the list is sorted by Value updated, or filtered by Value updated: Over …, each record with a value shows "Value updated Mar 3, 2025" or "Value date not recorded". Likewise for Last verified: "Verified Aug 14, 2025" or "Never verified".

- **Placement:** each line is an `hd-mountline` paragraph under the serial number (or the name, for an accessory with none), after 022's sort line and before the mount lines, value date first.
- **Tiles:** the same lines appear under the caliber and serial.

## §6 Filter and Sort menus (after 021 and 022)

- **Filter:** after Photos, a separator and two radio groups:

  | Heading | Choices |
  |---|---|
  | Value updated | Any · Over <value period> ago |
  | Last verified | Any · Over <verification period> ago |

  Each counts toward the Filter button's "N on" while it is not Any, and Reset all puts it back to Any.
- **Sort by:** "Value updated" and "Last verified" follow "Last changed". Their Order part reads "Oldest first" (usual) and "Newest first", and the button's arrow follows 022's rule.

## §7 Database settings: Reviews

A **Reviews** fieldset after Locking holds two `Select`s in `hd-field--third` fields:

- "A value is out of date after";
- "An item is due for a check after".

Each offers §1's six periods, labeled with a number ("3 months", "6 months", "1 year", "2 years", "3 years", "5 years"). The hint under them is "Used by the Filter menu and the Insurance page." They are saved with the dialog's Save, and their 014 markers revert each one.

_Amended 2026-12-14 (#423): the labels are now "Value out of date after" and "Check due after", and the two sit on one row (stacked in a narrow window), each dropdown still a third of the width on that row; the hint is under the second ([`DatabaseSettingsDialog`](../../../src/features/databases/DatabaseSettingsDialog.tsx))._

## §8 Insurance page

Under 020's line (020 contracts/ui-insurance-overview.md) is the line:

> "<counts> have values not updated in over <value period>, so these totals may be out of date."

- **Counts** are worded as 020's: "2 firearms and 1 accessory", "1 firearm".
- **Agreement:** "has a value" for one, "have values" otherwise.
- **Style and visibility:** it is in the same neutral muted style, and is shown only when the count is above zero.
