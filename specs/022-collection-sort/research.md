# Research: Sort the Collection

## §1 The wire shape of the sort, and where it lives

**Decision**: `ListFirearmsInput` and `ListAccessoriesInput` gain `sort: ListSort`, `#[serde(default)]`, where `ListSort { by: SortBy, direction: SortDirection }`, both fields required inside it. `SortBy` is serialized `"make_model" | "estimated_value" | "acquisition_price" | "acquisition_date" | "year_of_manufacture" | "created_at" | "updated_at"`, `SortDirection` `"asc" | "desc"`. The default, when `sort` is absent, is `{ by: "make_model", direction: "asc" }`, today's order. The types and the terms they put in the statement (§2) live in a new `src-tauri/src/commands/list_sort.rs`, used by both commands. `list_accessories` refuses `year_of_manufacture` with `VALIDATION_ERROR` ("Accessories have no year of manufacture."), since accessories don't record one (spec FR-013).

**Rationale**: the issue asks for "an enum plus a direction, like `GroupBy`": a closed set that serde refuses outside it (`VALIDATION_ERROR`, as any malformed input), defaulted so every existing caller, test and the export keep their meaning. The names are the columns', so the contract reads plainly; the page's words ("Est. value", "Date added") are the frontend's. Requiring `direction` inside `sort` leaves no unstated default to guess: the page always sends both (it applies the field's usual direction when the field is chosen, spec FR-002). One `SortBy` for both commands, with the one field accessories lack refused, is less code than a second enum that differs by one variant; the module is the place both commands already share nothing else, so it is new.

**Alternatives considered**: two flat fields `sortBy` and `sortDirection` on the input: either may be sent alone, and a lone `sortBy` would need a per-field default direction in the backend. A separate `AccessorySortBy` without the year: a second enum, mapper and TypeScript type for one variant. Sorting on the page: the page would need every sortable value of every record, and a 10,000-record sort in the web view on every change (Principle IV).

## §2 The order

**Decision**: the statement's `ORDER BY` is built from the sort:

| `by` | sorted value (firearms `f.`, accessories `a.`) |
|---|---|
| `make_model` | none: the ties below, with make and model in the chosen direction |
| `estimated_value` | `estimated_value` |
| `acquisition_price` | `acquisition_price` |
| `acquisition_date` | `NULLIF(TRIM(acquisition_date), '')` |
| `year_of_manufacture` | `year_of_manufacture` (firearms only) |
| `created_at` | `created_at` |
| `updated_at` | `updated_at` |

For a sorted value `v`: `ORDER BY v IS NULL, v ASC|DESC, <ties>`. The ties are `f.make, f.model, f.id` for firearms and `a.make, a.model, k.sort_order, a.id` for accessories (today's order, plus the id), always ascending. For `make_model`: `f.make D, f.model D, f.id` and `a.make D, a.model D, k.sort_order, a.id`, `D` the direction. Make and model compare as today (SQLite's binary comparison of the stored text), so "Make & model, A to Z" is exactly today's order.

**Rationale**:

- *Missing last in both directions* (spec FR-003): `v IS NULL` is 0 or 1 and always ascending, so the rows with nothing recorded come after the rest whatever the direction. `estimated_value` and `acquisition_price` are `INTEGER` with `CHECK (… >= 0)`, so `0` is a value and sorts lowest.
- *Ties* (spec FR-004): make, model, then the order added (`id` is the rowid, assigned in insertion order and never reused while the row lives), never reversed, so the order is the same each time (SC-005).
- *Dates as text* (spec FR-005, the issue's "check that they compare correctly"): every acquisition date is stored as `YYYY-MM-DD` (the form's date field; the import writes `%Y-%m-%d`, 018 FR-001; `models::rules::checked_date` refuses any other form), and that form's text order is its calendar order. Partial dates aren't accepted anywhere. `NULLIF(TRIM(…), '')` makes a blank one, which only a hand-made call could store, a missing one rather than the smallest. `created_at` and `updated_at` are written only by `datetime('now')` (`YYYY-MM-DD HH:MM:SS`, UTC) on every path that writes a firearm or accessory (create, update, dispose and reverse through `update_firearm`, the import through the same ops, a policy's deletion moving or unscheduling its records), so they too compare as text, to the second.
- *Groups* (spec FR-006): `list_firearms` and `list_accessories` already push each row into its group in the statement's order and then sort the groups themselves with a stable sort by their key, so the order inside each group is the sort's with no further code, and the groups keep their order.
- *Search and disposed* (spec FR-006): the search and the disposed choice are `WHERE` terms of the same statement, so the sort applies to whatever they leave.
- *Building the SQL*: the `ORDER BY` and the sorted-value column (§3) are joined into the statement with `format!`, but every piece is a `&'static str` chosen by matching the enum, and the alias is a literal at each call site; no text from the input reaches it. The statement is prepared once per call, as today.

**Alternatives considered**: `NULLS LAST` (SQLite 3.30+): the bundled SQLCipher's SQLite has it, but `v IS NULL` says the same thing in a form every reader of the existing queries knows, and needs no version thought. Case-insensitive make and model (`COLLATE NOCASE`): it would change today's order, which the spec keeps (US4-1). Sorting by the date the page shows (local) rather than the stored UTC moment: the record page already shows `createdAt.slice(0, 10)`, the UTC date, and the order is by the moment either way.

## §3 The value shown under the serial number

**Decision**: `FirearmSummary` and `AccessorySummary` gain `sortValue`, the sorted value of §2 read back from the same statement as one more column (`v AS sort_value`, `NULL` for `make_model` and `estimated_value`). It is serialized as a number (price, year), a string (dates as stored), and left out of the summary when there is none (`skip_serializing_if`), so the default list carries nothing new. The page formats it (§5).

**Rationale**: the spec's line (FR-011) needs the value of the one field the list is sorted by. Reading it in the statement that sorts by it costs one column; carrying every sortable field on every summary would add five fields to each of 10,000 rows on every search keystroke, whatever the sort. Leaving it out when absent keeps the default list's payload as it is.

**Alternatives considered**: five explicit fields (`acquisitionPrice`, `acquisitionDate`, `yearOfManufacture`, `createdAt`, `updatedAt`) on each summary: typed, but sent always, about 1 MB more at 10,000 firearms, for a line shown under one sort. Fetching the value per row on the page: one call per row.

## §4 The Sort by menu

**Decision**: one shared component, `src/features/browse/SortMenu.tsx`, used by both list pages, built like `GroupByMenu` from the shared `Menu`, `MenuRadioGroup` and `MenuRadioItem`: a `Button size="sm"` with the `hd-groupby` prompt and value styles reading "Sort by", the choice's label and an arrow icon (`arrowDown` for highest, newest and Z-to-A first; `arrowUp` for the others), then the chevron; its accessible name is "Sort by, <label>, <order in lower case>" ("Sort by, Est. value, highest first"). The menu holds two headed radio groups separated by a rule: "Sort by" (the page's fields) and "Order" (the chosen field's two orders, its usual one first). Choosing a field sets it with its usual direction; choosing an order sets the direction; either closes the menu, as Group by's items do. The page passes its options: `SORT_OPTIONS` in `features/browse/types.ts` (label, usual direction, the two orders' words, the line's word); the Accessories page passes the same less Year of manufacture, with "Value" for "Est. value". `arrowDown` and `arrowUp` join `Icon.tsx`'s paths, drawn on its 20 px grid.

**Rationale**: the owner's 2A. The menu, its keyboard handling, the focus on the checked item and the radio roles are the shared ones `GroupByMenu` uses (constitution III), so the one new component is a composition with no new primitive; the arrows are two path strings in the existing icon set, not an asset. Two groups with one value each check one item in each, which the shared `MenuRadioGroup` supports.

**Alternatives considered**: extending `GroupByMenu` with an optional second group: it would mix two controls' semantics in one component for one caller. Words instead of the arrow on the button ("Est. value, highest first"): the toolbar would wrap at the usual window width once spec 021's Filter and Reset all join it (the owner's mockups).

## §5 The line

**Decision**: `src/features/browse/sortLine.ts` exports `sortLine(by, value)`, which returns the line's text or `null`: "Paid $1,100" (`formatDollars`), "Acquired Nov 15, 2024" (`formatDate`), "Made in 1978", "Added Nov 16, 2026" and "Changed Nov 28, 2026" (`formatDate` of the stored moment's date, as the record page shows "Record added" and "last changed"), and `null` for `make_model`, `estimated_value` or a missing value. In the list it is a `<p className="hd-mountline">` under the serial number, before the mount lines; on a tile a `<span className="hd-tile__meta">` under the caliber and serial (phrasing content, since the tile is a button). Both pages use it. The line names the field the fetched list was sorted by, which the page keeps with the fetched groups, so a list fetched for one sort is never labelled with another while the next fetch is under way.

**Rationale**: the owner's 3B. `hd-mountline` is the quiet secondary-line style the row already uses ("1 accessory mounted"), so no new style is needed in the list; the tile's meta style is the one its caliber line uses.

## §6 Export's "Current results"

**Decision**: `ExportDialog`'s `exportFilter` passes `groupBy: browse.groupBy` and `sort: browse.sort`. `export_records` already lists the matched firearms in `list_firearms`'s order, its groups flattened in turn, and appends the firearms mounted on them in id order, and `export_collection` writes `firearm_ids` in that order, so the spreadsheet follows the sort with no backend change. Neither the grouping nor the sort narrows the list, so neither makes "Current results" appear on its own; the description is unchanged.

**Rationale**: the owner's 6A; 001's contract makes the export take "the currently-active `list_firearms` filter explicitly", and this keeps that true.

## §7 Performance

**Decision**: the release-only rows of `tests/performance_test.rs` gain `list_firearms` with each `SortBy` in both directions at 10,000 firearms, with and without a search and grouped by type, and `list_accessories` with each of its sorts at 10,000 accessories, held to the 500 ms budget (spec FR-014, SC-002). The seeded firearms get values, prices, dates and years on two thirds of the rows first, so the sort has real values and missing ones to order. Timings are recorded here and in the pull request.

**Rationale**: `list_firearms` already reads every row the filter leaves and builds a summary for each; the sort adds an in-memory sort of at most 10,000 rows by one column (no index can serve `v IS NULL, v` together with the `WHERE` terms, and none is needed at this size), and one more column read by position.

**Measured** (2026-11-29, release build in the Linux dev container, `every_sort_completes_within_budget_at_10k_plus_10k_records`, 10,000 firearms and 10,000 accessories with 5,000 mounts, two thirds of each with values, prices and dates):

| List | Sort | Alone | Searched ("Model") | Grouped by type |
|---|---|---|---|---|
| `list_firearms` | Make & model, A to Z / Z to A | 52 / 60 ms | 62 / 73 ms | 50 / 61 ms |
| `list_firearms` | each other field, either direction | 33–37 ms | 45–47 ms | 34–37 ms |
| `list_accessories` | Make & model, either direction | 63–65 ms | — | — |
| `list_accessories` | each other field, either direction | 36–39 ms | — | — |

Every one is under 15 % of the 500 ms budget. In the same run, the rows from before this feature (no sort given: `list_firearms` alone, searched and grouped, and `list_accessories`' listing and grouping) passed as before, `list_accessories` unfiltered in 66 ms. Sorting by a number or a date is faster than by make and model, which compares text.

## §8 Attack surface

**Decision**: unchanged. The change adds a `sort` object of two closed enums to the input of two existing session-scoped read commands (`ipc-commands`: each argument checked in Rust, here by serde's closed sets and the accessories' year check) and a value read from the open database to each summary. The `ORDER BY` text is chosen from fixed strings by the enum (§2), so the input cannot add SQL. No command, path, file access, capability, IPC origin or **Accepted** risk is added or changed. The per-PR AI review confirms this.

## §9 Tests that change

**Decision**: existing tests that read `list_firearms` or `list_accessories` keep passing: the default sort is today's order, and the id added to the ties only fixes the order of rows that tied before. Vitest tests that build a `BrowseState` or `AccessoryBrowseState` by hand gain `sort`. The screenshot walk gains the open Sort by menu and a list sorted by Date acquired on the collection page, and the open menu on the Accessories page.
