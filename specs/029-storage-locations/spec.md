# Feature Specification: Storage Locations, with Unscheduled Coverage per Location

**Feature Branch**: `fm/hoplodex-016-storage-locations`

**Created**: 2026-12-01

**Status**: Final. [Clarifications](#clarifications) records the owner's answers.

**Input**: User description: GitHub issue #16, "Storage locations, with blanket insurance per location". The request is reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-12-01

Each answer quotes the chosen option's text. The owner's own words, where they changed an option, are quoted too.

- Q: What is a storage location? (D1) → A: "A list you manage. Each location has a unique name and optional notes."
- Q: Where are locations managed? (D2) → A: "A Storage locations page of its own in the top bar."
- Q: Which records have a location? (D3) → A: "Firearms and accessories. A mounted one is wherever the record it is mounted on is; it can't be set separately, and it keeps that location when unmounted."
- Q: How is a policy tied to locations? (D4) → A: "A policy's unscheduled coverage applies at every location, or only at one or more chosen ones. It has one limit and one limit per firearm or accessory, shared by all of them. At most one unscheduled policy is in force at any location on any date." The owner added: "D4 A but I think I would prefer a multi select list box with checkmarks instead of using more screen real estate."
- Q: What covers a record with no location? (D5) → A: "Only a policy that applies at every location covers it. Otherwise it is uninsured, and the reason says it has no storage location."
- Q: What happens to an existing database on upgrade? (D6) → A: "Existing unscheduled policies have no choice recorded, and their records show coverage that can't be confirmed until you choose."
- Q: How are many records assigned at once? (D7) → A: "Each location has \"Add firearms and accessories…\": a searchable checklist that moves the chosen records there." The owner added: "D7 A, but this would also a good use of the new multi select checkbox feature from the collection and accessory pages."
- Q: Is a record excluded from unscheduled coverage, and what follows if so? (D8 to D10) → A: The owner, verbatim: "Drop the exclusion concept for now". See [Out of Scope](#out-of-scope).
- Q: Where does a location show while browsing? (D11) → A: "As A, plus a location choice in each page's Filter menu." (A: "On record pages and forms, as a Group by choice on both browse pages, and found by their search.")
- Q: What does deleting a location do? (D12) → A: "Ask where its records go: another location, or none. Refuse while it is the only location an unscheduled policy is limited to."
- Q: How does a restore from a backup (spec 031) put things back in a storage location? (2026-12-02, after the merge with 031, which numbers a backup's records by row) → A: The owner answered "Yes give the locations a permanent ID": give storage locations a permanent hidden identifier like records and policies have, so a restore puts things back in the exact location if it still exists, and otherwise in none. Recorded as FR-016.
- Q: What does the spreadsheet carry? (D13) → A: "Record rows and policy rows name their locations, and a fourth Storage locations table carries each location's notes. Import creates any location it doesn't know."

## User Scenarios & Testing *(mandatory)*

In this spec a **record** is one firearm or one accessory. **Unscheduled coverage** is what earlier specs call blanket coverage (026). A **storage location** is a place where records are kept. A record's **location** is where FR-004 says it is. A policy **applies** at a location as FR-007 defines.

### User Story 1 - Say Where Each Firearm and Accessory Is Kept (Priority: P1)

A collector keeps most of their firearms at home and a few at a cabin. They name the two places, say which records are at each, and can then see and find what is where.

**Why this priority**: Nothing else in the issue works until a record has a location.

**Independent Test**: Add two locations, assign records to each, move one, and check the record pages, grouping and search.

**Acceptance Scenarios**:

1. **Given** no storage locations, **When** the user adds "Home" and "Cabin", **Then** each is listed with no records.
2. **Given** both locations, **When** the user chooses "Cabin" on a firearm's form and saves, **Then** its page shows "Cabin", grouping by storage location lists it under "Cabin", and filtering by "Cabin" lists it.
3. **Given** a firearm at "Home" with an optic mounted on it, **When** the user moves the firearm to "Cabin", **Then** the optic is at "Cabin" too; **and When** the optic is then unmounted, **Then** it stays at "Cabin".
4. **Given** many records with no location, **When** the user adds them to "Home" in one step, **Then** every chosen record is at "Home".
5. **Given** records selected on the Collection or Accessories page, **When** the user moves them to "Cabin" from the selection bar, **Then** each is at "Cabin", except any disposed record, and any mounted record whose host isn't moving, which the confirmation counts as left out; **and When** they undo it, **Then** each is back where it was.
6. **Given** a location holding records, **When** the user deletes it, **Then** they are asked where those records go, and no record is deleted or left pointing at the deleted location.

---

### User Story 2 - Insure Each Location with Its Own Unscheduled Coverage (Priority: P1)

The collector's homeowners policy covers what is at home, and a second policy covers what is at the cabin. Each limit is compared only with what that policy covers.

**Why this priority**: It is what the issue asks for, and it replaces the one-blanket-policy rule (001 FR-036).

**Independent Test**: With two locations, one unscheduled policy on each, and records at both and at none, check every record's warning, the Insurance page's totals and lists, and each policy's card.

**Acceptance Scenarios**:

1. **Given** an unscheduled policy applying at "Home" and another applying at "Cabin" over the same dates, **When** both are saved, **Then** both are in force, and each counts only the unscheduled records at its location.
2. **Given** those policies, **When** the records at "Cabin" are worth more than the cabin policy's limit, **Then** only the records at "Cabin" are under-insured.
3. **Given** an unscheduled policy applying at "Home", **When** the user saves another applying at "Home" with overlapping dates, or one applying at every location, **Then** the form refuses it and names the policy and the location in conflict.
4. **Given** those policies, **When** a firearm is moved from "Home" to "Cabin", **Then** its coverage and both totals change at once.
5. **Given** policies limited to chosen locations and an unscheduled firearm with no location, **When** the user views it, **Then** it is uninsured and the reason is that it has no storage location.
6. **Given** an unscheduled firearm at a location no policy in force applies at, **When** the user views it, **Then** it is uninsured and the reason names the location.
7. **Given** a scheduled firearm, **When** it is at any location or none, **Then** its coverage is its schedule's.
8. **Given** a database from before this feature with unscheduled coverage in force, **When** it is upgraded, **Then** no location exists, no unscheduled policy has a choice of where it applies, a record it covers shows "Locations not recorded" and not "Covered"; **and When** the user chooses "Every location" on the policy, **Then** each record shows what it showed before.

---

### User Story 3 - Carry Storage Locations Through the Spreadsheet (Priority: P3)

The collector moves their collection to a new database through an export, and every location, record location and policy's choice of where it applies arrives.

**Why this priority**: 016 makes the export a complete copy; leaving these out would silently change coverage after a move.

**Independent Test**: Export a collection with all of the above, import into an empty database in both formats, and compare.

**Acceptance Scenarios**:

1. **Given** two locations, records at each and at none, a policy limited to one and a policy applying at every location, **When** the user exports and imports into an empty database (workbook or CSV), **Then** all of it is the same.
2. **Given** a policy row with unscheduled coverage that doesn't say where it applies (blank cells or absent columns, as in a spreadsheet exported before this feature), **When** it is imported, **Then** it is a row error saying what to enter.
3. **Given** record rows with no storage location, **When** they are imported, **Then** those records have none.
4. **Given** a row naming a storage location that is neither in the database nor in the Storage locations table, **When** it is imported, **Then** the location is created with no notes.

### Edge Cases

- **Two policies share a boundary day** at a location: as 001 FR-036, the later-starting one is in force there.
- **A renewal**: a lapsing policy's warning is held back (001 FR-028) only when later unscheduled policies take over every location it applies at; the same holds per location for the expired warning.
- **A location added while a policy applies at every location**: that policy covers it.
- **A new location while every policy is limited**: records there are uninsured until a policy applies there.
- **A policy limited to a location with nothing in it**: saved, covering nothing.
- **A disposed record** keeps its location, counts nowhere, and has it again when restored.
- **A record with no value, or valued at $0**: never flagged (020 FR-004), wherever it is.
- **026's Together choice**: a firearm and what is mounted on it share a location, so a group is never split between two policies.
- **A policy with no choice recorded** counts as applying at every location for FR-008 and for what it would cover (FR-014).
- **Neither the limit per record (026 FR-018) nor the choice is recorded** (an upgrade across both): the record shows "Limit not recorded", and the policy's card says both are missing.
- **Exporting a policy whose choice isn't recorded**: its cells are blank, so importing that row is a row error until they are filled, and the records naming the policy fail with it (016 FR-012), as for 026's unrecorded limit. Choosing on the policy first avoids it.

## Requirements *(mandatory)*

### Functional Requirements

**Storage locations**

- **FR-001**: The user MUST be able to add, rename, edit and delete storage locations. Each has a name, required, on one line, unique ignoring letter case and surrounding spaces, and not "No storage location" (the lists' heading for records with none), and optional notes.
- **FR-002**: Locations MUST be managed on a "Storage locations" page of its own, reached from the top bar. It lists each location with its firearm and accessory counts, their value, and the unscheduled policy in force there, or that none is. A new location MUST also be addable from each place a location is chosen.
- **FR-003**: Deleting a location MUST first say what is kept there and ask where it goes: another location, or none. It MUST be refused while it is the only location an unscheduled policy is limited to.

**A record's location**

- **FR-004**: A firearm and an accessory each MUST be able to have one location or none. A mounted record's location is that of the record at the top of its chain of mounts, and it can't be set on the mounted record. On unmounting, a record keeps the location it had while mounted.
- **FR-005**: Each location MUST offer "Add firearms and accessories…", a searchable checklist that moves the chosen records there. It lists every active firearm and accessory, those with no storage location first and then the rest, and draws at most 200 rows, with a line saying to search to find the rest (the owner's answer, 2026-12-02). The selection bar on the Collection and Accessories pages (023 FR-007) MUST also move the selected records to a chosen location, or to none, after a confirmation, with Undo. Neither moves a mounted record by itself (FR-004), and the selection bar leaves disposed records out; the confirmation counts what is left out.
- **FR-006**: A record's location MUST show on its page and forms. Both browse pages MUST group by storage location, with "No storage location" for the rest, their Filter menu MUST offer a storage location choice (any, one location, or no storage location), and their search MUST find a record by its location's name.

**Coverage**

- **FR-007**: A policy with unscheduled coverage MUST apply either at **every location** (records with none included) or only at **chosen locations**, one or more. Chosen locations are picked in a dropdown list that takes several, each marked with a checkmark, and stays one line tall while closed. Saving MUST require the choice, with nothing preselected where none is recorded. A policy MUST take at most 100 chosen locations, refused with "Choose at most 100 locations." (the owner's limit, 2026-12-02). Its limit, its limit per record and its other unscheduled settings (026) are one set, shared by all it covers.
- **FR-008**: At most one unscheduled policy MUST be in force at any location on any date. Two unscheduled policies MUST NOT be saved with dates overlapping by more than one shared boundary day when either applies at every location or both apply at the same location. This replaces 001 FR-036's rule of one for the collection.
- **FR-009**: An unscheduled record MUST be covered by the unscheduled policy in force that applies at its location. A record with no location is covered only by a policy that applies at every location. With none, it is uninsured, and the reason MUST say whether it has no location or no policy applies there.
- **FR-010**: Each policy's totals, limits, counts and warnings (001 FR-017, 026 FR-003 to FR-008) MUST be worked out over only the records it covers. Scheduled coverage doesn't depend on location. Nothing is stored per record about which policy covers it.
- **FR-011**: The Insurance page's totals MUST stay one set for the collection. Each policy's card MUST say where its unscheduled coverage applies. The policy deletion dialog MUST count only the records that policy covers.

**Spreadsheet**

- **FR-012**: Export and import MUST carry each location with its notes (a fourth, Storage locations table), each record's location, and each unscheduled policy's choice of where it applies. A location named by a row and not yet known is created. It is created only when a saved or replaced record ends up in it, so a row that fails, or that matches a record and is kept or skipped, leaves none behind; and a mounted row's own cell creates none while its mount succeeds, since the record is where its host is, but does when the mount fails and the record is left unmounted. The blank spreadsheet gains the same. As rows are held to the form's rules (016 FR-008, as 026 FR-016 does), a row with unscheduled coverage that doesn't say where it applies is a row error.
- **FR-013**: The export's statement of what leaves the device MUST name storage locations and their notes.

**Storage and upgrade**

- **FR-014**: The data MUST be added by a new upgrade step that creates no location, assigns none and records no choice of where any existing unscheduled policy applies. While the unscheduled policy that would cover a record has no choice recorded, the application MUST NOT say the record is covered by it, in the way of 026 FR-018: a record it would otherwise report as covered shows the warning "Locations not recorded" and counts as needing attention; its value has its own part of the Insurance page's overview, never "Covered"; and the policy's card says that where it applies isn't recorded and asks the user to edit the policy. Such a policy is worked out as applying at every location.
- **FR-015**: New or changed text and controls MUST keep their labels, roles and keyboard operation; a warning never depends on color alone.
- **FR-016**: Each storage location MUST have a permanent hidden identifier (its **uid**, as 009 FR-001 gives records, policies, photos and documents theirs), made when it is created, never changed and never sent to the page or written to a spreadsheet. A restore from a backup (031) matches locations by uid, never by the integer id the backup happens to number them with: (a) a deleted firearm or accessory brought back is in the location here whose uid is the backup's, and has none if there is none, the comparison saying so before anything is restored (a mounted record follows its host, FR-004); (b) a deleted policy brought back, or a changed policy's "Unscheduled coverage" restored, applies at every location if it did, and otherwise at the locations here whose uids are the backup's, leaving out those that are gone and saying so, and when none is left it is "Locations not recorded" (FR-014); (c) a changed record keeps its current location, with no comparison row for it; (d) the comparison names a location by looking its uid up, in this database or, when it is gone from it, in the backup.

### Key Entities

- **Storage location**: a name and optional notes.
- **Firearm** and **Accessory**: each gains an optional storage location.
- **Insurance policy**: gains, with unscheduled coverage only, whether it applies at every location or at chosen ones, and which (unrecorded only on a policy from before the upgrade).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For any collection, no screen reports a record as covered by unscheduled coverage unless a policy in force applies at its location.
- **SC-002**: No screen reports a record as covered by unscheduled coverage whose choice of where it applies isn't recorded. After an upgraded database's policies are set to every location, it shows every warning and total it showed before.
- **SC-003**: An export imported into an empty database reproduces every location, record location and, for every policy that has one, choice of where it applies, in both formats.
- **SC-004**: With 10,000 firearms and 10,000 accessories across 20 locations, listing, searching, grouping and the Insurance page stay within their budgets (search 500 ms, actions 1 s).

## Assumptions

- Locations are a flat list; a safe inside a house, if wanted, is its own location or goes in notes.
- No history of where a record has been is kept.
- A location carries no address or other structured detail.
- Location doesn't affect scheduled coverage.

## Out of Scope

- **Excluding a firearm or accessory from unscheduled coverage.** The issue suggests this feature as the natural place for it. That idea is not taken up (owner, 2026-12-01: "Drop the exclusion concept for now"): every unscheduled record stays subject to unscheduled coverage as FR-009 says.
- Locations inside other locations, a history of moves, and address or other structured detail on a location.

## Relationship to Other Features

Amends 001 FR-014, FR-015, FR-017, FR-024, FR-028, FR-034 and FR-036 and its single-location assumption, 006 FR-008, FR-009, FR-013 and FR-017, 016's tables, 021's Filter menu, 023 FR-007's selection bar, 026 FR-003 to FR-008, and 031 FR-016 and FR-024 (the location a restored record or policy comes back in, FR-016 here). It is designed on top of spec 026 (pull request #308), which must merge first. Spec 023 (pull request #298) has merged.

## Source Request

This feature was filed as GitHub issue #16, "Storage locations, with blanket insurance per location".

**The issue, verbatim:**

> New feature, not yet specified. Run it through `/speckit-specify`.
>
> ## Request
>
> Designate firearm storage locations, and attach locations to insurance policies. (Added 2026-09-20, from the discussion of implicit blanket coverage, 001's FR-036.)
>
> ## Context
>
> 001 assumes all firearms are kept in one place, which is why at most one blanket policy can be in force (FR-036). This feature would revisit that: one blanket policy in force *per location*. It's also the natural place to add excluding a firearm from blanket coverage.
>
> **Amends:** FR-036 and the insurance status logic (FR-014).
