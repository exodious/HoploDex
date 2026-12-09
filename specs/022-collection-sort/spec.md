# Feature Specification: Sort the Collection

**Feature Branch**: `fm/hoplodex-045-collection-sort`

**Created**: 2026-11-29

**Status**: Clarified

**Input**: GitHub issue #45, "Sort the collection by value, price paid, date acquired, date added, date edited and more": let users sort the collection by different attributes, such as replacement value, price paid, date acquired, date added and date edited, and possibly others, within the search budget of 500 ms at 10,000 items. The issue and the owner's answers are reproduced under [Source Request](#source-request) and [Clarifications](#clarifications) so this spec stands on its own.

## Clarifications

### Session 2026-11-29

The owner was given six questions with a recommendation each and mockups in the application's own styles, and answered "all recommended".

- Q: What can the list be sorted by? → A: Make & model (the default), Est. value, Price paid, Date acquired, Year of manufacture, Date added and Last changed (FR-001).
- Q: How is the direction chosen? → A: One **Sort by** menu button holding what to sort by and an "Order" part worded for that choice ("Highest first / Lowest first", "Newest first / Oldest first", "A to Z / Z to A"). Choosing what to sort by applies its usual order. The button names the choice and shows an arrow for the order (FR-002, FR-008).
- Q: When the list is sorted by something it doesn't show, is it shown? → A: Yes, as a quiet line under the serial number in the list ("Acquired Nov 15, 2024") and the same line on each tile. Nothing is added for Est. value or Make & model, which the list already shows, and a record with nothing recorded gets no line (FR-011).
- Q: Is the sort remembered when the database is opened again? → A: No. It is kept while moving between pages and starts at Make & model each time a database is opened, like the search, the grouping and the filters (FR-009).
- Q: Does the Accessories page get the same Sort by menu? → A: Yes, with the same choices less Year of manufacture, which accessories don't record, and its value choice called "Value", as its column is. Each page keeps its own sort (FR-013).
- Q: Does Export's "Current results" follow the sort? → A: Yes: the spreadsheet lists the firearms in the order the page shows them, the firearms mounted on them that aren't in the results following, as today (FR-012).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See the Most Valuable Firearms First (Priority: P1)

A collector reviewing their insurance wants to see which firearms are worth the most. On the collection page they open the **Sort by** menu and choose Est. value, and the list puts the most valuable firearm first and the least valuable last, with the firearms that have no value recorded after all of them. Choosing "Lowest first" turns the order around, the firearms with no value still last.

**Why this priority**: "What are my most valuable firearms" is the question the issue opens with, and value is the field the list already shows, so this story alone makes sorting useful.

**Independent Test**: In a collection where firearms have different values and some have none, sort by Est. value; confirm the order is highest to lowest with the unvalued ones last, then lowest to highest with the unvalued ones still last, in list and tile views.

**Acceptance Scenarios**:

1. **Given** five active firearms valued $3,200, $450, $1,300, none and $350, **When** the user chooses Sort by: Est. value, **Then** the list shows them in the order $3,200, $1,300, $450, $350, then the one with no value, and the Sort by button reads "Est. value" with a downward arrow, its accessible name "Sort by, Est. value, highest first".
2. **Given** that sort, **When** the user chooses "Lowest first", **Then** the order is $350, $450, $1,300, $3,200, then the one with no value.
3. **Given** two firearms with the same value, **When** the list is sorted by Est. value in either direction, **Then** those two are listed by make, then model, A to Z, in both directions.
4. **Given** that sort, **When** the user switches between list and tile views, **Then** both show the firearms in the same order.
5. **Given** that sort, **When** the user goes to another page and back, **Then** the list is still sorted the same way.

---

### User Story 2 - Find What Was Bought, Added or Changed Most Recently (Priority: P1)

A collector wants to see what they bought most recently, what they added to the record last, which records they touched last, or which firearms are oldest. They choose Sort by: Date acquired, Price paid, Year of manufacture, Date added or Last changed, and the list orders itself by that, newest or highest first by default, each firearm showing the value it is sorted by under its serial number.

**Why this priority**: The other questions the issue names ("what did I buy most recently", "what did I touch last"); together with User Story 1 these are the five attributes the owner asked for.

**Independent Test**: For each of Price paid, Date acquired, Year of manufacture, Date added and Last changed, choose it, confirm the default direction (highest or newest first) and the reverse, that each firearm shows the value it is sorted by, and that the firearms with nothing recorded are last both ways, with no line.

**Acceptance Scenarios**:

1. **Given** firearms acquired on 2019-03-02, 2024-11-15 and 2021-06-30, and one with no acquisition date, **When** the user chooses Sort by: Date acquired, **Then** the order is 2024-11-15, 2021-06-30, 2019-03-02, then the one with no date, the first reading "Acquired Nov 15, 2024" under its serial number and the last with no such line; **and When** they choose "Oldest first", **Then** it is 2019-03-02, 2021-06-30, 2024-11-15, then the one with no date.
2. **Given** firearms bought for $1,100, $0 and $640, and one with no price recorded, **When** the user chooses Sort by: Price paid, **Then** the order is $1,100, $640, $0, then the one with no price: a price of $0 is a price, not a missing one.
3. **Given** three firearms added to the collection one after another, **When** the user chooses Sort by: Date added, **Then** the one added last is first.
4. **Given** that sort and a firearm added first, **When** the user edits that firearm and saves it, **Then** under Sort by: Last changed it is listed first, and under Sort by: Date added it stays last.
5. **Given** firearms added in one import, all in the same second, **When** the list is sorted by Date added, **Then** they are listed by make, then model, A to Z, after any firearm added later.
6. **Given** firearms made in 1943, 1978 and 2024, and one with no year of manufacture, **When** the user chooses Sort by: Year of manufacture, **Then** the order is 2024, 1978, 1943, then the one with no year; **and When** they choose "Oldest first", **Then** it is 1943, 1978, 2024, then the one with no year.
7. **Given** the list sorted by Date acquired, **When** the user switches to tiles, **Then** each tile shows the same "Acquired …" line.

---

### User Story 3 - Sort Within Groups, Search Results and Disposed Firearms (Priority: P2)

A collector who groups by type, searches for a maker, or shows disposed firearms wants the sort to apply to what they see: inside each group, to the search results, and to the disposed firearms shown with the active ones.

**Why this priority**: The issue asks for sorting to work with grouping and search; without it the sort would be lost the moment either is used.

**Independent Test**: Choose a sort, then group by type, search, and show disposed firearms; confirm each time that the groups keep their usual order and the firearms inside each group follow the sort, and that the search results and the disposed firearms follow it too.

**Acceptance Scenarios**:

1. **Given** Sort by: Est. value and Group by: Type, **When** the list is shown, **Then** the groups are in their usual order (Handgun, Rifle, Shotgun) and the firearms inside each group are highest value first.
2. **Given** Sort by: Date acquired, **When** the user searches for "Colt", **Then** the matching firearms are listed newest acquisition first.
3. **Given** Sort by: Est. value and disposed firearms shown, **When** the list is shown, **Then** the disposed firearms are placed among the active ones by their own value.
4. **Given** a sort other than the default, **When** the user clears the search, resets the filters, or changes the grouping or the view, **Then** the sort is unchanged.
5. **Given** Sort by: Est. value, **When** the user exports "Current results", **Then** the spreadsheet lists the firearms in the order the page shows them, group by group when the page is grouped.

---

### User Story 4 - Return to the Usual Order (Priority: P2)

After sorting, the collector wants the familiar order back: make, then model, A to Z, the order the collection has always been listed in.

**Why this priority**: The default order must stay one choice away, and is what the page shows each time a database is opened.

**Independent Test**: From any sort, choose Sort by: Make & model; confirm the list is in today's order. Close and reopen the database; confirm the sort is Make & model.

**Acceptance Scenarios**:

1. **Given** Sort by: Est. value, **When** the user chooses Sort by: Make & model, **Then** the list is ordered by make, then model, A to Z, as it is today.
2. **Given** Sort by: Make & model, **When** the user chooses "Z to A", **Then** the order is reversed.
3. **Given** any sort, **When** the database is closed and opened again, **Then** the sort is Make & model, A to Z.

---

### User Story 5 - Sort the Accessories Page the Same Way (Priority: P3)

A collector with optics, lights and suppressors wants the same sorting on the Accessories page: the most valuable accessory first, or the one bought most recently. The owner chose to give the Accessories page the same Sort by menu.

**Why this priority**: The issue asks to carry the pattern to any other list that gets sorting. The Accessories page has the same toolbar and the same value, price and date fields.

**Independent Test**: On the Accessories page, choose each sort; confirm the order, the default direction, the line under the name and missing values last, as on the collection page.

**Acceptance Scenarios**:

1. **Given** accessories valued $800, $1,450 and none, **When** the user chooses Sort by: Value on the Accessories page, **Then** the order is $1,450, $800, then the one with no value.
2. **Given** the Accessories page, **When** the user opens the Sort by menu, **Then** it offers Make & model, Value, Price paid, Date acquired, Date added and Last changed, and no Year of manufacture.
3. **Given** the Accessories page's sort, **When** the user goes to the collection page, **Then** the collection page's sort is its own, unchanged.

---

### Edge Cases

- A firearm with nothing recorded for the sorted attribute is listed after every firearm that has one, in both directions, and those with nothing recorded are in make, then model order among themselves.
- A value or price of $0 is recorded, and sorts as the lowest amount, not as missing.
- Firearms with the same value, price or date fall back to make, then model, A to Z, then the order they were added, so the order is the same every time the list is shown.
- An acquisition date is a whole date (year, month and day), so firearms acquired on the same day are a tie.
- "Date added" and "Last changed" are recorded to the second. A firearm never edited since it was added has the same "Last changed" as "Date added".
- Disposing of a firearm, reversing a disposal, or moving it to another insurance policy changes it, so it moves up under "Last changed", as the record page's "last changed" date already shows.
- A collection with no firearms shows the existing "Start the record" screen with no toolbar, as today.
- A collection of 10,000 firearms sorts within the same budget as a search.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The collection page MUST have a **Sort by** menu button beside "Group by" that lets the user choose what the list is ordered by and in which direction. The choices MUST be, in this order: Make & model (the default), Est. value (the estimated replacement value), Price paid, Date acquired, Year of manufacture, Date added and Last changed.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): the menu also offers **Value updated** and **Last verified**, after Last changed (023 FR-016)._
- **FR-002**: Each choice MUST have a usual direction, applied when it is chosen: highest first for amounts, newest first for dates and the year of manufacture, A to Z for Make & model. The menu's "Order" part MUST offer that direction and its reverse, worded for the choice: "Highest first" and "Lowest first", "Newest first" and "Oldest first", or "A to Z" and "Z to A".
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): Value updated and Last verified are Oldest first by usual, the dates to look at being the oldest (023 FR-016)._
- **FR-003**: Firearms with nothing recorded for the chosen attribute MUST be listed after all the others in both directions. A recorded $0 MUST count as a value.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): under Value updated and Last verified, a record with no date sorts as older than any date, first going up and last going down; under Value updated, those with no value still come last both ways (023 FR-016)._
- **FR-004**: Firearms that tie on the chosen attribute, and those with nothing recorded, MUST be ordered by make, then model, A to Z, then the order in which they were added, in both directions. Under Make & model, firearms with the same make and model MUST be in the order in which they were added.
- **FR-005**: Dates MUST sort by their calendar order; "Date added" and "Last changed" MUST sort by the time, to the second, the record was added and last changed.
- **FR-006**: The sort MUST apply within each group, leaving the groups in their usual order, and MUST apply to search results and to disposed firearms when they are shown, which are placed among the active ones by their own value of the attribute.
- **FR-007**: The sort MUST apply alike to the list and tile views.
- **FR-008**: The Sort by button MUST name the current choice and show an arrow for the direction on screen, and its accessible name MUST state both ("Sort by, Est. value, highest first"). The button and menu MUST be operable by keyboard alone and follow the "Group by" menu's pattern.
- **FR-009**: The sort MUST be kept while the user moves between pages and records, as the search, grouping and filters are, and MUST start at Make & model, A to Z, each time a database is opened. It is not stored in the database or the machine's settings.
- **FR-010**: Clearing the search, resetting the filters, changing the grouping and switching the view MUST NOT change the sort.
- **FR-011**: When the list is sorted by Price paid, Date acquired, Year of manufacture, Date added or Last changed, each firearm MUST show that value as a quiet line under its serial number in the list layout, and the same line on its tile ("Paid $1,100", "Acquired Nov 15, 2024", "Made in 1978", "Added Nov 16, 2026", "Changed Nov 28, 2026"). A firearm with nothing recorded for it MUST show no line. Sorting by Est. value or Make & model, which the list already shows, MUST add no line.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): sorted by Value updated or Last verified, each record shows that date's line from 023, "Never verified" and "Value date not recorded" included (023 FR-012)._
- **FR-012**: Export's "Current results" MUST list the firearms in the order the page shows them, group by group when the page is grouped, followed, as today, by the firearms mounted on them that the results don't hold.
- **FR-013**: The Accessories page MUST have the same Sort by menu with the same choices less Year of manufacture, its value choice named "Value" as its column is, the same usual directions, the same line (FR-011), under the serial number or, for an accessory with none, under its name, and the same missing-value and tie rules, ties falling back to make, then model, then kind (in the kinds list's order), then the order in which they were added, as the page orders accessories today. Its sort MUST be its own, independent of the collection page's, and MUST follow FR-009 and FR-010.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): the Accessories page gains the same two choices (023 FR-016)._
- **FR-014**: Sorting MUST stay within the search budget: the sorted list returns within 500 ms at 10,000 records, for every attribute and direction, with and without a search and a grouping.
- **FR-015**: The order of the Insurance page's lists, the value summary, the attention banner and the record pages MUST be unchanged.
  _Amended by [spec 039](../039-niter-colors/spec.md): the attention banner is now the coverage summary, which sorting doesn't change (039 FR-007, FR-010)._

### Key Entities

- **Sort choice** (per list page): an attribute and a direction, beside the search, the grouping, the filters and the view in the page's browse state. Not stored.
- **Firearm** (existing, 001): the sortable attributes are already recorded on it: make and model, estimated value, acquisition price, acquisition date, year of manufacture, when it was added and when it was last changed.
- **Accessory** (existing, 006): the same attributes, less the year of manufacture, which it doesn't record.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every sort choice and both directions, the list's order matches the rules (FR-002 to FR-006) for every firearm: none out of place, with and without a grouping, a search and disposed firearms shown.
- **SC-002**: At 10,000 firearms, the sorted list is returned within 500 ms for every attribute and direction, with and without a search and a grouping.
- **SC-003**: From any sort, one choice returns the list to the usual make and model order.
- **SC-004**: The Sort by control can be reached and operated by keyboard alone, and its accessible name states the attribute and direction, as the "Group by" control's states its choice.
- **SC-005**: The same sort shows the same order every time the list is shown, with no change to the records in between.

## Assumptions

- "Replacement value" is the estimated replacement value the list shows as "Est. value"; "date added" is when the record was created and "date edited" is when it was last changed, which the record page already shows as "Record added" and "last changed". The menu uses the list's, the form's and the record page's words: "Est. value" (the list's column), "Price paid", "Date acquired" and "Year of manufacture" (the form's labels), "Date added" and "Last changed".
- The toolbar reads, in order: the search box, Group by, Sort by, Filter, Reset all (021), then the List/Tiles switch.
- Every recorded acquisition date is a whole date (the form and the import accept only full dates), so dates compare correctly in calendar order.
- Money is in whole dollars, as everywhere in the app.
- The sort reorders the list; it never hides a firearm. The filters (spec 021, issue #14) choose which firearms are listed and the sort their order, so the two are independent and "Reset all" leaves the sort alone, as it leaves the grouping.
- Groups keep their own order (alphabetical, or the fixed orders for origin, action and registration). Reordering the groups themselves is not asked for.
- No data changes: every sortable attribute is already recorded, so no schema step, import column or seed record is added.

## Relationship to Other Features

- **001**: FR-012's grouping and FR-013's search keep their meaning; the order inside a group and of search results now follows the sort. The `list_firearms` contract gains the sort input. FR-011's two layouts both follow the sort.
- **006**: FR-016's Accessories page gets the same control (FR-013), and `list_accessories` gains the sort input.
- **021 (#14, photo filter, merged first)**: added the Filter menu and "Reset all" to the same toolbar. The sort sits beside "Group by" and Filter in the same menu-button pattern; "Reset all" doesn't reset it.
- **#243, #244 (value last updated, last physically verified, queued)**: may add dates that could later be sortable. Not built here.

## Source Request

This feature was filed as GitHub issue #45, "Sort the collection by value, price paid, date acquired, date added, date edited and more", and pulled into the 0.2.0 milestone on 2026-11-28.

**The issue, as filed:**

> New feature, not yet specified. Run it through `/speckit-specify`. The spec's `## Source Request` section should quote the request below verbatim.
>
> ## Original request
>
> > Create a github issue for a new feature: ability to sort the collection. Should be able to sort by different attributes, such as replacement value, price paid, date acquired, date added, date edited, and possibly others.
>
> ## Why
>
> The collection list is always ordered by make, then model (`ORDER BY f.make, f.model` in `list_firearms`). The only control over the order is grouping (type, caliber, make, origin, cartridge, action). There is no way to ask "what are my most valuable firearms", "what did I buy most recently" or "what did I touch last".
>
> ## What exists today
>
> - `estimated_value` (the replacement value), `acquisition_price`, `acquisition_date`, `disposition_date`, `created_at` and `updated_at` are all stored on `firearms`. "Date added" is `created_at` and "date edited" is `updated_at`.
> - `FirearmSummary` carries only `estimated_value` of those, so the list would need the extra sort columns, or the sort has to happen in SQL, without decoding every column (the 10,000-record budget, Principle IV).
> - Grouping sorts the groups themselves (`groups.sort_by...` in `list_firearms`). How a chosen sort applies inside each group, and whether it ever reorders the groups, has to be settled.
>
> ## Things to settle in the spec
>
> - **Which attributes.** Requested: replacement value, price paid, date acquired, date added, date edited. Candidates for "others": make/model (today's order), nickname, caliber, year of manufacture, condition, status, disposition date and price (when disposed firearms are shown), barrel length, capacity, and insured or scheduled coverage amount.
> - **Direction.** Ascending and descending for each, with a sensible default direction per attribute (values and dates newest or highest first, names A to Z).
> - **Missing values.** Many of these fields are optional. Put firearms with no value last in both directions, and say so, as `Cartridge` and `ActionType` grouping already do for the firearms that have none.
> - **Ties.** Fall back to make, then model, then id, so the order is stable.
> - **Interaction with grouping and search.** Sort within each group. A full-text search result is sorted the same way.
> - **Persistence.** Whether the choice is remembered between sessions, per database or per machine (`machine.json`), or resets on open. Settings live in the database file or `machine.json`, so pick where.
> - **Controls.** Where the sort control lives beside the existing group-by control, that it is keyboard-operable, and that it says the current sort and direction. Carry the same pattern to any other list that gets sorting.
> - **Dates and money.** Dates are stored as text, so check that they compare correctly, including partial dates if any are allowed. Money is whole dollars (`src/lib/money.ts`).
>
> ## Implementation notes
>
> - Add a `sort` input to `list_firearms` (an enum plus a direction, like `GroupBy`), and update `contracts/tauri-commands.md`.
> - Sort in SQL, in the same statement, so the 500ms search and 1s action budgets at 10,000 items hold. Check whether an index is needed for any attribute.
> - Mirror the input in `src/features/firearms` types and service.
> - Tests: `ops` tests against real persistence for each attribute, both directions, missing values, ties, and combined with grouping and search. Component tests for the control, and a walk entry in `e2e/screenshots/screens.e2e.ts` if it adds a screen or state.
> - Update the human-testing seed only if a sortable column is new. The listed ones already exist.
>

**The owner's words, 2026-11-28, on pulling 1.0.0 issues into 0.2.0:**

> For planning purposes, I'd like to get as many features done as possible (without sacrificing quality) for 0.2.0.

Approving that pull, including this issue:

> yes but there are still the 5 hour usage windows to deal with no matter what, so maintain the number of concurrent workers limit (4)

**The owner's answers, 2026-11-29**, are quoted under [Clarifications](#clarifications).
