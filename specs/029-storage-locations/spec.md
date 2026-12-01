# Feature Specification: Storage Locations, with Unscheduled Coverage per Location

**Feature Branch**: `fm/hoplodex-016-storage-locations`

**Created**: 2026-12-01

**Status**: Draft. The requirements below follow the recommended answer to every open decision, each tagged `[D#]`. None of those answers is the owner's yet.

**Input**: User description: GitHub issue #16, "Storage locations, with blanket insurance per location". The request is reproduced under [Source Request](#source-request) so this spec stands on its own.

## User Scenarios & Testing *(mandatory)*

In this spec a **record** is one firearm or one accessory. **Unscheduled coverage** is what earlier specs call blanket coverage (026). A **storage location** is a place where records are kept. A record's **location** is where FR-004 says it is. A policy **applies** at a location as FR-007 defines.

### User Story 1 - Say Where Each Firearm and Accessory Is Kept (Priority: P1)

A collector keeps most of their firearms at home and a few at a cabin. They name the two places, say which records are at each, and can then see and find what is where.

**Why this priority**: Nothing else in the issue works until a record has a location.

**Independent Test**: Add two locations, assign records to each, move one, and check the record pages, grouping and search.

**Acceptance Scenarios**:

1. **Given** no storage locations, **When** the user adds "Home" and "Cabin", **Then** each is listed with no records.
2. **Given** both locations, **When** the user chooses "Cabin" on a firearm's form and saves, **Then** its page shows "Cabin", and grouping by storage location lists it under "Cabin".
3. **Given** a firearm at "Home" with an optic mounted on it, **When** the user moves the firearm to "Cabin", **Then** the optic is at "Cabin" too; **and When** the optic is then unmounted, **Then** it stays at "Cabin". `[D3]`
4. **Given** many records with no location, **When** the user adds them to "Home" in one step, **Then** every chosen record is at "Home". `[D7]`
5. **Given** a location holding records, **When** the user deletes it, **Then** they are asked where those records go, and no record is deleted or left pointing at the deleted location. `[D12]`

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
5. **Given** policies limited to chosen locations and an unscheduled firearm with no location, **When** the user views it, **Then** it is uninsured and the reason is that it has no storage location. `[D5]`
6. **Given** an unscheduled firearm at a location no policy in force applies at, **When** the user views it, **Then** it is uninsured and the reason names the location.
7. **Given** a scheduled firearm, **When** it is at any location or none, **Then** its coverage is its schedule's.
8. **Given** a database from before this feature, **When** it is upgraded, **Then** no location exists, every unscheduled policy applies at every location, and every warning and total is as before. `[D6]`

---

### User Story 3 - Leave a Firearm Out of Unscheduled Coverage (Priority: P2)

One firearm isn't covered by any unscheduled coverage: the insurer won't take it. The collector excludes it, so the policy's total no longer counts it and the application no longer reports it as covered.

**Why this priority**: The issue names this as the natural place to add it. It stands alone: it works with no storage location at all.

**Independent Test**: Exclude a firearm and an accessory with one policy in force, check their warnings, the totals and the lists, then include them again.

**Acceptance Scenarios**:

1. **Given** an unscheduled firearm covered by a policy, **When** the user excludes it in the coverage dialog, **Then** it is uninsured with the reason that it is excluded, and its value leaves the policy's total. `[D8]` `[D9]`
2. **Given** an excluded firearm with an optic mounted on it, **Then** the optic is covered or not as if the firearm were scheduled. `[D10]`
3. **Given** an excluded firearm, **When** the user schedules it on a policy, **Then** it is no longer excluded.
4. **Given** an excluded firearm, **When** the user chooses "Not scheduled", **Then** unscheduled coverage applies to it again.

---

### User Story 4 - Carry Locations and Exclusions Through the Spreadsheet (Priority: P3)

The collector moves their collection to a new database through an export, and every location, record location, policy limitation and exclusion arrives.

**Why this priority**: 016 makes the export a complete copy; leaving these out would silently change coverage after a move.

**Independent Test**: Export a collection with all of the above, import into an empty database in both formats, and compare.

**Acceptance Scenarios**:

1. **Given** two locations, records at each and at none, a policy limited to one, and an excluded record, **When** the user exports and imports into an empty database (workbook or CSV), **Then** all of it is the same. `[D13]`
2. **Given** a row that is both excluded and scheduled, **When** it is imported, **Then** it is a row error.
3. **Given** a spreadsheet exported before this feature, **When** it is imported, **Then** it imports as before: no location, nothing excluded, and unscheduled policies apply at every location.

### Edge Cases

- **Two policies share a boundary day** at a location: as 001 FR-036, the later-starting one is in force there.
- **A renewal**: a lapsing policy's warning is held back (001 FR-028) only when later unscheduled policies take over every location it applies at; the same holds per location for the expired warning.
- **A location added while a policy applies at every location**: that policy covers it.
- **A new location while every policy is limited**: records there are uninsured until a policy applies there.
- **A policy limited to a location with nothing in it**: saved, covering nothing.
- **A disposed record** keeps its location and its exclusion, counts nowhere, and has both again when restored.
- **A record with no value, or valued at $0**: never flagged (020 FR-004), excluded or not.
- **026's Together choice**: a firearm and what is mounted on it share a location, so a group is never split between two policies. `[D3]`

## Requirements *(mandatory)*

### Functional Requirements

**Storage locations**

- **FR-001**: The user MUST be able to add, rename, edit and delete storage locations. Each has a name, required and unique ignoring letter case and surrounding spaces, and optional notes. `[D1]`
- **FR-002**: Locations MUST be managed in a "Storage locations" section of the Insurance page, and a new one MUST be addable from each place a location is chosen. The section lists each location with its firearm and accessory counts, their value, and the unscheduled policy in force there, or that none is. `[D2]`
- **FR-003**: Deleting a location MUST first say what is kept there and ask where it goes: another location, or none. It MUST be refused while it is the only location an unscheduled policy is limited to. `[D12]`

**A record's location**

- **FR-004**: A firearm and an accessory each MUST be able to have one location or none. A mounted record's location is that of the record at the top of its chain of mounts, and it can't be set on the mounted record. On unmounting, a record keeps the location it had while mounted. `[D3]`
- **FR-005**: A location's page of records MUST let the user add several firearms and accessories to it in one step, found by search. `[D7]`
- **FR-006**: A record's location MUST show on its page and forms. Both browse pages MUST group by storage location, with "No storage location" for the rest, and their search MUST find a record by its location's name. `[D11]`

**Coverage**

- **FR-007**: A policy with unscheduled coverage MUST apply either at **every location** (records with none included) or only at **chosen locations**, one or more. Its limit, its limit per record and its other unscheduled settings (026) are one set, shared by all it covers. `[D4]`
- **FR-008**: At most one unscheduled policy MUST be in force at any location on any date. Two unscheduled policies MUST NOT be saved with dates overlapping by more than one shared boundary day when either applies at every location or both apply at the same location. This replaces 001 FR-036's rule of one for the collection.
- **FR-009**: An unscheduled record MUST be covered by the unscheduled policy in force that applies at its location. A record with no location is covered only by a policy that applies at every location. With none, it is uninsured, and the reason MUST say whether it has no location or no policy applies there. `[D5]`
- **FR-010**: Each policy's totals, limits, counts and warnings (001 FR-017, 026 FR-003 to FR-008) MUST be worked out over only the records it covers. Scheduled coverage doesn't depend on location. Nothing is stored per record about which policy covers it.
- **FR-011**: A firearm or accessory MUST be able to be **excluded** from unscheduled coverage, chosen in its coverage dialog, where excluded, scheduled and neither are the choices, one at a time. It stays excluded until the user changes it, whatever policies come and go. `[D8]`
- **FR-012**: An excluded record with a value above $0 MUST be uninsured, listed under "Not covered" with the reason, and left out of every unscheduled policy's totals and counts. `[D9]`
- **FR-013**: Excluding a record MUST NOT exclude what is mounted on it. Under 026's Together, an accessory whose nearest firearm is excluded counts on its own, as with a scheduled firearm. `[D10]`
- **FR-014**: The Insurance page's totals MUST stay one set for the collection. Each policy's card MUST say where its unscheduled coverage applies. The policy deletion dialog MUST count only the records that policy covers.

**Spreadsheet**

- **FR-015**: Export and import MUST carry each location with its notes, each record's location and exclusion, and each unscheduled policy's choice of locations. A location named by a row and not yet known is created. A row that is excluded and scheduled is a row error. The blank spreadsheet gains the same. `[D13]`
- **FR-016**: The export's statement of what leaves the device MUST name storage locations and their notes.

**Storage and upgrade**

- **FR-017**: The data MUST be added by a new upgrade step that creates no location, assigns none, excludes nothing and makes every unscheduled policy apply at every location. `[D6]`
- **FR-018**: New or changed text and controls MUST keep their labels, roles and keyboard operation; a warning never depends on color alone.

### Key Entities

- **Storage location**: a name and optional notes.
- **Firearm** and **Accessory**: each gains an optional storage location and an excluded-from-unscheduled-coverage choice.
- **Insurance policy**: gains, with unscheduled coverage only, whether it applies at every location or at chosen ones, and which.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For any collection, no screen reports a record as covered by unscheduled coverage unless a policy in force applies at its location and it isn't excluded.
- **SC-002**: A database upgraded from before this feature shows every warning and total it showed before.
- **SC-003**: An export imported into an empty database reproduces every location, record location, exclusion and policy limitation, in both formats.
- **SC-004**: With 10,000 firearms and 10,000 accessories across 20 locations, listing, searching, grouping and the Insurance page stay within their budgets (search 500 ms, actions 1 s).

## Assumptions

- Locations are a flat list; a safe inside a house, if wanted, is its own location or goes in notes.
- No history of where a record has been is kept.
- A location carries no address or other structured detail. `[D1]`
- Location doesn't affect scheduled coverage.

## Relationship to Other Features

Amends 001 FR-014, FR-015, FR-017, FR-024, FR-028, FR-034 and FR-036 and its single-location assumption, 006 FR-008, FR-009, FR-013 and FR-017, 016's tables, and 026 FR-003 to FR-008. It is designed on top of spec 026 (pull request #308), which must merge first.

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
