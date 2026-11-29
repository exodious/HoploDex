# Feature Specification: Value and Verification Dates

**Feature Branch**: `fm/hoplodex-243-244-value-and-audit-dates`

**Created**: 2026-11-29

**Status**: Draft

**Input**: GitHub issues #243, "Show when each estimated value was last updated, and find values that are out of date", and #244, "Audit: record when each item was last physically verified as present". Each firearm and accessory gains two dates: when its estimated replacement value was last updated, and when it was last physically verified as present. The collector can see both on the record and in the lists, and find the records whose date is older than a period they choose. The two issues are specified together because they share that shape. The issues are reproduced under [Source Request](#source-request) so this spec stands on its own.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See How Old a Value Is (Priority: P1)

A collector opens a firearm's record before renewing their insurance. Under its replacement value, a quiet line says when the value was last updated. Having checked the market, they find the value still right and choose **Still current**, and the line now says it was updated today. On another record they change the amount in the form, and its date becomes today without their touching it.

**Why this priority**: The core of #243: today nothing tells the collector how old a value is.

**Independent Test**: Create a record with a value, check its date is today; change only its notes and check the date is unchanged; change the amount and check the date; use Still current on a record with an older date and check it is today; clear the value and check the date is gone.

**Acceptance Scenarios**:

1. **Given** a new firearm saved with an estimated value, **When** its record opens, **Then** the Replacement value shows "Updated <today>".
2. **Given** a firearm whose value was updated on an earlier day, **When** the user edits its notes and saves, **Then** its value date is unchanged.
3. **Given** the same firearm, **When** the user changes the amount and saves, **Then** its value date is today.
4. **Given** a firearm whose value was updated on an earlier day, **When** the user chooses Still current on its record, **Then** its value date is today and the amount is unchanged.
5. **Given** a firearm with a value, **When** the user clears the amount and saves, **Then** it has no value date and counts as having no estimated value (020 FR-001).
6. **Given** a firearm with a value of $0, **When** its record opens, **Then** it shows its value date like any other value.
7. **Given** the edit form, **When** the user changes the amount, **Then** the Value updated field fills in with today, and the user can change it to another past date before saving, which is the date saved.

---

### User Story 2 - Find the Values Most in Need of a Fresh Look (Priority: P1)

Once a year the collector reviews their values. On the collection page they choose Filter → Value updated: Over a year ago, and the list narrows to the firearms whose value was last updated more than a year ago or has no date recorded, each showing its date under its serial number. They sort by Value updated to see the oldest first.

**Why this priority**: The other half of #243: finding the values that drifted.

**Independent Test**: In a collection with values dated today, 8 months ago, 2 years ago and not recorded, and one firearm with no value, try each Value updated choice and the sort, in both directions, and check exactly which firearms are listed and in what order.

**Acceptance Scenarios**:

1. **Given** firearms whose values were updated today, 8 months ago and 2 years ago, one whose value date is not recorded and one with no value, **When** the user chooses Value updated: Over a year ago, **Then** the list shows exactly the one updated 2 years ago and the one not recorded, each with its line ("Value updated <date>", "Value date not recorded"), and the Filter button counts the filter.
2. **Given** the same firearms, **When** the user chooses Over 6 months ago, **Then** the one updated 8 months ago is listed too; **and When** they choose Not recorded, **Then** only the one not recorded is listed.
3. **Given** the same firearms, **When** the user chooses Sort by: Value updated, **Then** the order is not recorded, 2 years ago, 8 months ago, today, then the firearm with no value, and the Sort by button reads "Value updated" with an upward arrow; **and When** they choose Newest first, **Then** the order is today, 8 months ago, 2 years ago, not recorded, then the firearm with no value.
4. **Given** a value-date filter on, **When** the user chooses Reset all, **Then** the filter is back to Any.
5. **Given** a value-date filter on, **When** the user opens Export, **Then** "Current results" exports exactly the firearms listed (021 FR-012).

---

### User Story 3 - Record a Physical Check of the Collection (Priority: P1)

Once a year the collector checks that everything is in the safe. They sort the collection by Last verified and filter it to Over a year ago; each row shows when it was last verified and a **Mark verified** link. They go down the list, clicking Mark verified on each item they see. Each row then says "Verified today" with **Undo**, and stays in place until they leave the list. An item they can't find they leave unmarked, and later mark as lost or stolen if it doesn't turn up.

**Why this priority**: The core of #244.

**Independent Test**: In a collection with items never verified and verified on earlier dates, filter and sort by Last verified, mark some from the list and one from its record page, use Undo on one, and check each record's date and the list afterwards.

**Acceptance Scenarios**:

1. **Given** a firearm never verified, **When** its record opens, **Then** its Last verified cell reads "Never" with a Mark verified action; **and When** the user chooses it, **Then** it reads today's date.
2. **Given** the list sorted by Last verified, **When** it is shown, **Then** each row shows "Verified <date>" or "Never verified" under its serial number with a Mark verified link.
3. **Given** that list, **When** the user chooses Mark verified on a row, **Then** the record is verified today, the row reads "Verified today" with Undo and keeps its place; **and When** the user chooses Undo, **Then** the record's date goes back to what it was.
4. **Given** a row marked from the filtered list (Over a year ago), **When** the user leaves the page and comes back, **Then** that record is no longer listed.
5. **Given** a firearm with an accessory mounted on it, and an accessory mounted on that, **When** the user marks the firearm verified, **Then** all three are verified today, and the confirmation names what was mounted.
6. **Given** the list neither sorted nor filtered by Last verified, **When** it is shown, **Then** no row shows a Mark verified link.
7. **Given** a disposed firearm, **When** its record opens, **Then** it shows its dates but offers neither Mark verified nor Still current.

---

### User Story 4 - Find What Hasn't Been Checked (Priority: P2)

The collector wants to see which items were never checked, or not for six months. Filter → Last verified offers Over 6 months ago, Over a year ago, Over 2 years ago and Never.

**Why this priority**: #244's "find the items that haven't been verified recently"; it shares User Story 2's mechanism.

**Independent Test**: As User Story 2's, with the verification dates.

**Acceptance Scenarios**:

1. **Given** items verified today, 8 months ago and 2 years ago and one never verified, **When** the user chooses Last verified: Over a year ago, **Then** exactly the one from 2 years ago and the one never verified are listed; **and When** they choose Never, **Then** only the one never verified is.
2. **Given** both a Value updated and a Last verified filter on, **When** the list is shown, **Then** it holds only the records that meet both, and each row shows both lines.

---

### User Story 5 - The Same on the Accessories Page (Priority: P2)

Accessories have values and can be lost, so the Accessories page has the same Filter and Sort entries, the same lines and the same Mark verified link, and each accessory's record shows both dates with both actions.

**Independent Test**: Repeat User Stories 1 to 4's main scenarios on accessories.

**Acceptance Scenarios**:

1. **Given** an accessory, **When** its value changes, it is marked Still current or Mark verified, **Then** its dates change as a firearm's do.
2. **Given** the Accessories page, **When** the user filters or sorts by either date, **Then** it behaves as the collection page does, independently of it (021 FR-013, 022 FR-013).

---

### User Story 6 - Dates Travel With the Spreadsheet (Priority: P3)

The collector exports their collection, adds appraisal dates in their spreadsheet program and imports it back, replacing the records. The dates they typed are kept; where they left the date blank and changed the amount, the date becomes the import's day.

**Independent Test**: Export, check the two columns; import new rows and replacing rows with each combination of given or blank date and same or changed amount, and check each record's dates.

**Acceptance Scenarios**:

1. **Given** records with both dates, **When** the user exports, **Then** the firearm and accessory tables have `value_updated` and `last_verified` columns holding them, blank where there is none.
2. **Given** a new row with a value and a blank `value_updated`, **When** it is imported, **Then** the record's value date is the import's day; **Given** a given date, **Then** that date.
3. **Given** a row replacing a record with the same amount and a blank `value_updated`, **When** it is imported, **Then** the record keeps its value date; **Given** a changed amount, **Then** the date is the import's day.
4. **Given** a row with `last_verified` blank, **When** it is imported as a new record, **Then** it is never verified; **When** it replaces a record, **Then** that record's verification date is cleared.
5. **Given** a row with a date in the future or one that isn't a date, **When** it is imported, **Then** the row is reported with the cell and nothing in it is saved.
6. **Given** a spreadsheet exported before this feature, with neither column, **When** it is imported, **Then** it imports as before, its new records' value dates are the import's day and replaced records' dates follow scenarios 3 and 4.

---

### Edge Cases

- **Existing records after the upgrade** have no value date ("Value date not recorded") and are never verified. Every "Over …" choice includes them, and they sort as the oldest.
- **A record with no estimated value** has no value date. It is left out of every Value updated choice except Any, since 020's "No estimated value" list finds it, and under Sort by: Value updated it comes after all the others in both directions (022 FR-003).
- **A disposed record** keeps its dates, shows them on its record, and offers no action. It is listed under the date filters and sorts only while Disposed is on Show (021 FR-003), placed by its own dates. Restoring it brings it back with the dates it had.
- **A mounted record** is marked verified with its host (User Story 3, scenario 5). Its own Mark verified marks only it and what is mounted on it.
- **Undo** puts back the record's previous date, including "never", and, after marking a firearm, the previous dates of what was mounted on it.
- **A date in the future** is refused in the form and on import, as Date acquired is. A date earlier than the record's acquisition is accepted.
- **"Today"** is the computer's local calendar day. "Over a year ago" means before the same day of the month a year ago (Feb 29 counts as Feb 28 in other years); "Over 6 months ago" and "Over 2 years ago" likewise.
- **A large collection** (10,000 records): each filter and sort returns within 500 ms; marking verified, with what is mounted, completes within the 1 s action budget.

## Requirements *(mandatory)*

### Functional Requirements

**Recording the value date (#243)**

- **FR-001**: Each firearm and accessory MUST have a **value date**: the calendar day its estimated replacement value was last set, changed or confirmed. A record with no estimated value MUST have no value date. A value of $0 is a value (020 FR-001).
- **FR-002**: Saving a record whose amount was set or changed, from the form or an import, MUST set its value date to today, unless a different date was given with it (FR-004). Saving with the amount unchanged MUST leave the value date as it was. Clearing the amount MUST clear the value date. No other change to a record (another field, a photo, a document, a mount, a policy, disposing or restoring it) changes the value date.
- **FR-003**: The record page of an active record with an estimated value MUST offer **Still current**, which sets its value date to today without changing the amount.
- **FR-004**: The firearm and accessory forms MUST have an optional **Value updated** date field next to the estimated value. When the amount is changed in the form, the field MUST be filled in with today; the user MAY change it to any past date. A value date given without an amount MUST be refused with a message at the field.

**Recording verification (#244)**

- **FR-005**: Each firearm and accessory MUST have a **verification date**: the calendar day it was last physically verified as present, or none ("never verified"). It records only the date.
- **FR-006**: The record page of an active record MUST offer **Mark verified**, which sets its verification date to today.
- **FR-007**: While the Collection or Accessories list is sorted or filtered by Last verified, each active row MUST offer a **Mark verified** link in its line. Choosing it MUST set the record's verification date to today, after which the row MUST read "Verified today" with **Undo** and keep its place in the list until the list is shown again. Undo MUST restore the previous date (or none).
- **FR-008**: Marking a firearm verified, from its record or a row, MUST also mark every active record mounted on it, at any depth, and say which ("Marked verified, with the Leupold VX-3 mounted on it."). The same holds for an accessory with records mounted on it.
- **FR-009**: The forms MUST have an optional **Last verified** date field, so a verification date can be entered for an earlier day or corrected.
- **FR-010**: A date in the future MUST be refused for either date, in the forms and on import.

**Showing the dates**

- **FR-011**: The record page MUST show the value date in the Replacement value cell of its title block ("Updated Mar 3, 2025", or "Not recorded"), with Still current beside it (FR-003), and the verification date in a **Last verified** cell ("Aug 14, 2025", or "Never"), with Mark verified beside it (FR-006). A record with no value shows no value date. A disposed record shows both dates without the actions.
- **FR-012**: In the Collection and Accessories lists, while the list is sorted or filtered by either date, each row MUST show that date in a quiet line under its serial number, as 022 FR-011's line: "Value updated Mar 3, 2025", "Value date not recorded", "Verified Aug 14, 2025", "Never verified". A row with no value shows no value line. When both dates apply, the row shows both, value first; a sort line for another field (022 FR-011) comes before them.

**Finding records**

- **FR-013**: The Filter menu of each list page (021 FR-001, FR-013) MUST gain two groups, after Photos: **Value updated** (Any, the default; Over 6 months ago; Over a year ago; Over 2 years ago; Not recorded) and **Last verified** (Any, the default; Over 6 months ago; Over a year ago; Over 2 years ago; Never). Each "Over …" choice MUST list the records whose date is before that day (Edge Cases) or that have none; Not recorded and Never list only those with none. The Value updated choices other than Any MUST leave out records with no estimated value.
- **FR-014**: These filters MUST behave as 021's: they combine with the search, the grouping and the other filters; count in the Filter button; are cleared by Reset all; narrow the heading's "N of M" and shown value (021 FR-009, FR-010); carry into Export's "Current results" (021 FR-012); are kept while moving between pages and reset each time a database is opened (021 FR-008).
- **FR-015**: The Sort by menu of each list page (022 FR-001, FR-013) MUST gain **Value updated** and **Last verified**, after Last changed, with **Oldest first** as their usual order and Newest first as the other. Records with no date MUST sort as older than any date; under Value updated, records with no estimated value MUST come after all the others in both directions (022 FR-003). Ties follow 022 FR-004.

**Upgrade, import and export**

- **FR-016**: The upgrade MUST add both dates to every firearm and accessory with none set: existing values are "not recorded" and existing items "never verified". It changes no other data, and runs with the backup every upgrade makes.
- **FR-017**: The firearm and accessory tables of an exported spreadsheet MUST have `value_updated` and `last_verified` columns, after `estimated_value` and after `acquisition_price` respectively, holding the dates as the other date columns do, blank where there is none.
- **FR-018**: On import, a given date MUST be kept and checked as the form checks it. A blank `value_updated` MUST follow FR-002: the import's day for a new record with a value or a replaced record whose amount changed; the stored date for a replaced record whose amount is unchanged; none for a record with no value. A blank `last_verified` MUST mean never verified, for a new record and for a replaced one. A spreadsheet without either column MUST import as one whose cells are all blank. The blank import spreadsheet (015) MUST include both columns.

**Everything else**

- **FR-019**: Filtering and sorting by either date MUST stay within the search budget: 500 ms at 10,000 records, for every choice, with and without a search, grouping and the other filters. Marking verified MUST complete within 1 s.
- **FR-020**: Every new control MUST be operable by keyboard and named for assistive technology: Still current and Mark verified name the record ("Mark Benelli M4 Super 90 verified"), the row link's Undo names it too, and the date lines are read as text.
- **FR-021**: The insurance totals, warnings, the coverage overview and the attention banner MUST be unchanged; an old value raises no warning.

### What this leaves out

- A history of past values: only the latest date is kept.
- A verification note, or where the item was found (#16, storage locations).
- Selecting several records to mark them together, and a step-by-step audit walk-through.
- A saved "out of date after" period, or any notice of out-of-date values outside the Filter and Sort menus.

### Key Entities

- **Value date** (new, on Firearm and Accessory): a calendar day, or none. Set by FR-002 to FR-004, cleared with the value.
- **Verification date** (new, on Firearm and Accessory): a calendar day, or none (never verified). Set by FR-006 to FR-009.
- **Filter choices** (021's browse state): gain Value updated and Last verified. Not stored.
- **Sort choices** (022's browse state): gain Value updated and Last verified. Not stored.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every record, its value date changes exactly when its amount is set, changed, cleared or confirmed, and on no other save.
- **SC-002**: For every filter choice of either date, with and without the other filters and a search, the list holds exactly the records the choice describes: none missing, none extra.
- **SC-003**: At 10,000 records, each filter and sort by either date returns within 500 ms, and marking a record verified completes within 1 s.
- **SC-004**: A collector can mark every item in a list verified with one action per item, without opening any record.
- **SC-005**: After the upgrade of a 0.1.0 or 0.1.1 database, every existing record reads "Value date not recorded" (when it has a value) and "Never verified", and nothing else in the database has changed.
- **SC-006**: A collection exported and imported back, replacing every record, has the same dates as before.

## Assumptions

- The dates are days, not times: the computer's local calendar day.
- A record's value was entered in HoploDex at some point between when it was added and when it was last changed, but the database doesn't record when, so existing records start with no value date rather than a guessed one.
- A missing item is already recorded with Mark disposed → Lost or stolen (001); this feature adds nothing for an item that isn't found.
- The Filter menu, Reset all and the heading's "N of M" are 021's, and the Sort by menu and its line are 022's; this feature adds entries to them and builds on whichever has landed.

## Relationship to Other Features

- **001**: the firearm record and form gain two dates; the spreadsheet format (contracts/spreadsheet-format.md) gains two columns. `_Amended by_` notes.
- **006**: the same for accessories (006 FR-001, contracts/spreadsheet-format.md).
- **015**: the blank import spreadsheet includes both columns.
- **020**: a record with no estimated value has no value date and stays found through 020's list; $0 is a value.
- **021**: the Filter menu gains two groups (FR-013, FR-014).
- **022**: the Sort by menu gains two choices whose usual order is Oldest first and whose undated records sort first, departing from 022 FR-002 and FR-003 for these two only (FR-015); its line gains the two dates (FR-012).
- **#16 (storage locations)**: an audit by location can build on the verification date.

## Source Request

These features were filed as GitHub issues #243 and #244 (labels `new feature`, `needs spec`; milestone 0.2.0).

**The owner's words, 2026-11-28, on pulling 1.0.0 issues into 0.2.0:**

> For planning purposes, I'd like to get as many features done as possible (without sacrificing quality) for 0.2.0.

Approving that pull, including these issues:

> yes but there are still the 5 hour usage windows to deal with no matter what, so maintain the number of concurrent workers limit (4)

**Issue #243, "Show when each estimated value was last updated, and find values that are out of date", as filed:**

> New feature, not yet specified. Run it through `/speckit-specify`.
>
> ## Request
>
> Show when each record's estimated replacement value was last updated, and filter the collection to records whose value hasn't been updated within a period the collector chooses (for example, more than a year ago).
>
> ## Why
>
> Replacement values drift with the market. Keeping them current is what keeps the insurance coverage checks meaningful: a blanket policy that looks sufficient against values set years ago may be well short today. Today there's no way to tell how old a value is, or to find the values most in need of a fresh look.
>
> ## Questions for the spec
>
> - What counts as an update: any save of the value field, only a change to the amount, or also an explicit "still correct" confirmation without changing the amount.
> - Where the date shows: the record's page, the collection and Accessories lists (as a column), the value summary or insurance page.
> - How the period is defined: a fixed choice at filter time, a saved setting, or both; whether stale values are also flagged (a count on the value summary, a quiet notice) or only filterable.
> - Records with no value (see #57) and disposed records: included, left out, or their own case.
> - Existing records: what date they start with after the upgrade (unknown, the record's last edit date, or the upgrade date), and how the upgrade migration records it.
> - Import and export: whether the date is a spreadsheet column, and what an import that changes a value does to it.
> - Optional: a history of past values rather than only the latest date.
>
> ## Related
>
> - #57 (records with no estimated value)
> - #45 (sort by value, date edited and more)
> - #16 (storage locations and per-location blanket insurance)
> - #244 (audit: when each item was last physically verified)

**Issue #244, "Audit: record when each item was last physically verified as present", as filed:**

> New feature, not yet specified. Run it through `/speckit-specify`.
>
> ## Request
>
> An audit feature: record the date each item was last verified, meaning it was physically located and confirmed present, and find the items that haven't been verified recently.
>
> ## Why
>
> A periodic physical inventory confirms the collection matches its records, which matters for insurance claims and for noticing a loss early. The app has nowhere to record that an item was checked, or when.
>
> ## Questions for the spec
>
> - How verification is recorded: per record (a "verified today" action on its page), in bulk (select several in a list and mark them verified), or as an audit session that walks through the collection and records which items were found and which weren't.
> - What happens to an item that isn't found during an audit: nothing, a note, or a status the collector can act on.
> - Whether a verification records only the date, or also where the item was found (see #16) and a note.
> - Filtering and sorting by last-verified date, and finding items never verified or not verified within a chosen period.
> - Which records it covers: firearms only, or accessories too; disposed records left out.
> - Import and export: whether the date is a spreadsheet column.
> - Existing records start as never verified after the upgrade.
>
> ## Related
>
> - #16 (storage locations), which an audit by location would build on
> - #243 (when each estimated value was last updated)
