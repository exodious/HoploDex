# Feature Specification: Blanket Limit per Record, and Unattached Accessories

**Feature Branch**: `fm/hoplodex-261-blanket-item-limit`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: GitHub issue #261, "Blanket policies: account for the per-item unscheduled limit when computing under-insured". A blanket policy typically pays no more than a set amount for each unscheduled firearm or accessory, which HoploDex doesn't account for. The policy may also not cover unattached accessories, so the policy record needs to say whether it does. The request is reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-11-30

Text marked _(open: Dn)_ still waits for an answer and shows the recommended one.

- Q: Are a firearm and the accessories mounted on it counted separately or together under the limit per record? → A: It can differ between policies, so each policy records it, as **Separate** or **Together** (FR-004).
- Q: How much of the blanket limit does a record over the limit per record use? → A: Only the limit per record (FR-005).
- Q: What limits apply to a scheduled record? → A: Only its own scheduled amount. There is no limit on all scheduled records together, and neither blanket limit applies to it (FR-003).
- Q: What is a record over the limit per record called? → A: The existing "Under-insured" warning, with the reason on the record (FR-003, FR-012).
- Q: How does the blanket policy's card show the records over the limit per record? → A: One warning line that opens into the full list (FR-011).
- Q: What is an unattached accessory? → A: One that is not mounted on a firearm, directly or through other accessories (FR-007).
- Q: What does an accessory the blanket doesn't cover show? → A: "Uninsured": counted in the uninsured total and listed under "Not covered" with the reason (FR-006).
- Q: Does a blanket policy cover unattached accessories by default? → A: No, for every policy, existing ones included on upgrade. Saving a blanket policy requires the choice, with nothing preselected (FR-002, FR-017).
- Q: What does import do with a blank unattached-accessories cell on a blanket policy's row? → A: It is a row error (FR-016).

## User Scenarios & Testing *(mandatory)*

In this spec a **record** is one firearm or one accessory; the application says "firearm" and "accessory" (006). The **limit per record** is the most a blanket policy pays for each unscheduled record; the policy form labels it "Limit per firearm or accessory". An accessory is **unattached** as FR-007 defines it.

### User Story 1 - See What the Limit per Record Leaves Uncovered (Priority: P1)

A collector's homeowners blanket covers $15,000 of unscheduled firearms and accessories, but pays no more than $2,500 for each one. They record the $2,500 on the policy. A $4,000 rifle, which HoploDex showed as covered because the total stayed under $15,000, is now flagged under-insured by $1,500, so they can schedule it.

**Why this priority**: It is what the issue asks for. Without it HoploDex reports a record as covered when the insurer would pay only part of its value.

**Independent Test**: With a blanket policy that has a limit per record and unscheduled records over it, at it and under it, check every record's warning, the Insurance page's totals, and the policy card, with each of Separate and Together.

**Acceptance Scenarios**:

1. **Given** a blanket policy with a $15,000 limit and a $2,500 limit per record and unscheduled records worth $9,000 in total, one of them $4,000, **When** the user views the collection and the Insurance page, **Then** the $4,000 record is under-insured by $1,500 and every other unscheduled record is covered.
2. **Given** the same policy, **When** a record is worth exactly $2,500, **Then** it is not flagged; **and When** it is worth $2,501, **Then** it is under-insured by $1; **and When** it is worth less than $2,500, **Then** it is not flagged.
3. **Given** a record over the limit per record, **When** the user schedules it on a policy for its full value, **Then** it is covered, it no longer counts toward the blanket policy, and neither of the blanket policy's limits applies to it.
4. **Given** a blanket policy with no limit per record, **When** the user views anything, **Then** the limit per record changes no warning and no total.
5. **Given** a blanket policy that is not in force (expired or not yet started), **When** the user views coverage, **Then** its limits have no effect.
6. **Given** a $2,500 limit per record, an unscheduled $2,200 firearm and an unscheduled $1,000 optic mounted on it, **When** the policy says **Separate**, **Then** both are covered; **and When** it says **Together**, **Then** both are under-insured and the pair is $700 short, counted once.
7. **Given** a $10,000 blanket limit, a $2,500 limit per record and unscheduled records worth $8,000, $2,100, $1,900 and $1,000, **When** the user views coverage, **Then** the blanket policy counts $7,500 of $10,000, only the $8,000 record is under-insured, and $5,500 is shown as short.
8. **Given** records over the limit per record, **When** the user views the blanket policy's card, **Then** one warning line gives how many and the total short, and activating it shows each with its value, the amount short and a link.

---

### User Story 2 - Say Whether the Blanket Covers Unattached Accessories (Priority: P2)

The collector's insurer covers a scope while it is on a rifle, but not the spare optics in the safe. Their blanket policy doesn't cover unattached accessories, which is what HoploDex assumes until told otherwise, so it shows those spares as uninsured, while the mounted scope stays covered. A collector whose insurer does cover spares chooses that on the policy.

**Why this priority**: It is the issue's addendum, and it stands on its own: it changes which records the blanket covers, with or without a limit per record.

**Independent Test**: With each choice, check mounted, nested and unmounted accessories and mounted firearms, then mount and unmount one and check again.

**Acceptance Scenarios**:

1. **Given** a blanket policy in force that doesn't cover unattached accessories, **When** the user views an unscheduled, unattached accessory with a value, **Then** it is uninsured, and its value is not in the blanket policy's total.
2. **Given** the same policy, **When** the accessory is mounted on a firearm, directly or through another accessory, **Then** it is covered by the blanket policy and counts toward its limits; **and When** it is unmounted, **Then** it is uninsured again.
3. **Given** the same policy and a spare upper receiver that is not mounted, with a red dot mounted on it, **Then** both are uninsured.
4. **Given** the same policy, **When** an unattached accessory is scheduled on a policy, **Then** its coverage is its schedule's, as for any scheduled record.
5. **Given** the same policy, **Then** every unscheduled firearm is covered by it whether or not it is mounted on another record: the choice is about accessory records only.
6. **Given** a blanket policy that covers unattached accessories, **Then** they are covered by it.
7. **Given** a new blanket policy, **When** the user saves it without choosing whether unattached accessories are covered, **Then** the form refuses it with an error at that choice; nothing is preselected.

---

### User Story 3 - The New Policy Details Through the Spreadsheet (Priority: P3)

The collector moves their collection to a new database through an export. Each policy arrives with its limit per record, how mounted accessories count toward it, and whether it covers unattached accessories.

**Why this priority**: 016's export is a complete copy of the policies; fields it left out would silently change coverage after a move.

**Independent Test**: Export policies with and without a limit per record and with each choice, import into an empty database in both formats, and compare; import rows with bad and blank values.

**Acceptance Scenarios**:

1. **Given** policies with each combination of the new fields, **When** the user exports and imports into an empty database (workbook or CSV), **Then** every policy has the same limit per record and the same choices.
2. **Given** a blanket policy's row whose unattached-accessories cell is blank or whose column is absent, **When** it is imported, **Then** it is a row error asking for TRUE or FALSE; **and Given** a row with a limit per record and a blank mounted-accessories cell, **Then** the same.
3. **Given** a row with a blank or absent limit per record, **When** it is imported, **Then** the policy has none.
4. **Given** a policy row with a limit per record that is not whole dollars, **or** a choice that is neither TRUE nor FALSE, **When** it is imported, **Then** the row is a row error naming the column and the reason, and no policy is created from it.
5. **Given** the blank import spreadsheet, **When** the user opens it, **Then** its policy table has the new columns, each with a header note.

### Edge Cases

- **Both blanket limits exceeded**: an amount is never counted as missing twice (FR-005).
- **A record with no value or valued at $0**: never flagged and adds nothing (020 FR-004), in a group too.
- **A disposed record**: left out (001 FR-025).
- **A scheduled firearm with unscheduled accessories mounted**: the accessories are attached, and the blanket policy covers them, each counted separately; the firearm's schedule covers only its own record.
- **A scheduled accessory on an unscheduled firearm, under Together**: it is not part of the group.
- **A suppressor or other firearm mounted on a firearm, under Together**: it is not combined with its host; it heads a group with the accessories mounted on it.
- **Mounting, unmounting or moving an accessory**: groups and coverage follow at once.
- **A blanket limit removed from a policy**: the policy is schedule-only, and keeps no limit per record and neither choice (FR-002).
- **A renewal**: each policy has its own fields; only the blanket policy in force applies.
- **Deleting the blanket policy in force**: the deletion dialog's count of records that lose blanket coverage counts only the records the policy covers.

## Requirements *(mandatory)*

### Functional Requirements

**Recording**

- **FR-001**: A blanket policy MUST have an optional limit per record, in whole dollars, zero or more and at most the app's amount maximum; blank means none. A limit per record greater than the blanket limit MUST be refused with a field error. _(open: D9)_
- **FR-002**: A blanket policy MUST record whether it covers unattached accessories and, when it has a limit per record, whether a firearm and its mounted accessories count toward it Separately or Together. Saving MUST require each choice that applies, with nothing preselected where none is recorded. A policy with no blanket limit records no limit per record and neither choice; a policy with no limit per record records no Separate or Together choice.

**Coverage**

- **FR-003**: Only unscheduled records are under the blanket policy's limits. A scheduled record is limited only by its own scheduled amount, and there is no limit on scheduled records together. Under the blanket policy in force, an unscheduled record it covers whose estimated value is greater than the limit per record MUST be flagged under-insured, short by the difference (as FR-004 modifies for Together). A value equal to the limit is not over it.
- **FR-004**: Under **Separate**, the limit per record applies to each covered record on its own. Under **Together**, it applies to each **group**: an unscheduled firearm with every covered, unscheduled accessory whose nearest firearm up its chain of mounts is that one. A mounted firearm is not part of its host's group. Every other covered accessory (unattached, or whose nearest firearm is scheduled) counts on its own. A group is over the limit when its combined value is; every record in it with a value is then under-insured, and the group's shortfall is counted once.
- **FR-005**: The blanket limit MUST be compared with the **counted total**: the sum, over each covered record or group, of its value capped at the limit per record. When the counted total is over the blanket limit, every covered record with a value is under-insured, as today (001 FR-017). The amount the blanket policy leaves missing is the covered records' total value, less the smaller of the blanket limit and the counted total.
- **FR-006**: When the blanket policy in force doesn't cover unattached accessories, an unscheduled, unattached accessory with a value MUST be uninsured, listed under "Not covered" with the reason, and left out of the blanket policy's totals and counts.
- **FR-007**: An accessory is **attached** when it is mounted on a firearm, directly or through other accessories, however that firearm is insured; otherwise it is **unattached**. An accessory mounted on an accessory that is on no firearm is unattached.
- **FR-008**: Coverage MUST be worked out from the collection as it stands, with nothing stored per record (001 FR-036), and MUST reflect every change, mounting and unmounting included, as soon as it is saved.

**Showing it**

- **FR-009**: The Insurance page's coverage overview MUST count a record over the limit per record as under-insured, and its "short" figure MUST be the blanket amount missing (FR-005) plus the scheduled shortfalls, as today.
- **FR-010**: The blanket policy's card MUST show its limit per record, how mounted accessories count toward it, that it doesn't cover unattached accessories when it doesn't, and the counted total against the blanket limit.
- **FR-011**: When records are over the limit per record, the card MUST show one warning line giving how many firearms and accessories are over and the total short. It MUST be a button with `aria-expanded`, closed at first, that opens the list of them with each value and amount short, linking to each record. Under Together a group over the limit is one row, naming the firearm and how many accessories it counts, with the combined value.
- **FR-012**: A record's coverage status, and the coverage dialog's explanation, MUST say why: over the limit per record (naming the policy, the limit and the amount short, and under Together the group), or not covered because the blanket policy doesn't cover unattached accessories. When a record is over the limit per record under a policy whose blanket limit is also exceeded, both reasons MUST be said.
- **FR-013**: The policy form MUST offer the new fields with the blanket coverage limit, following the app's form patterns (labels, hints, field widths, required choices, changed-field markers, kept drafts). _(open: D8, how the form shows them)_
- **FR-014**: The wording MUST be: the field "Limit per firearm or accessory"; the choice "How a firearm and its mounted accessories count", answered "Separate" or "Together"; and the choice "Accessories not mounted on a firearm", answered "Covered" or "Not covered". _(open: wording)_
- **FR-015**: New or changed text and controls MUST keep their labels, roles and keyboard operation; a warning never depends on color alone.

**Spreadsheet**

- **FR-016**: The policy table (016) MUST gain `blanket_limit_per_record`, `mounted_accessories_share_limit` (TRUE for Together, FALSE for Separate) and `covers_unattached_accessories` after `blanket_coverage_limit`, in export, import and the blank spreadsheet. Rows are held to the form's rules (016 FR-008), so a blank or absent choice that applies to the row is a row error.

**Storage**

- **FR-017**: The fields MUST be added by a new upgrade step. It gives every existing policy no limit per record, and every existing blanket policy the choice "unattached accessories not covered".

**What upgrading changes** (FR-017). It changes something only while a blanket policy is in force:

- Every current, unscheduled, unattached accessory with a value above $0 becomes **uninsured**, from covered or under-insured.
- Its value leaves the blanket policy's total, and it leaves the policy card's accessory count and the deletion dialog's count of records losing blanket coverage.
- Because the blanket total drops, a policy that was over its limit may now be within it, and its other records then change from under-insured to covered.
- On the Insurance page the covered or under-insured amounts shrink, the uninsured amount grows, the under-insured "short" figure may shrink, and "Not covered" lists those accessories. The Accessories page's badges and the warning counts follow.
- The collection, firearm and accessory value totals don't change. Neither do scheduled records, records with no value or valued at $0, or anything when no blanket policy is in force.
- Choosing "Covered" on the policy restores the earlier behavior.

### Key Entities

- **Insurance policy** (001 FR-027): gains, for a blanket policy only, an optional **limit per record**, **Separate or Together** (with a limit per record) and **covers unattached accessories** (yes or no).
- **Attached accessory** and **group**: derived from the mounts (006), not stored.

## Success Criteria *(mandatory)*

- **SC-001**: For any collection, every record the blanket policy in force would not pay in full, because of the limit per record or the accessory choice, is flagged and listed with the reason.
- **SC-002**: The amount shown as missing never counts a dollar twice, and with no limit per record and unattached accessories covered, every warning and total equals what it was before this feature. With them not covered, only the changes listed under FR-017 differ.
- **SC-003**: With 10,000 firearms and 10,000 accessories, mounted and not, listing, searching and the Insurance page stay within their budgets (search 500 ms, actions 1 s).
- **SC-004**: An export imported into an empty database reproduces every new field of every policy in both formats.

## Assumptions

- One limit per record applies to every kind of record; separate limits by kind or category are not recorded.
- Sub-limits by cause of loss (theft only, for example), deductibles and replacement-cost terms are not modeled.
- No released version writes a policy table (016 is first released with this feature's release), so no released spreadsheet lacks the new columns.

## Relationship to Other Features

Amends 001 FR-017, FR-027 and FR-036 (blanket coverage), 006 FR-009 (which accessories the blanket total includes), 016's policy table and 024's policy card.

## Source Request

This feature was filed as GitHub issue #261, "Blanket policies: account for the per-item unscheduled limit when computing under-insured".

**The issue, verbatim:**

> ## Request
>
> Blanket insurance policies typically have a maximum unscheduled limit for any one item, which HoploDex doesn't account for presently when computing under-insured.
>
> Addendum: the policy may or may not cover unattached accessories, so the policy record needs a way to indicate that.
>
> ## Today
>
> A blanket policy has one limit, and HoploDex calls it under-insured only when the total estimated value of the records it covers is over that limit (`services/valuation.rs`, `BlanketSummary.under_insured: total > limit`). A single item worth more than the policy's per-item maximum isn't flagged while the total stays under the overall limit.
>
> ## Not yet decided
>
> To be settled in the spec, not here.
