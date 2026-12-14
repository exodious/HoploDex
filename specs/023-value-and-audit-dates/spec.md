# Feature Specification: Value and Verification Dates

**Feature Branch**: `fm/hoplodex-243-244-value-and-audit-dates`

**Created**: 2026-11-29

**Status**: Clarified

**Input**: GitHub issues #243, "Show when each estimated value was last updated, and find values that are out of date", and #244, "Audit: record when each item was last physically verified as present". Each firearm and accessory gains two dates: when its estimated replacement value was last updated, and when it was last physically verified as present. The collector can see both on the record and in the lists, and find the records whose date is older than a period they choose. The two issues are specified together because they share that shape. The issues are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-11-29

The owner was given twelve decisions (D1 to D12), each with options, a recommendation and mockups drawn in the application's own styles over the human-testing collection, and answered:

> D3 C - having a checkbox sets up for other bulk changes in the future.
>
> D6 B - users using this feature may have differing standards of when they want to update their values. Default to 1 year. Minimize the text on the filtering menu to keep it from growing too long vertically.
>
> D7 B
>
> I trust that in the actual implementation that the new fields on the record page will get a little extra care? The mockup shows some vertical misalignment vs the existing fields that is jarring.
>
> All other recommended

- Q: What counts as updating a value? → A: Setting or changing the amount, from the form or an import, records today; a **Still current** action records today without changing the amount; clearing the amount clears the date. Saving any other change leaves the date alone (FR-002, FR-003).
- Q: Can the collector type or correct the dates? → A: Yes: the forms get optional **Value updated** and **Last verified** date fields; Value updated fills in with today when the amount changes and can be set to an appraisal's date (FR-004, FR-009).
- Q: How is an item marked verified? → A: On its record page, and by ticking rows in the Collection and Accessories lists and choosing **Mark verified** for all of them at once. The row selection is built for this action and for later bulk actions to reuse (FR-006, FR-007).
- Q: What happens to an item that isn't found? → A: Nothing new: the collector leaves it unmarked, and records a loss with the existing Mark disposed → Lost or stolen.
- Q: Does marking a firearm verified cover what's mounted on it? → A: Yes, every record mounted on it at any depth (FR-008).
- Q: Where do the dates show? → A: In the record page's title block, aligned with its other fields: a quiet "Updated <date>" line under the Replacement value and a **Last verified** cell; in the lists as a quiet line under the serial number while the list is sorted or filtered by that date (FR-011, FR-012).
- Q: How does the collector find records whose date is too old? → A: One saved period per date, per database, set in Database settings, 1 year to start with. The Filter menu offers each date's "Any" and "Over <period> ago", and nothing longer. The Sort by menu gains both dates, oldest first, undated records first (FR-013 to FR-016).
- Q: Is an out-of-date value flagged anywhere else? → A: Yes: a quiet line on the Insurance page, using the saved period (FR-017).
- Q: Which records take part? → A: Firearms and accessories alike. Disposed records keep their dates, offer no action, and are listed only while Disposed is on Show. Records with no estimated value have no value date and are left out of the value filter; $0 is a value (FR-001, FR-013).
- Q: What do existing records start with? → A: No value date ("not recorded"), counted as out of date; never verified (FR-019).
- Q: Spreadsheet import and export? → A: `value_updated` and `last_verified` columns, exported and imported (FR-020, FR-021).
- Q: A history of past values? → A: No, only the latest date.
- Q: What does a verification record? → A: Only the date.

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
8. **Given** a record page, **When** it is shown on Linux, macOS or Windows, **Then** the new line and cell line up with the title block's other fields: each cell's label on one line with the others in its row, and its value on one line with theirs.

---

### User Story 2 - Find the Values Most in Need of a Fresh Look (Priority: P1)

Once a year the collector reviews their values. On the collection page they choose Filter → Value updated: Over a year ago, and the list narrows to the firearms whose value was last updated more than a year ago or has no date recorded, each showing its date under its serial number. They sort by Value updated to see the oldest first. The Insurance page has already told them how many values are that old.

**Why this priority**: The other half of #243: finding the values that drifted.

**Independent Test**: In a collection with values dated today, 8 months ago, 2 years ago and not recorded, and one firearm with no value, try the filter and the sort in both directions, and check exactly which firearms are listed and in what order; check the Insurance page's count.

**Acceptance Scenarios**:

1. **Given** firearms whose values were updated today, 8 months ago and 2 years ago, one whose value date is not recorded and one with no value, and the saved period of 1 year, **When** the user chooses Value updated: Over a year ago, **Then** the list shows exactly the one updated 2 years ago and the one not recorded, each with its line ("Value updated <date>", "Value date not recorded"), and the Filter button counts the filter.
2. **Given** the same firearms, **When** the user chooses Sort by: Value updated, **Then** the order is not recorded, 2 years ago, 8 months ago, today, then the firearm with no value, and the Sort by button reads "Value updated" with an upward arrow; **and When** they choose Newest first, **Then** the order is today, 8 months ago, 2 years ago, not recorded, then the firearm with no value.
3. **Given** the same firearms, **When** the user opens the Insurance page, **Then** under 020's line a quiet line says "2 firearms have values not updated in over a year, so these totals may be out of date."
4. **Given** a value-date filter on, **When** the user chooses Reset all, **Then** the filter is back to Any.
5. **Given** a value-date filter on, **When** the user opens Export, **Then** "Current results" exports exactly the firearms listed (021 FR-012).

---

### User Story 3 - Record a Physical Check of the Collection (Priority: P1)

Once a year the collector checks that everything is in the safe. They filter the collection to Last verified: Over a year ago and sort it by Last verified; each row shows when it was last verified. They tick each item they see, and choose **Mark verified** in the bar above the list. The list says how many were marked, with **Undo**, and the ticked items leave the filtered list. An item they can't find they leave unticked, and later mark as lost or stolen if it doesn't turn up. A single item they can also mark from its record page.

**Why this priority**: The core of #244.

**Independent Test**: In a collection with items never verified and verified on earlier dates, filter and sort by Last verified, tick several rows (one a disposed record, one a firearm with an accessory mounted on it), mark them, use Undo, mark one from its record page, and check every record's date and the list after each step.

**Acceptance Scenarios**:

1. **Given** a firearm never verified, **When** its record opens, **Then** its Last verified cell reads "Never" with a Mark verified action; **and When** the user chooses it, **Then** it reads today's date and a message confirms it.
2. **Given** the list, **When** the user ticks a row's checkbox, **Then** a bar above the list reads "1 selected" with **Mark verified**, **Select all <N>** and **Clear selection**; ticking more rows updates the count.
3. **Given** three active firearms ticked, **When** the user chooses Mark verified and confirms, **Then** all three are verified today, the selection is cleared, the bar reads "Marked 3 verified." with Undo, and under the Over a year ago filter they leave the list; **and When** the user chooses Undo, **Then** each one's date goes back to what it was, and they are listed again.
4. **Given** a firearm with an accessory mounted on it, and an accessory mounted on that, **When** the user marks the firearm verified, from its record or the list, **Then** all three are verified today, and the message names how many mounted records were marked with it.
5. **Given** a disposed firearm and an active one ticked, **When** the user chooses Mark verified, **Then** only the active one is marked, and the bar says the disposed one was left out; **Given** only disposed records ticked, **Then** Mark verified is unavailable.
6. **Given** some rows ticked, **When** the user chooses Select all, **Then** every record the list holds is selected, including rows not yet drawn; **and When** a search or filter change takes a ticked record out of the list, **Then** it leaves the selection.
7. **Given** some rows ticked, **When** the user goes to another page, **Then** the selection is cleared.
8. **Given** the list in tile view, **When** the user ticks a tile's checkbox, **Then** it works as a row's does.
9. **Given** a disposed firearm, **When** its record opens, **Then** it shows its dates but offers neither Mark verified nor Still current.

---

### User Story 4 - Choose How Old Is Too Old (Priority: P2)

The collector reappraises every two years but checks the safe every six months. In Database settings they set "A value is out of date after" to 2 years and "An item is due for a check after" to 6 months. The Filter menu now reads "Over 2 years ago" under Value updated and "Over 6 months ago" under Last verified, and the Insurance page's line counts values not updated in over 2 years.

_Amended 2026-12-14 (#423): the labels are now "Value out of date after" and "Check due after"._

**Why this priority**: The owner's choice: collectors' standards differ.

**Independent Test**: Change each period, and check the Filter menu's wording, which records each filter lists, and the Insurance page's line; reopen the database and check the periods are kept.

**Acceptance Scenarios**:

1. **Given** a new or upgraded database, **When** the user opens Database settings, **Then** both periods read 1 year.
2. **Given** the periods set to 2 years and 6 months and saved, **When** the user opens the Filter menu, **Then** it offers "Value updated: Any, Over 2 years ago" and "Last verified: Any, Over 6 months ago", and each lists the records whose date is before that day or that have none.
3. **Given** a Last verified filter on, **When** the period is changed in Database settings, **Then** the list follows the new period.
4. **Given** the periods changed, **When** the database is locked and opened again, on this computer or another, **Then** they are as saved.

---

### User Story 5 - The Same on the Accessories Page (Priority: P2)

Accessories have values and can be lost, so the Accessories page has the same Filter and Sort entries, the same lines and the same row selection, and each accessory's record shows both dates with both actions.

**Independent Test**: Repeat User Stories 1 to 3's main scenarios on accessories.

**Acceptance Scenarios**:

1. **Given** an accessory, **When** its value changes or it is marked Still current or verified, **Then** its dates change as a firearm's do.
2. **Given** the Accessories page, **When** the user filters, sorts or selects by either date, **Then** it behaves as the collection page does, independently of it (021 FR-013, 022 FR-013).

---

### User Story 6 - Dates Travel With the Spreadsheet (Priority: P3)

The collector exports their collection, adds appraisal dates in their spreadsheet program and imports it back, replacing the records. The dates they typed are kept; where they left the date blank and changed the amount, the date becomes the import's day.

**Independent Test**: Export, check the two columns; import new rows and replacing rows with each combination of given or blank date and same or changed amount, and check each record's dates.

**Acceptance Scenarios**:

1. **Given** records with both dates, **When** the user exports, **Then** the firearm and accessory tables have `value_updated` and `last_verified` columns holding them, blank where there is none.
2. **Given** a new row with a value and a blank `value_updated`, **When** it is imported, **Then** the record's value date is the import's day; **Given** a given date, **Then** that date.
3. **Given** a row replacing a record with the same amount and a blank `value_updated`, **When** it is imported, **Then** the record keeps its value date; **Given** a changed amount, **Then** the date is the import's day.
4. **Given** a row with `last_verified` blank, **When** it is imported as a new record, **Then** it is never verified; **When** it replaces a record, **Then** that record's verification date is cleared.
5. **Given** a row with a date in the future, one that isn't a date, or a `value_updated` without a value, **When** it is imported, **Then** the row is reported with the cell and nothing in it is saved.
6. **Given** a spreadsheet exported before this feature, with neither column, **When** it is imported, **Then** it imports as before, its new records' value dates are the import's day and replaced records' dates follow scenarios 3 and 4.

---

### Edge Cases

- **Existing records after the upgrade** have no value date ("Value date not recorded") and are never verified. The "Over …" filters include them, they sort as the oldest, and the Insurance page's line counts their values.
- **A record with no estimated value** has no value date. It is left out of the Value updated filter and the Insurance page's line, since 020's "No estimated value" list finds it, and under Sort by: Value updated it comes after all the others in both directions (022 FR-003).
- **A disposed record** keeps its dates, shows them on its record, and offers no action. It is listed under the date filters and sorts only while Disposed is on Show (021 FR-003), placed by its own dates. It can be ticked, but Mark verified leaves it out. Restoring it brings it back with the dates it had.
- **A mounted record** is marked verified with its host. Marking it on its own marks only it and what is mounted on it. A record mounted on a ticked host and ticked itself is marked once.
- **Undo** puts back each marked record's previous date, including "never", for the ticked records and what was mounted on them. It is offered until the next selection, the next Mark verified, or the page is left.
- **A date in the future** is refused in the form and on import, as Date acquired is. A date earlier than the record's acquisition is accepted.
- **"Today"** is the computer's local calendar day. "Over a year ago" means before the same day of the month a year ago (Feb 29 counts as Feb 28 in other years); the other periods likewise in months.
- **A large collection** (10,000 records): each filter and sort returns within 500 ms; marking a selection of up to 10,000 records verified, with what is mounted on them, and its Undo, each complete within 1 s; the Insurance page opens within 1 s.

## Requirements *(mandatory)*

### Functional Requirements

**Recording the value date (#243)**

- **FR-001**: Each firearm and accessory MUST have a **value date**: the calendar day its estimated replacement value was last set, changed or confirmed. A record with no estimated value MUST have no value date. A value of $0 is a value (020 FR-001).
- **FR-002**: Saving a record whose amount was set or changed, from the form or an import, MUST set its value date to today, unless a date was given with it (FR-004, FR-021). Saving with the amount unchanged MUST leave the value date as it was. Clearing the amount MUST clear the value date. No other change to a record (another field, a photo, a document, a mount, a policy, disposing or restoring it) changes the value date.
- **FR-003**: The record page of an active record with an estimated value MUST offer **Still current**, which sets its value date to today without changing the amount, and confirms it with a message.
- **FR-004**: The firearm and accessory forms MUST have an optional **Value updated** date field next to the estimated value. When the amount is changed in the form, the field MUST be filled in with today; the user MAY change it to any past date. A value date given without an amount MUST be refused with a message at the field.

**Recording verification (#244)**

- **FR-005**: Each firearm and accessory MUST have a **verification date**: the calendar day it was last physically verified as present, or none ("never verified"). It records only the date.
- **FR-006**: The record page of an active record MUST offer **Mark verified**, which sets its verification date to today and confirms it with a message.
  _Amended by [spec 036](../036-audit-mode/spec.md): Mark verified, and FR-003's Still current, also leave a revert while the page shows (036 FR-013)._
- **FR-007**: Each row of the Collection and Accessories lists, and each tile, MUST have a checkbox that selects its record. While any record is selected, a bar above the list MUST say how many are selected and offer **Mark verified**, **Select all <N>** (every record the list holds, including rows not yet drawn) and **Clear selection**. Mark verified MUST first ask for confirmation with the shared confirmation dialog ("Mark 3 records verified today?"), as every bulk edit does (constitution III), and on confirmation set the verification date of every selected active record to today, clear the selection, and say how many were marked, with **Undo**, which restores each marked record's previous date (or none). The selection MUST drop records the list stops holding (a search or filter change) and MUST be cleared when the page is left. It is a general selection: later bulk actions use the same checkboxes and bar.
  _Amended by [spec 035](../035-bulk-edit/spec.md): the bar also offers **Edit…**, which sets chosen fields on the selected records, with its own Undo._
  _Amended by [spec 029](../029-storage-locations/spec.md): the selection bar also moves the selected records to a storage location (029 FR-005)._
- **FR-008**: Marking a record verified, from its record or a selection, MUST also mark every active record mounted on it, at any depth, and the message MUST say how many mounted records were marked with it. A record marked twice in one action (ticked and mounted on a ticked host) is marked once.
- **FR-009**: The forms MUST have an optional **Last verified** date field, so a verification date can be entered for an earlier day or corrected.
- **FR-010**: A date in the future MUST be refused for either date, in the forms and on import.

**Showing the dates**

- **FR-011**: The record page MUST show the value date in the Replacement value cell of its title block, as a quiet line under the amount ("Updated Mar 3, 2025", or "Date not recorded"), with Still current beside it (FR-003), and the verification date in a **Last verified** cell ("Aug 14, 2025", or "Never"), with Mark verified beside it (FR-006). Each cell's label and value MUST line up with those of the other cells in its row, on every supported system. A record with no value shows no value date. A disposed record shows both dates without the actions.
- **FR-012**: In the Collection and Accessories lists, while the list is sorted or filtered by either date, each row and tile MUST show that date in a quiet line under its serial number, as 022 FR-011's line: "Value updated Mar 3, 2025", "Value date not recorded", "Verified Aug 14, 2025", "Never verified". A record with no value shows no value line. When both dates apply, the row shows both, value first; a sort line for another field (022 FR-011) comes before them.
  _Amended by [spec 039](../039-niter-colors/spec.md): a line whose date is past its period (FR-013) or missing is marked with a clock and a teal ground, its words unchanged (039 FR-009)._

**Finding records**

- **FR-013**: Each database MUST keep two periods, set in **Database settings**: "A value is out of date after" and "An item is due for a check after", each one of 3 months, 6 months, 1 year, 2 years, 3 years or 5 years, both 1 year in a new or upgraded database. They are collection settings: they travel with the database, and changing them is a change to the collection, as the lock settings are (003 FR-025).
  _Amended 2026-12-14 (#423): the labels are now "Value out of date after" and "Check due after"._
- **FR-014**: The Filter menu of each list page (021 FR-001, FR-013) MUST gain two groups, after Photos, each of two choices: **Value updated** (Any, the default; "Over <period> ago") and **Last verified** (Any, the default; "Over <period> ago"), the period being the database's (FR-013) in words ("Over a year ago", "Over 6 months ago", "Over 2 years ago"). The second choice MUST list the records whose date is before that day (Edge Cases) or that have none; under Value updated it MUST leave out records with no estimated value. The menu MUST add nothing else.
- **FR-015**: These filters MUST behave as 021's: they combine with the search, the grouping and the other filters; count in the Filter button; are cleared by Reset all; narrow the heading's "N of M" and shown value (021 FR-009, FR-010); carry into Export's "Current results" (021 FR-012); are kept while moving between pages and reset each time a database is opened (021 FR-008). A changed period applies to them at once.
- **FR-016**: The Sort by menu of each list page (022 FR-001, FR-013) MUST gain **Value updated** and **Last verified**, after Last changed, with **Oldest first** as their usual order and Newest first as the other. Records with no date MUST sort as older than any date; under Value updated, records with no estimated value MUST come after all the others in both directions (022 FR-003). Ties follow 022 FR-004.
- **FR-017**: Whenever at least one current record has an estimated value whose value date is before the value period (FR-013) or not recorded, the Insurance page's coverage overview MUST say so in a muted line under 020's line (020 FR-002), naming the kinds as 020's does: "12 firearms and 3 accessories have values not updated in over a year, so these totals may be out of date." It uses the neutral style, never the warning style, and follows every change as soon as it is saved (001 FR-015). Disposed records are left out. When the totals are zero, the overview shows only its no-bar note, and not this line, as 020's line does (020 FR-002).

**Upgrade, import and export**

- **FR-018**: The verification date, the value date and the periods MUST be saved at once by each action, and every write MUST be a change to the collection, picked up by the next backup as other edits are.
- **FR-019**: The upgrade MUST add both dates to every firearm and accessory with none set (existing values "not recorded", existing items "never verified") and both periods at 1 year. It changes no other data, and runs with the backup every upgrade makes.
- **FR-020**: The firearm and accessory tables of an exported spreadsheet MUST have `value_updated` and `last_verified` columns, after `estimated_value` and after `acquisition_price` respectively, holding the dates as the other date columns do, blank where there is none. The blank import spreadsheet (015) MUST include both columns.
- **FR-021**: On import, a given date MUST be kept and checked as the form checks it. A blank `value_updated` MUST follow FR-002: the import's day for a new record with a value or a replaced record whose amount changed; the stored date for a replaced record whose amount is unchanged; none for a record with no value. A blank `last_verified` MUST mean never verified, for a new record and for a replaced one. A spreadsheet without either column MUST import as one whose cells are all blank.

**Everything else**

- **FR-022**: Filtering and sorting by either date MUST stay within the search budget: 500 ms at 10,000 records, for every choice, with and without a search, grouping and the other filters. Marking verified and its Undo MUST complete within 1 s for any selection up to 10,000 records.
- **FR-023**: Every new control MUST be operable by keyboard and named for assistive technology: a row's checkbox names its record ("Select Benelli M4 Super 90"), the selection bar is announced when it appears and when it reports a result, Still current and Mark verified on a record page are buttons, and the date lines are read as text.
- **FR-024**: The insurance totals, the warnings and the attention banner MUST be unchanged; an old value raises no warning. FR-017's line is the only addition.
  _Amended by [spec 039](../039-niter-colors/spec.md): the attention banner is now the coverage summary (039 FR-010), which still raises nothing for an old value (039 FR-005); and while a list is sorted or filtered by a date, a date past its period gets a clock and a teal ground, as FR-012's lines (039 FR-009)._

### What this leaves out

- A history of past values: only the latest date is kept.
- A verification note, or where the item was found (#16, storage locations).
- A step-by-step audit walk-through, and recording an item as not found.
- Bulk actions other than Mark verified; the selection is built for them to join later.

### Key Entities

- **Value date** (new, on Firearm and Accessory): a calendar day, or none. Set by FR-002 to FR-004 and import, cleared with the value.
- **Verification date** (new, on Firearm and Accessory): a calendar day, or none (never verified). Set by FR-006 to FR-009 and import.
- **Review periods** (new, collection settings): the value period and the verification period, in months; 12 to start with.
- **Selection** (per list page): the records ticked. Not stored; cleared when the page is left.
- **Filter choices** (021's browse state) and **sort choices** (022's): each gain Value updated and Last verified. Not stored.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every record, its value date changes exactly when its amount is set, changed, cleared or confirmed, and on no other save.
- **SC-002**: For every period and both date filters, with and without the other filters and a search, the list holds exactly the records the choice describes: none missing, none extra.
- **SC-003**: At 10,000 records, each filter and sort by either date returns within 500 ms, and marking 10,000 selected records verified, and undoing it, each complete within 1 s.
- **SC-004**: A collector can mark any number of listed items verified with one tick per item and one more action, without opening any record.
- **SC-005**: After the upgrade of a 0.1.0 or 0.1.1 database, every existing record reads "Value date not recorded" (when it has a value) and "Never verified", both periods are 1 year, and nothing else in the database has changed.
- **SC-006**: A collection exported and imported back, replacing every record, has the same dates as before.
- **SC-007**: On Linux, macOS and Windows, the record page's title block shows the new line and cell aligned with its other fields.

## Assumptions

- The dates are days, not times: the computer's local calendar day.
- A record's value was entered in HoploDex at some point between when it was added and when it was last changed, but the database doesn't record when, so existing records start with no value date rather than a guessed one.
- A missing item is already recorded with Mark disposed → Lost or stolen (001); this feature adds nothing for an item that isn't found.
- The Filter menu, Reset all and the heading's "N of M" are 021's, and the Sort by menu and its line are 022's; this feature adds entries to them and builds on whichever has landed.
- The periods read in words wherever they appear: "3 months", "6 months", "a year", "2 years", "3 years", "5 years" ("Over a year ago", "not updated in over 6 months").
- Marking a selection verified is a bulk edit, so it asks for confirmation first with the shared confirmation dialog (constitution III); Still current and Mark verified on a record page change one record (and, for Mark verified, what is mounted on it) and ask nothing, as the record page's other single-record actions do.
- Still current and Mark verified stay offered when the date is already today; choosing them again leaves it today.
- The periods are the database's, not the computer's, so everyone opening the database sees the same out-of-date records; they are changed rarely, so they sit in Database settings rather than the Filter menu.

## Relationship to Other Features

- **001**: the firearm record and form gain two dates; the spreadsheet format (contracts/spreadsheet-format.md) gains two columns; the value summary's Insurance page gains FR-017's line. `_Amended by_` notes.
- **003**: Database settings and the collection settings gain the two periods (FR-013).
- **006**: the same dates for accessories (006 FR-001, contracts/spreadsheet-format.md).
- **015**: the blank import spreadsheet includes both columns.
- **020**: a record with no estimated value has no value date and stays found through 020's list; $0 is a value; FR-017's line sits under 020's.
- **021**: the Filter menu gains two groups (FR-014, FR-015).
- **022**: the Sort by menu gains two choices whose usual order is Oldest first and whose undated records sort first, departing from 022 FR-002 and FR-003 for these two only (FR-016); its line gains the two dates (FR-012).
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

**The owner's answers, 2026-11-29**, are quoted under [Clarifications](#clarifications).
