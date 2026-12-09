# Feature Specification: Unvalued Items

**Feature Branch**: `fm/hoplodex-057-no-value-items`

**Created**: 2026-11-28

**Status**: Draft

**Input**: GitHub issue #57, "Show which firearms and accessories have no estimated value". A firearm or accessory with no estimated replacement value takes no part in the insurance checks or the totals, and the collector needs to be able to tell, from the Insurance page, that the totals and warnings leave such records out, how many there are, and which ones.

## Clarifications

### Session 2026-11-29

The owner's answers to the decisions document, all as recommended:

- Q: Where does the collector learn that records have no estimated value, and how loud is it? → A: A quiet, muted line in the Insurance page's coverage overview, under the bar and its legend, in the app's neutral style (no warning color): "2 firearms and 1 accessory have no estimated value, so these totals leave them out." The list lower on the page stays. Nothing is added outside the Insurance page.
- Q: Does an explicit $0 count as "no estimated value"? → A: No. $0 is a deliberate value: only an unset value counts. A record valued at $0 still raises no warning and adds $0; where an unset one says "No value set", it says "Valued at $0" (the Collection and Accessories lists and a policy card), and its record's coverage says "Valued at $0, so there's nothing to check coverage against."
- Q: Where does the list of records with no estimated value go? → A: In its own "No estimated value" section, with its count. Some of those records are on a policy or under the blanket, so they don't belong under "Not covered", which then holds only "Uninsured".
- Q: Are disposed records left out? → A: Yes, as from the value summary today (001 FR-025).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See that the totals leave out records with no value (Priority: P1)

A collector opens the Insurance page. Every firearm and accessory that has a value is covered, so the coverage bar is all "Covered", but some current records have no estimated replacement value. Under the coverage bar, a quiet line says how many firearms and how many accessories have no estimated value and that the totals leave them out, so the collector knows the totals and the coverage picture are incomplete; lower on the page, a "No estimated value" section lists each of them by name, linking to its record, so the collector can set the missing values.

**Why this priority**: The whole of the issue: a collection where half the items have no value can look fully insured with a total that is far too low, and nothing next to the totals says so.

**Independent Test**: With a sandbox collection holding valued and unvalued current firearms and accessories, a disposed unvalued firearm, and a blanket policy covering everything valued, open the Insurance page and check the count beside the totals, the list's names and links, and that the disposed one is in neither.

**Acceptance Scenarios**:

1. **Given** current firearms and accessories of which some have no estimated value, **When** the user opens the Insurance page, **Then** the coverage overview shows, under the bar and its legend, a muted line saying how many firearms and how many accessories have no estimated value and that the totals leave them out ("2 firearms and 1 accessory have no estimated value, so these totals leave them out."), in the neutral style, not as a warning.
2. **Given** the same collection, **When** the user looks at the Insurance page, **Then** each current record with no estimated value is listed by name and serial number in its own "No estimated value" section, with how many there are, and activating one opens its record; "Not covered" lists only uninsured records.
3. **Given** a disposed firearm or accessory with no estimated value, **When** the user opens the Insurance page, **Then** it is neither counted nor listed (001 FR-025).
4. **Given** every current record has a value, **When** the user opens the Insurance page, **Then** nothing about missing values is shown.
5. **Given** no current record has a value, **When** the user opens the Insurance page, **Then** the page says to set values to see how much of the collection is covered in place of the bar (as today) and lists the records in the "No estimated value" section.
6. **Given** the Insurance page shows a count, **When** the user sets a value on one of the records, disposes of one, deletes one, adds a record with no value, or imports a spreadsheet, **Then** the count and the list reflect it as soon as the change is saved, as the totals do (001 FR-015).

---

### User Story 2 - A record valued at $0 on purpose (Priority: P2)

A collector records an accessory that came with a firearm and whose value is part of the firearm's, so they enter its estimated value as $0. That is a value they chose: the record is neither counted nor listed as having no estimated value, and where a record with no value says "No value set", it says "Valued at $0".

**Why this priority**: It decides whether the count from User Story 1 can ever reach zero for a collection that includes items whose value is counted elsewhere.

**Independent Test**: Give one current accessory a value of $0 and leave another unset; open the Insurance page, the Accessories page and both records, and check how each is shown.

**Acceptance Scenarios**:

1. **Given** a current accessory valued at $0 and one with no value, **When** the user opens the Insurance page, **Then** only the one with no value is counted in the coverage overview's line and listed in "No estimated value".
2. **Given** the same accessory valued at $0, **When** the user looks at the Accessories list, at the card of a policy it is scheduled on, or at its record, **Then** the list and the card say "Valued at $0" where an unset one says "No value set", and its record's coverage says "Valued at $0, so there's nothing to check coverage against."
3. **Given** every current record without a positive value is valued at $0, **When** the user opens the Insurance page, **Then** nothing about missing values is shown.
4. **Given** a current record valued at $0 and no blanket policy in force, **When** the user looks at its record, the lists or the Insurance page, **Then** it is not flagged uninsured or under-insured, since there is no value to lose (unchanged).

---

### User Story 3 - The coverage checks and the totals don't change (Priority: P1)

A collector relies on the uninsured and under-insured warnings on their records, the lists, the Collection page's banner and the Insurance page. Nothing about those changes: a record with no estimated value still adds nothing to the collection's total or to the blanket policy's total, is still never flagged uninsured or under-insured, and still says on its own record and in the lists that it has no value set.

**Why this priority**: The owner's decision on #56: not listing unvalued records as uninsured is likely correct. The new notice adds information; it must not move a warning.

**Independent Test**: Run the existing coverage scenarios (scheduled, blanket-covered, under-insured, expired policy, no blanket policy) with unvalued records added to each and check the warnings and the totals are what they are without them.

**Acceptance Scenarios**:

1. **Given** no blanket policy in force and an unscheduled current record with no estimated value, **When** the user looks at it anywhere, **Then** it is not flagged uninsured, its record's coverage says to add an estimated value to check coverage, and the lists say "No value set" (unchanged).
2. **Given** a blanket policy in force and unscheduled records some of which have no value, **When** the blanket total is compared with its limit, **Then** the records with no value add nothing (unchanged).
3. **Given** a record with no estimated value, **When** the collection's total and its firearms and accessories subtotals are shown, **Then** it adds nothing (unchanged).
4. **Given** valued records that are uninsured or under-insured, **When** unvalued records are added to the collection, **Then** the valued records' warnings, the coverage bar and its legend are unchanged apart from what FR-002 adds.

---

### Edge Cases

- A record with no estimated value that is scheduled on a policy, or unscheduled while a blanket policy is in force, is still counted and listed: coverage of it can't be checked whatever covers it. This is why the list has its own section rather than sitting under "Not covered".
- A record scheduled on an expired policy with no estimated value: counted and listed as having no value; not flagged uninsured on its record, in the lists or on the policy's card, whose expired-policy note says only a record with an estimated value counts as uninsured.
- Only firearms, or only accessories, have no value: the count names only that kind ("2 firearms").
- One record with no value: the count reads in the singular ("1 accessory").
- A large collection (10,000 records): the count and the list come from the records the page already has, so the page opens within the action budget (≤1s).
- Disposed records with no value, and records of a database that has none at all: neither counted nor listed; nothing is shown.
- A record whose estimated value is removed (cleared) from its form: it joins the count and the list as soon as it is saved. One whose value is changed to $0 leaves them.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A current (not disposed) firearm or accessory MUST count as having **no estimated value** only when its estimated replacement value is unset. A value of $0 is a deliberate value (User Story 2).
- **FR-002**: Whenever at least one current record has no estimated value and the coverage overview shows its bar, the overview MUST say, in a muted line under the bar and its legend, how many current firearms and how many current accessories have no estimated value and that the totals leave them out (FR-001; User Story 1, scenario 1). The line uses the neutral style, never the warning style, and names only the kinds that have any, in the singular for one. When no current record has a positive value, the overview's existing note to set values takes the bar's place (User Story 1, scenario 5). Nothing is added outside the Insurance page.
  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): a second muted line follows it, saying how many current values were not updated within the value period (023 FR-017)._
- **FR-003**: The Insurance page MUST list each current record with no estimated value, by name and serial number, with how many there are, each linking to its record, in a section of its own headed "No estimated value". The "Not covered" section MUST hold only the uninsured records, and is shown only when there are any. (The page already has this list, under "Not covered"; it moves.)
- **FR-004**: A record with no estimated value, or valued at $0, MUST NOT be flagged uninsured or under-insured, and MUST add nothing to the collection's total, to the firearms or accessories subtotal, or to the blanket policy's total. This settles 001's edge case on a value of zero or unset and qualifies 001 FR-024: an unscheduled record with no estimated value is not treated as uninsured when no blanket policy is in force; it is counted and listed as having no value instead.
- **FR-005**: Disposed firearms and accessories MUST be neither counted nor listed as having no estimated value, as they are left out of the value summary (001 FR-025).
- **FR-006**: The count and the list MUST reflect every change to the collection (adding, editing, disposing of, restoring, deleting or importing records) as soon as it is saved, without the user asking, as the totals do (001 FR-015).
- **FR-007**: A record with no estimated value MUST still say so on its own record ("Add an estimated value to check coverage.") and in the Collection and Accessories lists and on a policy card ("No value set"), as it does today. A record valued at $0 MUST instead say "Valued at $0" in those lists and on a policy card, and "Valued at $0, so there's nothing to check coverage against." on its record; it is still not flagged uninsured or under-insured (FR-004).
- **FR-008**: The uninsured and under-insured warnings, the coverage bar and its legend, the Collection page's attention banner and the totals MUST be unchanged for valued records, except for what FR-002 adds.
  _Amended by [spec 039](../039-niter-colors/spec.md): the Collection page's coverage summary replaces the attention banner, counts accessories too, and keeps what the banner said about policies (039 FR-003, FR-004, FR-010)._
- **FR-009**: Any new or changed text or control MUST be readable by assistive technology: the count is read with its kind ("2 firearms and 1 accessory"), not as a bare number, the new section is a labeled region named by its heading, and a link names the record it opens.

### What this leaves out

- No new field: when a value was last updated or last physically verified is #243 and #244; sorting the collection by value is #45.
- No change to how coverage is computed or warned about for valued records, to the policies, or to the import and export of values.
- No estimate or suggestion of a missing value.

### Key Entities

- **Record with no estimated value**: a current firearm or accessory whose estimated replacement value is unset (FR-001). It has no new attribute; it is derived from the estimated value the record already has. A record valued at $0 is not one.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a collection where every valued record is covered and at least one current record has no value, the Insurance page never shows its coverage bar without saying how many records have no estimated value.
- **SC-002**: The count beside the totals and the list always agree with each other and with the records' own pages, for any mix of firearms, accessories, policies and disposed records.
- **SC-003**: No existing uninsured or under-insured warning, total or subtotal changes for any collection.
- **SC-004**: At 10,000 records, opening the Insurance page stays within the ≤1s action budget.

## Assumptions

- "Current" means not disposed, as everywhere else in the value summary (001 FR-025).
- The existing per-record notices (the record's coverage detail, the lists' "No value set", the policy card's "No value set") already tell the collector about one record; this feature is about the collection as a whole.
- The Insurance page's existing "No estimated value" list already names the records and how many there are; it stays, in a section of its own (FR-003), and FR-002 adds the count under the coverage bar.
- A record valued at $0 is shown as valued wherever the app shows coverage today (the lists, a policy card, its record); its form and the spreadsheet already keep $0 apart from an unset value.

## Relationship to Earlier Features

This feature amends `specs/001-firearms-inventory/`:

- **Edge Cases**: "How does the system treat a firearm with an estimated replacement value of zero or unset when computing under/uninsured warnings?" is settled by FR-001 and FR-004: neither is warned about, and only an unset value is counted and listed as having no estimated value.
- **FR-024**: a record with no estimated value or valued at $0 is not treated as uninsured or under-insured, including an unscheduled one when no blanket policy is in force (FR-004).
- **FR-015**: the value summary also says how many current records have no estimated value (FR-002).

It applies to accessories as 006 FR-008 and FR-009 do.

## Source Request

GitHub issue #57, "Show which firearms and accessories have no estimated value" (labels `enhancement`, `needs spec`; milestone 0.2.0), reproduced verbatim below. Its recorded decision is the owner's, on the review in #56 (feature 006), quoted in its Background: "For unvalued records, it's likely correct to not list them as uninsured, but the user will need to know that there are records without a value. This is outside the scope of feature 006 but will need addressing somehow."

> ## Problem
>
> A firearm or accessory with no estimated replacement value (or a value of $0) is invisible to the insurance checks:
>
> - It's not listed as uninsured in the value summary, and its own page shows no warning, even when no blanket policy is in force.
> - It adds nothing to the blanket total, so it can't make the blanket policy look under-insured.
> - It adds nothing to the collection's total value.
>
> Not flagging it as uninsured is probably right, since there's no value to compare coverage against. But the collector then has no way to tell that the totals and warnings are incomplete. A collection where half the items have no value can show "fully insured" with a total that's far too low.
>
> ## Background
>
> Carried over from the review in #56 (feature 006), the one item left open there:
>
> > **Unvalued records:** the value summary's "Uninsured" list no longer includes a record with no estimated value. Before, an unvalued firearm was listed there at $0, though its own record showed no warning. This matches 001's edge case ("no value set is not itself a warning condition"), but strictly contradicts 001 FR-024 ("uninsured when no blanket policy"). See `src-tauri/src/services/valuation.rs`.
>
> The owner's decision on it:
>
> > For unvalued records, it's likely correct to not list them as uninsured, but the user will need to know that there are records without a value. This is outside the scope of feature 006 but will need addressing somehow.
>
> Relevant places:
>
> - `src-tauri/src/services/valuation.rs`: the `value > 0` check that leaves an unvalued item out of the uninsured list.
> - 001 spec: FR-015 (value summary), FR-016 (per-item warning), FR-024 (uninsured when no blanket policy), and the still-open edge case "How does the system treat a firearm with an estimated replacement value of zero or unset when computing under/uninsured warnings?"
>
> ## Questions for the spec
>
> - Where the collector learns about unvalued items: the value summary (a count and a list, as "Uninsured" has), the insurance page, the item's own page, the collection and Accessories lists, or several of these.
> - Whether it's a warning (same weight as uninsured) or a quieter notice that the totals are incomplete.
> - Whether an explicit $0 counts as "no value" or as a deliberate value, such as an accessory whose value is included in the firearm it came with.
> - Whether disposed items are left out, as they are from the summary today.
> - Settle 001's open edge case and reconcile FR-024's wording with whatever is decided.
>
> ## Acceptance
>
> - The collector can see, from the value summary or insurance page, that some current firearms or accessories have no estimated value, how many, and which ones.
> - 001 FR-024 and the edge case agree with the behavior, with an "Amended by" pointer.
> - Tests against real persistence, a seed record without a value in `examples/human_seed.rs` if one isn't there already, and before/after screenshots for any changed screen.
