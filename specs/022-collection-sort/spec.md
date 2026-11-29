# Feature Specification: Sort the Collection

**Feature Branch**: `fm/hoplodex-045-collection-sort`

**Created**: 2026-11-29

**Status**: Draft

**Input**: GitHub issue #45, "Sort the collection by value, price paid, date acquired, date added, date edited and more": let users sort the collection by different attributes, such as replacement value, price paid, date acquired, date added and date edited, and possibly others, within the search budget of 500 ms at 10,000 items. The issue is reproduced under [Source Request](#source-request) so this spec stands on its own.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See the Most Valuable Firearms First (Priority: P1)

A collector reviewing their insurance wants to see which firearms are worth the most. On the collection page they open the **Sort by** menu and choose Est. value, and the list puts the most valuable firearm first and the least valuable last, with the firearms that have no value recorded after all of them. Choosing "Lowest first" turns the order around, the firearms with no value still last.

**Why this priority**: "What are my most valuable firearms" is the question the issue opens with, and value is the field the list already shows, so this story alone makes sorting useful.

**Independent Test**: In a collection where firearms have different values and some have none, sort by Est. value; confirm the order is highest to lowest with the unvalued ones last, then lowest to highest with the unvalued ones still last, in list and tile views.

**Acceptance Scenarios**:

1. **Given** five active firearms valued $3,200, $450, $1,300, none and $350, **When** the user chooses Sort by: Est. value, **Then** the list shows them in the order $3,200, $1,300, $450, $350, then the one with no value, and the Sort by button reads that the list is sorted by Est. value, highest first.
2. **Given** that sort, **When** the user chooses "Lowest first", **Then** the order is $350, $450, $1,300, $3,200, then the one with no value.
3. **Given** two firearms with the same value, **When** the list is sorted by Est. value in either direction, **Then** those two are listed by make, then model, A to Z, in both directions.
4. **Given** that sort, **When** the user switches between list and tile views, **Then** both show the firearms in the same order.
5. **Given** that sort, **When** the user goes to another page and back, **Then** the list is still sorted the same way.

---

### User Story 2 - Find What Was Bought, Added or Changed Most Recently (Priority: P1)

A collector wants to see what they bought most recently, what they added to the record last, or which records they touched last. They choose Sort by: Date acquired, Price paid, Date added or Last changed, and the list orders itself by that, newest or highest first by default.

**Why this priority**: The other questions the issue names ("what did I buy most recently", "what did I touch last"); together with User Story 1 these are the five attributes the owner asked for.

**Independent Test**: For each of Price paid, Date acquired, Date added and Last changed, choose it, confirm the default direction (highest or newest first) and the reverse, and confirm the firearms with nothing recorded are last both ways.

**Acceptance Scenarios**:

1. **Given** firearms acquired on 2019-03-02, 2024-11-15 and 2021-06-30, and one with no acquisition date, **When** the user chooses Sort by: Date acquired, **Then** the order is 2024-11-15, 2021-06-30, 2019-03-02, then the one with no date; **and When** they choose "Oldest first", **Then** it is 2019-03-02, 2021-06-30, 2024-11-15, then the one with no date.
2. **Given** firearms bought for $1,100, $0 and $640, and one with no price recorded, **When** the user chooses Sort by: Price paid, **Then** the order is $1,100, $640, $0, then the one with no price: a price of $0 is a price, not a missing one.
3. **Given** three firearms added to the collection one after another, **When** the user chooses Sort by: Date added, **Then** the one added last is first.
4. **Given** that sort and a firearm added first, **When** the user edits that firearm and saves it, **Then** under Sort by: Last changed it is listed first, and under Sort by: Date added it stays last.
5. **Given** firearms added in one import, all in the same second, **When** the list is sorted by Date added, **Then** they are listed by make, then model, A to Z, after any firearm added later.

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
5. **Given** Sort by: Est. value, **When** the user exports "Current results", **Then** the spreadsheet lists the firearms in the order the page shows them.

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

A collector with optics, lights and suppressors wants the same sorting on the Accessories page: the most valuable accessory first, or the one bought most recently.

**Why this priority**: The issue asks to carry the pattern to any other list that gets sorting. The Accessories page has the same toolbar and the same value, price and date fields.

**Independent Test**: On the Accessories page, choose each sort; confirm the order, the default direction and missing values last, as on the collection page.

**Acceptance Scenarios**:

1. **Given** accessories valued $800, $1,450 and none, **When** the user chooses Sort by: Est. value on the Accessories page, **Then** the order is $1,450, $800, then the one with no value.
2. **Given** the Accessories page's sort, **When** the user goes to the collection page, **Then** the collection page's sort is its own, unchanged.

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

- **FR-001**: The collection page MUST have a **Sort by** control beside "Group by" that lets the user choose what the list is ordered by and in which direction. The choices MUST include at least: Make & model (the default), Est. value (the estimated replacement value), Price paid, Date acquired, Date added and Last changed. [NEEDS CLARIFICATION: which further attributes, if any, does the menu offer (the issue's candidates: year of manufacture, nickname, caliber, condition, status, disposition date and price, barrel length, capacity, coverage amount)?]
- **FR-002**: Each choice MUST have a default direction applied when it is chosen: highest first for amounts, newest first for dates, A to Z for Make & model. The user MUST be able to reverse it.
- **FR-003**: Firearms with nothing recorded for the chosen attribute MUST be listed after all the others in both directions. A recorded $0 MUST count as a value.
- **FR-004**: Firearms that tie on the chosen attribute, and those with nothing recorded, MUST be ordered by make, then model, A to Z, then the order in which they were added, in both directions. Under Make & model, firearms with the same make and model MUST be in the order in which they were added.
- **FR-005**: Dates MUST sort by their calendar order; "Date added" and "Last changed" MUST sort by the time, to the second, the record was added and last changed.
- **FR-006**: The sort MUST apply within each group, leaving the groups in their usual order, and MUST apply to search results and to disposed firearms when they are shown, which are placed among the active ones by their own value of the attribute.
- **FR-007**: The sort MUST apply alike to the list and tile views.
- **FR-008**: The control MUST say the current attribute and direction on screen and in its accessible name, and MUST be operable by keyboard alone, following the pattern of the "Group by" control.
- **FR-009**: The sort MUST be kept while the user moves between pages and records, as the search, grouping and filters are, and MUST start at Make & model, A to Z, each time a database is opened. It is not stored in the database or the machine's settings.
- **FR-010**: Clearing the search, resetting the filters, changing the grouping and switching the view MUST NOT change the sort.
- **FR-011**: When the list is sorted by an attribute the list layout doesn't show, the list MUST show that attribute's value for each firearm. [NEEDS CLARIFICATION: does the list show the sorted attribute (a column in the list, a line on each tile) when it isn't already shown, or only reorder?]
- **FR-012**: Export's "Current results" MUST list the firearms in the order the page shows them.
- **FR-013**: The Accessories page MUST have the same Sort by control, with the same choices that apply to accessories, the same defaults, missing-values and tie rules (ties by make, then model, then kind, then the order in which they were added), independent of the collection page's sort. [NEEDS CLARIFICATION: does the Accessories page get sorting now, or only the collection page?]
- **FR-014**: Sorting MUST stay within the search budget: the sorted list returns within 500 ms at 10,000 records, for every attribute and direction, with and without a search and a grouping.
- **FR-015**: The order of the Insurance page's lists, the value summary, the attention banner and the record pages MUST be unchanged.

### Key Entities

- **Sort choice** (per list page): an attribute and a direction, beside the search, the grouping, the filters and the view in the page's browse state. Not stored.
- **Firearm** (existing, 001): the sortable attributes are already recorded on it: estimated value, acquisition price, acquisition date, when it was added and when it was last changed.
- **Accessory** (existing, 006): the same attributes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every sort choice and both directions, the list's order matches the rules (FR-002 to FR-006) for every firearm: none out of place, with and without a grouping, a search and disposed firearms shown.
- **SC-002**: At 10,000 firearms, the sorted list is returned within 500 ms for every attribute and direction, with and without a search and a grouping.
- **SC-003**: From any sort, one choice returns the list to the usual make and model order.
- **SC-004**: The Sort by control can be reached and operated by keyboard alone, and its accessible name states the attribute and direction, as the "Group by" control's states its choice.
- **SC-005**: The same sort shows the same order every time the list is shown, with no change to the records in between.

## Assumptions

- "Replacement value" is the estimated replacement value the list shows as "Est. value"; "date added" is when the record was created and "date edited" is when it was last changed, which the record page already shows as "Record added" and "last changed". The control uses the list's and record page's words.
- Every recorded acquisition date is a whole date (the form and the import accept only full dates), so dates compare correctly in calendar order.
- Money is in whole dollars, as everywhere in the app.
- The sort reorders the list; it never hides a firearm. The filters (spec 021, issue #14) choose which firearms are listed and the sort their order, so the two are independent and "Reset all" leaves the sort alone, as it leaves the grouping.
- Groups keep their own order (alphabetical, or the fixed orders for origin, action and registration). Reordering the groups themselves is not asked for.
- No data changes: every sortable attribute is already recorded, so no schema step, import column or seed record is added.

## Relationship to Other Features

- **001**: FR-012's grouping and FR-013's search keep their meaning; the order inside a group and of search results now follows the sort. The `list_firearms` contract gains the sort input. FR-011's two layouts both follow the sort.
- **006**: FR-016's Accessories page gets the same control (FR-013), and `list_accessories` gains the sort input.
- **021 (#14, photo filter, in flight)**: adds the Filter menu and "Reset all" to the same toolbar. The sort sits beside "Group by" and Filter in the same menu-button pattern; "Reset all" doesn't reset it.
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
