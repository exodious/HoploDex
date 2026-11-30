# Contract: The List Pages' Sort by Menu

Both list pages, the collection page and the Accessories page, share one toolbar pattern.

## §1 Toolbar

In order: the search box, "Group by", **Sort by**, then spec 021's **Filter** and **Reset all**, and at the end the List/Tiles switch. Reset all clears the search and the filters but leaves the sort alone, as it leaves the grouping.

## §2 The Sort by button

- Reads "Sort by" (quiet, as "Group by"), the choice's label (in full ink), an arrow, and the chevron. The arrow points down for "Highest first", "Newest first" and "Z to A", and up for "Lowest first", "Oldest first" and "A to Z".
- Its accessible name is "Sort by, <label>, <order in lower case>": "Sort by, Est. value, highest first", "Sort by, Make & model, a to z".

## §3 The menu

Two headed radio groups, separated by a rule:

- **Sort by**, in this order:

  | Label (collection page) | Label (Accessories page) | Usual order | Other order |
  |---|---|---|---|
  | Make & model | Make & model | A to Z | Z to A |
  | Est. value | Value | Highest first | Lowest first |
  | Price paid | Price paid | Highest first | Lowest first |
  | Date acquired | Date acquired | Newest first | Oldest first |
  | Year of manufacture | — | Newest first | Oldest first |
  | Date added | Date added | Newest first | Oldest first |
  | Last changed | Last changed | Newest first | Oldest first |

  _Amended by [spec 023](../../023-value-and-audit-dates/spec.md): Value updated and Last verified follow Last changed, on both pages, Oldest first then Newest first (023 contracts/ui-review-dates.md §6)._

- **Order**: the chosen field's usual order, then its other order.

Choosing a field sorts by it in its usual order; choosing an order keeps the field. Either applies at once and closes the menu; Escape closes it without change. The menu opens with focus on the checked item of the first group; the arrow keys move through both groups; Enter or Space chooses. These are the shared `Menu`'s behaviours, as Group by's.

## §4 The line

While the list is sorted by Price paid, Date acquired, Year of manufacture, Date added or Last changed, each record that has a value for it shows one quiet line: in the list under the serial number, or the name when there is none (above "N accessories mounted"), on a tile under the caliber and serial.

_Amended by [spec 023](../../023-value-and-audit-dates/spec.md): sorted by Value updated or Last verified, the record shows 023's line for that date instead, after any other (023 contracts/ui-review-dates.md §5)._

| Field | Line |
|---|---|
| Price paid | Paid $1,100 |
| Date acquired | Acquired Nov 15, 2024 |
| Year of manufacture | Made in 1978 |
| Date added | Added Nov 16, 2026 |
| Last changed | Changed Nov 28, 2026 |

Dates are shown as elsewhere in the app (`formatDate`); Date added and Last changed show the day of the stored moment, as the record page's "Record added · last changed" does. A record with nothing recorded shows no line. Make & model and Est. value add none.

## §5 What keeps and resets it

The sort is kept while moving between pages and records, and while the search, the grouping, the disposed choice and the view change. Each page's sort is its own. It starts at Make & model, A to Z, each time a database is opened.

## §6 Export

"Current results" exports the firearms in the order the page shows them: the filter carries the page's grouping as well as its sort, so a grouped page exports group by group, the groups in their usual order and each one sorted. The sort alone doesn't offer "Current results" (it narrows nothing), and the dialog's text is unchanged.
