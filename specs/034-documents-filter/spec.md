# Feature Specification: Documents Filter

**Feature Branch**: `fm/hoplodex-361-docs-filter`

**Created**: 2026-12-06

**Status**: Clarified

**Input**: GitHub issue #361, "Filter the collection and accessories by whether a record has documents": let users filter the collection, the Accessories page and the Insurance page's policies by whether a record has any documents attached (with documents / without documents), beside the photo filter of 021 and the other list filters, within the search budget of 500 ms at 10,000 items. The issue and the owner's answers are reproduced under [Source Request](#source-request) and [Clarifications](#clarifications) so this spec stands on its own.

## Clarifications

### Session 2026-12-06

The owner was given six choices, each with options, what it means in the app, a recommendation, and screenshots and mockups of the app's own Filter menu and Insurance page, and answered: "recommended except 1b B". So every recommendation stands except choice 1b, where the owner chose the second option, that the Insurance page's policies get the filter too, which makes choice 6 apply.

- Q: Which lists get the filter? → A: The collection and the Accessories page (1a, "recommended"), and the Insurance page's policies (1b, "B": "the Insurance page gets the filter too") (FR-001, FR-014).
- Q: Where does the control sit and how is it worded? → A: A **Documents** group in the existing Filter menu, directly under Photos, with Any (the default), With documents and Without documents (2, "recommended") (FR-001).
- Q: Does a record count as having documents when only a record mounted on it has them? → A: No. Only documents attached to the record's own record count, as photos do (021 FR-002) and as a search matches only a record's own documents' names (007 FR-015) (3, "recommended") (FR-002).
- Q: What else follows the filter? → A: Everything the photo filter drives: the Filter button's count, Reset all, the heading's "N of M" and shown value, the empty-list offer to reset the filters, and Export's "Current results" and its description (4, "recommended") (FR-006 to FR-010).
- Q: Is the choice remembered? → A: No. It is kept while moving between pages and starts at its default each time a database is opened, like the photo filter; it is not stored in the database or the machine's settings (5, "recommended") (FR-011).
- Q: How does the Insurance page show it? → A: With the real Filter pattern on that page (6, "A", recommended once 1b is "B"): a Filter button right of the search box holding a Documents group, reading "Filter 1 on" while set; Reset all clearing the search and the filter; "Policies 3 of 7" while narrowed; an empty result that offers Reset filters. The coverage summary, "Not covered" and "No estimated value" never change (FR-014 to FR-017).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See Which Firearms Still Need Their Papers (Priority: P1)

A collector files receipts, transfer forms and appraisals with each firearm a few at a time. On the collection page they open the Filter menu and choose Documents: Without documents, and the list narrows to the firearms that have none, so they know which to file next. When they attach a document to one and come back, it is no longer on the list.

**Why this priority**: It is the reason the issue was filed: finding the gaps in a collection's paperwork without opening every firearm. On its own it delivers the feature's value.

**Independent Test**: In a collection where some firearms have documents and some don't, choose "Without documents"; confirm the list shows exactly the firearms with none, in list and tile views, and that attaching a document to one takes it off the list.

**Acceptance Scenarios**:

1. **Given** five active firearms, two with documents and three without, **When** the user chooses Documents: Without documents, **Then** the list shows exactly the three without and the Filter button reads "Filter 1 on".
2. **Given** that filter, **When** the user switches between list and tile views, **Then** both show the same three firearms.
3. **Given** that filter, **When** the user opens one of the three, attaches a document and returns to the collection, **Then** that firearm is no longer listed and the other two are.
4. **Given** a firearm with one document and the filter set to With documents, **When** the user deletes that document and returns, **Then** the firearm is no longer listed; **and When** the filter is set to Without documents, **Then** it is.
5. **Given** a firearm with no documents of its own and an accessory with a document mounted on it, **When** the filter is set to Without documents, **Then** the firearm is listed.
6. **Given** a firearm with photos but no documents, **When** Photos is With photos and Documents is Without documents, **Then** the firearm is listed; **and When** Photos is Without photos, **Then** it is not.

---

### User Story 2 - Find Firearms That Have Documents (Priority: P2)

A collector wants to check, or show an insurer, the firearms whose paperwork is on file. They choose Documents: With documents and the list narrows to those.

**Why this priority**: The other half of the request; less often needed than finding the gaps.

**Independent Test**: Choose "With documents"; confirm the list shows exactly the firearms with at least one document.

**Acceptance Scenarios**:

1. **Given** the collection from User Story 1, **When** the user chooses With documents, **Then** the list shows exactly the two with documents.
2. **Given** a firearm with several documents, **When** it is listed under that filter, **Then** it appears once.

---

### User Story 3 - Combine It with the Other Filters and Reset in One Click (Priority: P2)

A collector narrows the list by documents and also by photos, a search, a grouping, the date or storage filters, or shows disposed firearms. The list shows only firearms that meet every one of them. The Reset all button brings back the full list in one click.

**Why this priority**: The issue asks for the filter beside the photo filter, so it has to work with each of the others and be cleared with them.

**Independent Test**: With the documents filter on, search for a term, group by type, and choose Disposed firearms: Show and Hide; confirm each time that the list holds exactly the firearms that meet all the choices; then choose Reset all and confirm the full list returns with the search box empty and Documents back on Any.

**Acceptance Scenarios**:

1. **Given** Documents set to Without documents, **When** the user searches for "Colt", **Then** the list shows only Colt firearms without documents.
2. **Given** Documents set to With documents, **When** the user groups by type, **Then** each group holds only firearms with documents, and a type none of whose firearms have documents has no group.
3. **Given** a disposed firearm with documents and Disposed firearms: Hide, **When** Documents is With documents, **Then** the disposed firearm is not listed; **and When** Disposed firearms: Show is chosen, **Then** it is, and the Filter button reads "Filter 2 on".
4. **Given** a search, Documents: With documents, Photos: Without photos and Disposed firearms: Show all on, and a grouping chosen, **When** the user chooses Reset all, **Then** the search box is empty, every filter is back to its default (Hide, Any, Any), the grouping, the sort and the list or tile view are unchanged, and Reset all is no longer shown.
5. **Given** only a search, **When** the user clears it with the search box's clear button or "Clear search", **Then** only the search is cleared and any filters stay on.
6. **Given** filters that no firearm meets and no search, **When** the list is shown, **Then** the page says no firearms match the filters, offers "Reset filters", and still offers to include disposed firearms when some are hidden.
7. **Given** the documents filter on, **When** the user goes to another page and back, **Then** the filter is still on; **and When** the database is closed and opened again, **Then** it is back to Any.
8. **Given** the documents filter on, **When** the user opens the Export dialog, **Then** "Current results" is offered, its count and description name the documents filter, and choosing it exports exactly the firearms the page shows, with what is mounted on them.

---

### User Story 4 - See the Count and Value of What Is Shown (Priority: P2)

A collector filters to the firearms without documents and wants to know how many there are and what they are worth. The page heading says how many of the collection's firearms are shown and their value out of the collection's total, as it does under the photo filter.

**Why this priority**: The owner chose that everything the photo filter drives follows (choice 4); the heading is part of it.

**Independent Test**: With the documents filter on, alone and with a search, confirm the heading reads "N of M firearms · $X of $Y estimated replacement value" with N and X matching the list, and that with no search and every filter on its default it reads as today.

**Acceptance Scenarios**:

1. **Given** 9 active firearms and a collection total of $16,735, **When** the documents filter shows 4 firearms, **Then** the heading reads "4 of 9 firearms · $X of $16,735 estimated replacement value", X being counted as 021 FR-010 counts it.
2. **Given** no search and every filter on its default, **When** the page is shown, **Then** the heading reads as it does today.
3. **Given** an uninsured firearm hidden by the filter, **When** the page is shown, **Then** the insurance banner still names it among the uninsured.
  _Amended by [spec 039](../039-niter-colors/spec.md): the coverage summary's Uninsured segment still counts it (039 FR-007)._

---

### User Story 5 - Filter the Accessories Page the Same Way (Priority: P2)

A collector who files receipts and manuals for their optics and lights opens the Accessories page, whose Filter menu has the same Documents group, the same Reset all and a heading count that follows its list.

**Why this priority**: The owner chose it ("recommended" on 1a); the Accessories toolbar is the same pattern and accessories take documents too.

**Independent Test**: On the Accessories page, choose Without documents; confirm the list shows exactly the accessories with no documents of their own, the heading reads "N of M accessories", and Reset all returns the full list.

**Acceptance Scenarios**:

1. **Given** seven active accessories, two with documents, **When** the user chooses Documents: With documents, **Then** the list shows exactly those two and the heading reads "2 of 7 accessories".
2. **Given** an accessory with no documents of its own mounted on a firearm that has documents, **When** the filter is set to Without documents, **Then** the accessory is listed.
3. **Given** the Accessories page's filters, **When** the user goes to the collection page, **Then** the collection page's filters are its own, unchanged.

---

### User Story 6 - Find the Policies Missing Their Documents (Priority: P2)

A collector keeps each policy's declarations page, riders and correspondence attached to it (019). On the Insurance page they choose Documents: Without documents in a new Filter menu beside the search box, and the policy cards narrow to the policies that have none.

**Why this priority**: The owner chose it ("B"): the Insurance page gets the filter too. It is the question an insurer's paperwork raises most plainly.

**Independent Test**: With seven policies, three with documents, choose "Without documents"; confirm four cards remain, the heading reads "Policies 4 of 7", and Reset all returns all seven.

**Acceptance Scenarios**:

1. **Given** seven policies, three with documents, **When** the user chooses Documents: With documents, **Then** the cards show exactly those three, the Filter button reads "Filter 1 on", Reset all appears, and the Policies heading reads "3 of 7".
2. **Given** that filter and a search that matches two of the three, **When** the user reads the page, **Then** the cards show the two, and the heading counts them against all seven policies.
3. **Given** a filter that no policy meets, **When** the cards are shown, **Then** the page says no policies match the filter and offers "Reset filters".
4. **Given** the filter on, **When** the user chooses Reset all, **Then** the search box is empty, Documents is back on Any and all seven cards show.
5. **Given** the filter on, **When** the page is read, **Then** the coverage summary, "Not covered" and "No estimated value" read exactly as without it.
6. **Given** a policy whose last document is deleted from its page, **When** the user returns to the Insurance page with With documents chosen, **Then** that policy is no longer listed.
7. **Given** the filter on, **When** the user goes to another page and back, **Then** it is still on; **and When** the database is closed and opened again, **Then** it is back on Any.

---

### Edge Cases

- A record whose only document is deleted is a record without documents from then on; a record deleted from the collection leaves whichever list it was on.
- Imported firearms and accessories arrive without documents, so they are "without" until one is attached; an imported policy likewise.
- A collection with no firearms shows the existing "Start the record" screen, with no toolbar; the same holds for the Accessories page's empty screen. The Insurance page shows its filter only while it has policies, as it shows its search only then.
- A one- or two-character search, matched differently from a longer one (001 FR-013 as amended by issue #46), combines with the filter the same way.
- The Insurance page's search looks through a policy's details and its documents' names (024 FR-006); a policy found by a document's name is still "with documents".
- The heading's "N of M" counts active firearms, as its total did; with Disposed firearms: Show and nothing else narrowing, it reads as today.
- The "Include N disposed firearms" link in an empty result chooses Disposed firearms: Show, as it does today.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The Filter menu on the collection page and on the Accessories page MUST hold a **Documents** group directly after Photos, with the choices Any (the default), With documents and Without documents, built as the Photos group is (021 FR-001, FR-013, FR-006).
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md) and [spec 029](../029-storage-locations/spec.md): the menu's later groups (Value updated, Last verified, Storage location) follow the Documents group._
- **FR-002**: A firearm or accessory MUST count as having documents when at least one document is attached to its own record. Documents of records mounted on it do not count, whatever their kind.
- **FR-003**: The filter MUST combine with the search, the grouping, the sort and every other filter: the list shows exactly the records that meet all of them. A disposed record is listed only while Disposed is on Show, under whichever documents choice its own documents meet.
- **FR-004**: The filter MUST apply alike to the list and tile views, and grouping MUST group only the records the filters leave, showing no group that would be empty.
- **FR-005**: Attaching a record's first document, deleting its last, deleting the record, or disposing of it or reversing that MUST be reflected the next time the list shows, with no step by the user beyond returning to it.
- **FR-006**: The Filter button MUST count the Documents choice among the filters that differ from their defaults ("None", "1 on", "2 on"), on screen and in its accessible name; the menu MUST show its current choice. The group MUST be operable by keyboard as the menu's others are (021 FR-006).
- **FR-007**: Reset all MUST appear while the search box holds text or any filter, this one included, differs from its default, and choosing it MUST put the Documents choice back to Any with the others, and clear the search, as 021 FR-007 says. The search's own clear controls still clear only the search.
- **FR-008**: While a search or any filter narrows the collection page's list, the heading MUST read "N of M firearms · $X of $Y estimated replacement value" and, on the Accessories page, "N of M accessories", as 021 FR-009, FR-010 and FR-013 say; the documents filter counts among the filters that narrow it. Otherwise the headings read as today.
- **FR-009**: When no record meets the filters and there is no search, the page MUST say that no firearms (or accessories) match the filters and offer "Reset filters", as 021 FR-007 says; with a search and nothing matching, "Reset filters" is added under the existing text while a filter is on.
- **FR-010**: Export's "Current results" MUST include the documents filter: it is offered whenever the search or any filter narrows the list, its count reflects the filter, it exports exactly the firearms the collection page shows with what is mounted on them, and its description names the filter ("with documents", "without documents") as it names photos (021 FR-012, 023 FR-015).
- **FR-011**: The Documents choice MUST be kept while the user moves between pages and records, with the other filters, and MUST start at Any each time a database is opened. It is not stored in the database or the machine's settings. The collection page's, the Accessories page's and the Insurance page's choices are each their own.
- **FR-012**: The insurance attention banner, the section tabs' counts and the Insurance page's totals MUST NOT change with the filters or the search (021 FR-011).
  _Amended by [spec 039](../039-niter-colors/spec.md): the banner is now the coverage summary, which still doesn't change with the filters or the search (039 FR-007, FR-010)._
- **FR-013**: Filtering MUST stay within the search budget: each list returns within 500 ms at 10,000 records, half of them with documents, for every combination of the documents choice with the search, the grouping, the sort, the other filters and the disposed choice.
- **FR-014**: The Insurance page MUST have a **Filter** button right of its search box, shown while it has policies, whose menu holds one group, **Documents** (Any, the default; With documents; Without documents), reading and operating as the other pages' Filter menu does and saying "None" or "1 on" in its text and accessible name. A policy has documents when at least one document is attached to it (019).
- **FR-015**: The Insurance page MUST show a **Reset all** button right of its Filter button while its search box holds text or its documents choice is not Any; choosing it MUST empty the search and put the choice back to Any. The search's own clear controls and "Clear search" still clear only the search.
- **FR-016**: While the search or the documents choice narrows the policies, the "Policies" heading's count MUST read "N of M" (for example "3 of 7"), N the policies shown and M all policies, as 024 FR-006 has it for the search; otherwise it reads as today. The cards MUST show exactly the policies that meet both the search (024 FR-006) and the filter. When none do and there is no search, the page MUST say that no policies match the filter and offer "Reset filters"; with a search and nothing matching, the existing text stays and "Reset filters" is added under it while the filter is on.
- **FR-017**: On the Insurance page, the coverage summary, the "Not covered" list and the "No estimated value" list MUST NOT change with the search or the filter.
- **FR-018**: No record page, form or dialog other than those named here changes, and no data changes: no schema step, no import or export column, and no limit is added or changed.

### Key Entities

- **Filter choices** (per list page): on the collection and Accessories pages, Disposed, Photos and Documents (Any, With documents, Without documents), with the date and storage filters, beside the search, the grouping, the sort and the view in the page's browse state; on the Insurance page, Documents beside its search. Not stored.
- **Document** (existing, 007, 019): a file attached to a firearm, an accessory or an insurance policy. A record has documents when one or more is attached to it.
- **Shown totals**: the number of records the list shows and, on the collection page, their value (021 FR-010), and on the Insurance page the number of policies shown out of all.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every documents choice, combined with every grouping and both disposed choices, on each of the three pages, the list holds exactly the records that meet all the choices: none missing and none extra.
- **SC-002**: At 10,000 records, half of them with documents, the filtered collection and Accessories lists and their shown totals are returned within 500 ms for each documents choice, with and without a search, grouped and not.
- **SC-003**: From any combination of search and filters, one action returns each page's list to every record it showed by default.
- **SC-004**: Every new control can be reached and operated by keyboard alone, and the Filter button's accessible name states how many filters are on.
- **SC-005**: The heading's shown count equals the number of records in the list, and on the collection page its shown value equals the sum 021 FR-010 defines, in every combination of search and filters.

## Assumptions

- The filter is about documents, not photos: a record with only photos has no documents, and one with only documents has no photos.
- A document of any type counts; there is no filter by a document's type.
- The order of the list (and the sort chosen) is unchanged: a filter changes which records the list holds, not their order.
- No data changes: which documents a record has is already recorded, so no schema step, import column or seed record is added. The human-testing seed already gives documents to some firearms and to a policy and none to others; the plan checks that it also has an accessory with documents and one without, and adds one if not.
- The Insurance page's "Policies" heading already reads "N of M" while its search narrows the cards (024 FR-006); the filter joins that rule.

## Relationship to Other Features

- **021 (photo filter)**: this feature is the same filter for documents. Its Filter menu, Reset all, heading, empty-list and Export behavior are the model and are reused; 021 FR-001 gains an `_Amended by_` note.
- **007 (document preview), 019 (policy documents)**: what a document is, and that a firearm, an accessory or a policy takes them; FR-002's own-documents rule follows 007 FR-015's rule for the search.
- **023, 029**: add groups to the Filter menu; the Documents group sits before them.
- **024 (policy search)**: the Insurance page's search is unchanged; the filter narrows the cards it leaves.

## Source Request

This feature was filed as GitHub issue #361, "Filter the collection and accessories by whether a record has documents", for the 0.3.0 milestone. The owner started it on 2026-12-06: "Let's start some more work from the 0.3.0 milestone".

**The issue, as filed:**

> ## Request (2026-12-04)
>
> > new feature for 0.3.0, filter by records with documents
>
> ## Context
>
> The collection and the Accessories page can already be filtered by whether a record has photos (#14, https://github.com/exodious/HoploDex/pull/294). This asks for the same kind of filter for attached documents: show only the records that have documents, or only those that have none.
>
> ## Open questions for the spec
>
> - Which lists get it: the collection and the Accessories page, as the photo filter does, and whether the Insurance page's policies (which also take documents, #118) should too.
> - Whether it sits beside the photo filter with the same choices (any, with, without) and is cleared by Reset all.

**The owner's answers, 2026-12-06**, are quoted under [Clarifications](#clarifications).
