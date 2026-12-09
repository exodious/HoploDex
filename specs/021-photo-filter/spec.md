# Feature Specification: Photo Filter

**Feature Branch**: `fm/hoplodex-014-photo-filter`

**Created**: 2026-11-29

**Status**: Clarified

**Input**: GitHub issue #14, "Filter the firearms list by whether a firearm has photos": let users filter the firearms list by whether a firearm has any photos attached (with photos / without photos), alongside 001's existing list filters, within the search budget of 500 ms at 10,000 items. The issue and the owner's answers are reproduced under [Source Request](#source-request) and [Clarifications](#clarifications) so this spec stands on its own.

## Clarifications

### Session 2026-11-29

The owner was given five questions with a recommendation each and mockups in the application's own styles, and answered "Photo filter decisions: 1C, 2A, 5B, 4A." For the fifth (how the page shows the list is filtered) they asked for a reset near the filters and for the count and value to follow what is shown: "In conjunction with 1C, it should probably say something like reset filters. And that reset should probably be closer to the filters button. Or the reset should be part of the filter menu? But that wouldn't one click reset the search box too. As for counting, the overall count and value is up at the top and doesn't change - maybe it should change according to how the view is filtered? It would be nice to get a value total based on what is filtered." Given a second set of mockups, they answered "Recommended for 3a and 3b." and asked "What does the shown value include today, just the firearms or the firearms with mounted accessories?"; told that today's total is every active firearm plus every active accessory, mounted or not, they answered "1 recommended" for the shown value.

- Q: What form does the control take? → A: One **Filter** menu button beside "Group by", holding "Disposed firearms: Hide / Show" and "Photos: Any / With photos / Without photos". It replaces the "Show disposed" checkbox. The button names how many filters are on ("Filter None", "Filter 1 on") (FR-001, FR-006).
- Q: Does a firearm count as having photos when only an accessory mounted on it has them? → A: No. Only photos attached to the firearm's own record count, as a search matches only the firearm's own documents' names (007 FR-015) (FR-002).
- Q: Where does the reset live? → A: A **Reset all** button right beside the Filter button, shown while a search or a filter is on, which clears the search and puts every filter back to its default in one click. The search's own clear button and "Clear search" still clear only the search (FR-007).
- Q: Do the page heading's count and value follow what is shown? → A: Yes. While a search or the photo filter narrows the list, the heading reads "4 of 9 firearms · $6,700 of $16,735 estimated replacement value"; otherwise it reads as today. The insurance banner keeps counting the whole collection (FR-009, FR-010).
- Q: Is the filter choice remembered when the database is opened again? → A: No. It is kept while moving between pages and starts at its defaults each time a database is opened, like the search and the grouping (FR-008).
- Q: Does the Accessories page get the filter too? → A: Yes, the same Filter menu with its own Photos filter, the same Reset all, and a heading count that follows its list (FR-013).
- Q: What does the shown value count? → A: The active firearms shown plus the active records mounted on them, out of the collection total, as "Current results" exports them (FR-010).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See Which Firearms Still Need Photos (Priority: P1)

A collector photographs their firearms for insurance a few at a time. On the collection page they open the Filter menu and choose Photos: Without photos, and the list narrows to exactly those, so they know which ones to photograph next. When they add a photo to one and come back, it is no longer on the list.

**Why this priority**: It is the reason the issue was filed: finding the gaps in a collection's photo record without opening every firearm. On its own it delivers the feature's value.

**Independent Test**: In a collection where some firearms have photos and some don't, choose "Without photos"; confirm the list shows exactly the firearms that have none, in list and tile views, and that adding a photo to one of them takes it off the list.

**Acceptance Scenarios**:

1. **Given** a collection of five active firearms, two with photos and three without, **When** the user chooses Photos: Without photos in the Filter menu, **Then** the list shows exactly the three without photos and the Filter button reads "Filter 1 on".
2. **Given** that filter, **When** the user switches between list and tile views, **Then** both show the same three firearms.
3. **Given** that filter, **When** the user opens one of the three, adds a photo and returns to the collection, **Then** that firearm is no longer listed and the other two are.
4. **Given** a firearm with one photo and the filter set to With photos, **When** the user deletes that photo and returns to the collection, **Then** the firearm is no longer listed; **and When** the filter is set to Without photos, **Then** it is.
5. **Given** a firearm with no photos of its own and an accessory with a photo mounted on it, **When** the filter is set to Without photos, **Then** the firearm is listed.

---

### User Story 2 - Find Firearms That Have Photos (Priority: P2)

A collector wants to show someone, or check, the firearms they have already photographed. They choose Photos: With photos, and the list narrows to those, each shown with its own photo as its thumbnail.

**Why this priority**: The other half of the request. It is useful, but less often needed than finding the gaps.

**Independent Test**: Choose "With photos"; confirm the list shows exactly the firearms that have at least one photo, and that each shows its chosen photo as its thumbnail.

**Acceptance Scenarios**:

1. **Given** the collection from User Story 1, **When** the user chooses With photos, **Then** the list shows exactly the two with photos.
2. **Given** a firearm with several photos, **When** it is listed under that filter, **Then** it appears once.

---

### User Story 3 - Combine Filters and Search, and Reset Them in One Click (Priority: P2)

A collector narrows the list with the photo filter and also searches, groups, or shows disposed firearms. The list shows only firearms that meet every one of them. A "Reset all" button beside the Filter button brings back the full list in one click.

**Why this priority**: The issue asks for the filter "alongside 001's existing list filters", so it has to work with each of them; the owner asked for a one-click way back that also clears the search.

**Independent Test**: With the photo filter on, search for a term, group by type, and choose Disposed firearms: Show and Hide; confirm each time that the list holds exactly the firearms that meet all the choices; then choose Reset all and confirm the full, ungrouped-as-before list returns with the search box empty.

**Acceptance Scenarios**:

1. **Given** the filter set to Without photos, **When** the user searches for "Colt", **Then** the list shows only Colt firearms without photos.
2. **Given** the filter set to With photos, **When** the user groups by type, **Then** each group holds only firearms with photos, and a type none of whose firearms have photos has no group.
3. **Given** a disposed firearm with photos and Disposed firearms: Hide, **When** the photo filter is set to With photos, **Then** the disposed firearm is not listed; **and When** Disposed firearms: Show is chosen, **Then** it is, and the Filter button reads "Filter 2 on".
4. **Given** a disposed firearm without photos and Disposed firearms: Show, **When** the photo filter is set to Without photos, **Then** it is listed with the active firearms without photos.
5. **Given** a search, the photo filter and Disposed firearms: Show all on, and a grouping chosen, **When** the user chooses Reset all, **Then** the search box is empty, the filters are back to Hide and Any, the grouping and the list or tile view are unchanged, and Reset all is no longer shown.
6. **Given** only a search, **When** the user clears it with the search box's clear button or "Clear search", **Then** only the search is cleared and any filters stay on.
7. **Given** filters that no firearm meets with no search, **When** the list is shown, **Then** the page says no firearms match the filters, offers "Reset filters", and still offers to include disposed firearms when some are hidden.
8. **Given** the photo filter on, **When** the user goes to another page and back, **Then** the filter is still on; **and When** the database is closed and opened again, **Then** the filters are back to their defaults.
9. **Given** the photo filter on, **When** the user opens the Export dialog, **Then** "Current results" is offered, its count and description reflect the photo filter, and choosing it exports exactly the firearms the page shows, with what is mounted on them.

---

### User Story 4 - See the Count and Value of What Is Shown (Priority: P2)

A collector filters to the firearms without photos, or searches for a maker, and wants to know how many there are and what they are worth. The page heading says how many of the collection's firearms are shown and their value out of the collection's total.

**Why this priority**: The owner asked for "a value total based on what is filtered"; it turns the filter into a quick valuation of part of the collection.

**Independent Test**: With a filter, a search, and both, confirm the heading reads "N of M firearms · $X of $Y estimated replacement value" with N and X matching the list, and that with neither it reads as it does today.

**Acceptance Scenarios**:

1. **Given** 9 active firearms and a collection total of $16,735, **When** the photo filter shows 4 firearms, **Then** the heading reads "4 of 9 firearms · $X of $16,735 estimated replacement value", X being the shown firearms' values plus those of the accessories mounted on them (FR-010).
2. **Given** only a search, **When** it matches 2 active firearms, **Then** the heading reads "2 of 9 firearms · …" the same way.
3. **Given** no search and Photos: Any, **When** the page is shown (with Disposed firearms on Hide or Show), **Then** the heading reads as it does today: "9 firearms · $16,735 estimated replacement value · 1 disposed".
4. **Given** a disposed firearm shown with Disposed firearms: Show, **When** the heading is read, **Then** the disposed firearm counts in neither the shown count nor the shown value, and "· 1 disposed" still counts the whole collection.
5. **Given** an uninsured firearm hidden by the filter, **When** the page is shown, **Then** the insurance banner still names it among the uninsured.
  _Amended by [spec 039](../039-niter-colors/spec.md): the coverage summary's Uninsured segment still counts it (039 FR-007)._
6. **Given** a shown firearm valued at $2,400 with an $800 suppressor mounted on it, and a shown firearm with another shown firearm mounted on it, **When** the heading is read, **Then** the shown value counts the suppressor once and each firearm once.

---

### User Story 5 - Filter the Accessories Page the Same Way (Priority: P3)

A collector who also photographs their optics and lights opens the Accessories page, which has the same Filter menu, with "Disposed accessories" and "Photos", the same Reset all, and a heading count that follows the list.

**Why this priority**: The owner chose to carry the filter to the Accessories page, whose toolbar is the same pattern; accessories have photos too. It builds on the firearm stories.

**Independent Test**: On the Accessories page, choose Without photos; confirm the list shows exactly the accessories with no photos of their own, the heading reads "N of M accessories", and Reset all returns the full list.

**Acceptance Scenarios**:

1. **Given** seven active accessories, two without photos, **When** the user chooses Photos: Without photos, **Then** the list shows exactly those two and the heading reads "2 of 7 accessories".
2. **Given** an accessory with no photo of its own mounted on a firearm that has photos, **When** the filter is set to Without photos, **Then** the accessory is listed.
3. **Given** the Accessories page's filters, **When** the user goes to the collection page, **Then** the collection page's filters are its own, unchanged.

---

### Edge Cases

- A firearm whose only photo is deleted is a firearm without photos from then on; a firearm deleted from the collection leaves whichever list it was on.
- Imported firearms and accessories arrive without photos (001 FR-019: import brings records without photos), so they are without photos until one is added.
- A collection with no firearms at all shows the existing "Start the record" screen, with no toolbar, as today; the same holds for the Accessories page's empty screen.
- A one- or two-character search, which is matched differently from a longer one (001 FR-013 as amended by issue #46), combines with the filter the same way.
- The heading's "N of M" counts active firearms, as its total did; with Disposed firearms: Show and no search or photo filter, nothing is narrowed and the heading reads as today.
- The "Include N disposed firearms" link in an empty result chooses Disposed firearms: Show, as it turned the checkbox on before.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The collection page MUST have a **Filter** menu button beside "Group by" holding two choices, each a group of options: "Disposed firearms" (Hide, the default; Show) and "Photos" (Any, the default; With photos; Without photos). It replaces the "Show disposed" checkbox, whose effect "Disposed firearms: Show" keeps (001 FR-025).
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): the menu also holds "Value updated" and "Last verified", each Any (the default) or "Over <period> ago" in the database's period, and the button counts them as it counts the others (023 FR-014)._
  _Amended by [spec 029](../029-storage-locations/spec.md): the Filter menu also has a Storage location choice (029 FR-006)._
  _Amended by [spec 034](../034-documents-filter/spec.md): the menu also holds a "Documents" group after Photos (Any, With documents, Without documents), counted among the filters on (034 FR-001, FR-006)._
- **FR-002**: A firearm MUST count as having photos when at least one photo is attached to its own record. Photos of records mounted on it do not count.
- **FR-003**: The filters MUST combine with the search and the grouping: the list shows exactly the firearms that meet all of them. A disposed firearm is listed only while Disposed firearms is on Show, under whichever photo choice its own photos meet.
- **FR-004**: The filters MUST apply alike to the list and tile views, and grouping MUST group only the firearms the filters leave, showing no group that would be empty.
- **FR-005**: Adding the first photo to a firearm, deleting its last photo, deleting the firearm, or disposing of it or reversing that MUST be reflected the next time the collection page shows the list, with no step by the user beyond returning to it.
- **FR-006**: The Filter button MUST show how many filters differ from their defaults ("None", "1 on", "2 on"), on screen and in its accessible name, and the menu MUST show each filter's current choice. Button and menu MUST be operable by keyboard alone and follow the "Group by" menu's pattern.
- **FR-007**: A **Reset all** button MUST appear beside the Filter button while the search box holds text or any filter differs from its default, and choosing it MUST clear the search and put every filter back to its default. It MUST NOT change the grouping or the list or tile view. The search's own clear button and "Clear search" MUST still clear only the search. When no firearm meets the filters and there is no search, the page MUST say that no firearms match the filters and offer "Reset filters", besides the existing offer to include disposed firearms when some are hidden.
- **FR-008**: The filter choices MUST be kept while the user moves between pages and records, as the search and grouping are, and MUST start at their defaults each time a database is opened. They are not stored in the database or the machine's settings.
- **FR-009**: While a search or the photo filter narrows the list, the page heading MUST read "N of M firearms · $X of $Y estimated replacement value · D disposed", where N is the number of active firearms shown, M the number of active firearms, X the shown value (FR-010), Y the collection total (001 FR-015), and D the number of disposed firearms in the collection. Otherwise it MUST read as it does today. Disposed firearms shown count in neither N nor X.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): a date filter narrows the list as the photo filter does, so the heading reads "N of M firearms" while one is on (023 FR-015)._
- **FR-010**: The shown value MUST be the sum of the estimated values of the active firearms shown and of the active records mounted on them at any depth, each record counted once, so that it covers what "Current results" would export of active records; Y is the collection total (001 FR-015, which counts every active firearm and accessory, mounted or not). A record with no value adds nothing.
- **FR-011**: The insurance attention banner, the section tabs' counts and the Insurance page MUST NOT change with the filters or the search.
  _Amended by [spec 039](../039-niter-colors/spec.md): the banner is now the coverage summary, which still doesn't change with the filters or the search (039 FR-007, FR-010)._
- **FR-012**: Export's "Current results" choice (001 Edge Case "export while a filter is active") MUST include the photo filter: it is offered whenever the search or the filters narrow the list, its count and description reflect the photo filter, and it exports exactly the firearms the collection page shows, with what is mounted on them.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): "Current results" includes the date filters too, and its description names them ("whose value is out of date", "due for a check") (023 FR-015)._
- **FR-013**: The Accessories page MUST have the same Filter menu ("Disposed accessories": Hide, Show; "Photos": Any, With photos, Without photos), replacing its "Show disposed" checkbox (006 FR-016), the same Reset all (FR-007) and the same reset offer when nothing matches, and its heading MUST read "N of M accessories" while its search or photo filter narrows its list. An accessory has photos when at least one photo is attached to its own record. The Accessories page's search and filters are its own, independent of the collection page's. Its heading gains no value.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): the Accessories page's Filter menu gains the same two date groups (023 FR-014)._
- **FR-014**: Filtering MUST stay within the search budget: each list returns within 500 ms at 10,000 records, for every combination of photo choice, search, grouping and disposed choice.
- **FR-015**: The firearm and accessory record pages MUST be unchanged.

### Key Entities

- **Filter choices** (per list page): Disposed (Hide, Show) and Photos (Any, With photos, Without photos), beside the search, the grouping and the view in the page's browse state. Not stored.
- **Photo** (existing, 001 FR-007, FR-008; 006 FR-007a): an image attached to a firearm or to an accessory. A record has photos when one or more is attached to it.
- **Shown totals**: the number of active records the list shows and, on the collection page, their value (FR-010), computed with the list.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every photo choice, combined with every grouping and with both disposed choices, the list holds exactly the records that meet all the choices: none missing and none extra.
- **SC-002**: At 10,000 records, half of them with photos, the filtered list and its shown totals are returned within 500 ms for each photo choice, with and without a search, grouped and not.
- **SC-003**: From any combination of search and filters, one action returns the list to every active record.
- **SC-004**: The Filter button and menu and the Reset all button can be reached and operated by keyboard alone, and the Filter button's accessible name states how many filters are on, as the "Group by" control's states its choice.
- **SC-005**: The heading's shown count equals the number of active records in the list, and its shown value equals the sum FR-010 defines for them, in every combination of search and filters.

## Assumptions

- "001's existing list filters" are the search, the grouping and the disposed toggle on the collection page (001 FR-012, FR-013, FR-025). The photo filter is a further filter beside them, not a replacement for any.
- The filter is about photos, not documents: a record with only documents attached has no photos.
- The order of the list (make, then model) is unchanged. Sorting is issue #45's; a sort control can sit beside "Group by" and Filter without either depending on the other.
- No data changes: the photos a record has are already recorded, so no schema step, import column or seed record is added.

## Relationship to Other Features

- **001**: FR-025's disposed toggle moves into the Filter menu (FR-001); FR-015's collection total stays in the heading, after "of", while the list is narrowed (FR-009); the `list_firearms` contract gains a photo input and the shown totals, and its export's "Current results" carries the photo filter (FR-012). Each gets an `_Amended by_` note.
- **006**: FR-016's disposed-records toggle on the Accessories page moves into its Filter menu, and `list_accessories` gains the photo input (FR-013). Each gets an `_Amended by_` note.
- **007**: FR-015's rule that only a record's own documents are searched is the model for FR-002's own-photos rule.
- **#15 (photo gallery, not specified yet)**: the issue calls this filter "a natural entry point" into the gallery. The gallery is not built here. A gallery shows only records with photos, so it can start from "With photos"; nothing in the filter depends on how the gallery is entered.
- **#45 (sort the collection, queued)**: a sort changes the list's order, the filters which records it holds, so the two are independent controls.
- **020 (#57, items with no value, in flight)**: may change how the collection list shows values; a record with no value adds nothing to the shown value.

## Source Request

This feature was filed as GitHub issue #14, "Filter the firearms list by whether a firearm has photos", and pulled into the 0.2.0 milestone on 2026-11-28.

**The issue, as filed:**

> New feature, not yet specified. Run it through `/speckit-specify`.
>
> ## Request (2026-09-26)
>
> Let users filter the firearms list by whether a firearm has any photos attached (with photos / without photos), alongside 001's existing list filters.
>
> ## Notes
>
> - A natural entry point into the photo gallery (#15). Consider specifying the two together.
> - Performance budget: the filter has to stay within search ≤500 ms at 10,000 items.

**The owner's words, 2026-11-28, on pulling 1.0.0 issues into 0.2.0:**

> For planning purposes, I'd like to get as many features done as possible (without sacrificing quality) for 0.2.0.

Approving that pull, including this issue:

> yes but there are still the 5 hour usage windows to deal with no matter what, so maintain the number of concurrent workers limit (4)

**The owner's answers, 2026-11-29**, are quoted under [Clarifications](#clarifications).
