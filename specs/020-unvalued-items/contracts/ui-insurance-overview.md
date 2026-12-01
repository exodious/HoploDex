# UI Contract: The Insurance Page's Unvalued Records

No command changes. This contract states what the page shows, for the tests and the screenshot walk.

## §1 The coverage overview's line (020 FR-002)

Shown when the overview shows its bar (at least one current record has a positive value) and at least one current record has no estimated value (020 FR-001). It is the overview region's last element, after the legend, in muted text with a dashed rule above it.

_Amended by [spec 023](../../023-value-and-audit-dates/contracts/ui-review-dates.md#8-insurance-page): 023's line about out-of-date values follows this one, so this one is no longer always the region's last element._

| Firearms with no value | Accessories with no value | Text |
|---|---|---|
| 2 | 1 | "2 firearms and 1 accessory have no estimated value, so these totals leave them out." |
| 1 | 0 | "1 firearm has no estimated value, so these totals leave it out." |
| 0 | 1 | "1 accessory has no estimated value, so these totals leave it out." |
| 0 | 3 | "3 accessories have no estimated value, so these totals leave them out." |
| 0 | 0 | (no line) |

When no current record has a positive value, the overview shows "Set estimated replacement values on your firearms and accessories to see how much of the collection is covered." in place of the bar, as before, if any record has no value. Otherwise it shows "Add firearms or accessories with estimated values to see how much of the collection is covered."

## §2 The "No estimated value" section (020 FR-003)

- A region labelled by its heading, "No estimated value", with the number of records in the heading's count.
- The note "Coverage can't be checked until a value is set.", then one entry per record: its name as a link to its record, and its serial number when it has one.
- After "Policies" and "Not covered". Absent when no current record has no value.
- "Not covered" holds only "Uninsured", and is absent when nothing is uninsured.

## §3 "Valued at $0" (020 FR-007)

| Place | Unset value | $0 |
|---|---|---|
| Collection and Accessories lists and tiles, coverage cell | "No value set" | "Valued at $0" |
| A policy card's scheduled table, status cell | "No value set" | "Valued at $0" |
| The record's Coverage panel, detail | "Add an estimated value to check coverage." | "Valued at $0, so there's nothing to check coverage against." |

The Coverage panel's label (the policy's name, "Blanket-covered" or "Not insured") and its neutral tone are the same for both. A record of either kind is never flagged uninsured or under-insured (020 FR-004).

## §4 Screenshots

The screenshot walk's Insurance page (`09-insurance-*`, full page) shows the line and the section from the seeded "Main collection". The Accessories page grouped by "Mounted on" (`50-accessories-grouped-by-mounted-on-*`, full page) shows the seeded $0 sling's "Valued at $0" under the "Range carbine".
