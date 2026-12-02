# Feature Specification: Unscheduled Coverage: Limit per Firearm or Accessory, and Unattached Accessories

**Feature Branch**: `fm/hoplodex-261-blanket-item-limit`

**Created**: 2026-11-30

**Status**: Final

**Input**: User description: GitHub issue #261, "Blanket policies: account for the per-item unscheduled limit when computing under-insured". An insurer's blanket (unscheduled) coverage typically pays no more than a set amount for each unscheduled firearm or accessory, which HoploDex doesn't account for. The policy may also not cover unattached accessories, so the policy record needs to say whether it does. The request is reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-11-30

- Q: Are a firearm and the accessories mounted on it counted separately or together under the limit per record? → A: It can differ between policies, so each policy records it, as **Separate** or **Together** (FR-004).
- Q: How much of the unscheduled limit does a record over the limit per record use? → A: Only the limit per record (FR-005).
- Q: What limits apply to a scheduled record? → A: Only its own scheduled amount. There is no limit on all scheduled records together, and neither unscheduled limit applies to it (FR-003).
- Q: What is a record over the limit per record called? → A: The existing "Under-insured" warning, with the reason on the record (FR-003, FR-012).
- Q: How does the unscheduled policy's card show the records over the limit per record? → A: One warning line that opens into the full list (FR-011).
- Q: What is an unattached accessory? → A: One that is not mounted on a firearm, directly or through other accessories (FR-007).
- Q: What does an accessory the unscheduled coverage doesn't cover show? → A: "Uninsured": counted in the uninsured total and listed under "Not covered" with the reason (FR-006).
- Q: Does an unscheduled policy cover unattached accessories by default? → A: No, for every policy, existing ones included on upgrade. Saving an unscheduled policy requires the choice, with nothing preselected (FR-002, FR-017).
- Q: What does import do with a blank unattached-accessories cell on the row of a policy with unscheduled coverage? → A: It is a row error (FR-016).
- Q: How is the new limit worded? → A: The field is "Limit per firearm or accessory", and the choice "How a firearm and its mounted accessories count" is answered "Separate" or "Together" (FR-014).
- Q: How does the form show the new fields without controls appearing as a number is typed? → A: A checkbox, "This policy has unscheduled coverage", opens the whole section at once (FR-013).
- Q: Is a limit per firearm or accessory greater than the unscheduled coverage limit accepted? → A: No, it is refused as a likely mistake; equal is accepted (FR-001).
- Q: May the limit per firearm or accessory be left blank? → A: No. A policy with unscheduled coverage requires it, on the form and on import, with no exception for policies thought to set none: a policy with no limit on each unscheduled firearm is very unlikely. Skipping an important field must never leave the user with a false impression of coverage (FR-001, FR-018). 0 is accepted, as the unscheduled coverage limit accepts it, and means what it says: $0 for each.
- Q: Is the policy table's `blanket_coverage_limit` column renamed too, while no released version writes a policy table? → A: Yes, to `unscheduled_coverage_limit` (FR-016).
- Q: What does the application call this coverage? → A: **Unscheduled** coverage, not "blanket", which says less; the application tracks two kinds, scheduled and unscheduled (FR-019).

## User Scenarios & Testing *(mandatory)*

In this spec a **record** is one firearm or one accessory; the application says "firearm" and "accessory" (006). **Unscheduled coverage** is what earlier specs and the code call blanket coverage: a policy's limit shared by every record not scheduled individually; an **unscheduled policy** is a policy that has it. The **limit per record** is the most such a policy pays for each unscheduled record; the application labels it "Limit per firearm or accessory". An accessory is **unattached** as FR-007 defines it.

### User Story 1 - See What the Limit per Record Leaves Uncovered (Priority: P1)

A collector's homeowners policy covers $15,000 of unscheduled firearms and accessories, but pays no more than $2,500 for each one. They record the $2,500 on the policy. A $4,000 rifle, which HoploDex showed as covered because the total stayed under $15,000, is now flagged under-insured by $1,500, so they can schedule it.

**Why this priority**: It is what the issue asks for. Without it HoploDex reports a record as covered when the insurer would pay only part of its value.

**Independent Test**: With an unscheduled policy that has a limit per record and unscheduled records over it, at it and under it, check every record's warning, the Insurance page's totals, and the policy card, with each of Separate and Together.

**Acceptance Scenarios**:

1. **Given** an unscheduled policy with a $15,000 limit and a $2,500 limit per record and unscheduled records worth $9,000 in total, one of them $4,000, **When** the user views the collection and the Insurance page, **Then** the $4,000 record is under-insured by $1,500 and every other unscheduled record is covered.
2. **Given** the same policy, **When** a record is worth exactly $2,500, **Then** it is not flagged; **and When** it is worth $2,501, **Then** it is under-insured by $1; **and When** it is worth less than $2,500, **Then** it is not flagged.
3. **Given** a record over the limit per record, **When** the user schedules it on a policy for its full value, **Then** it is covered, it no longer counts toward the unscheduled policy, and neither unscheduled limit applies to it.
4. **Given** a limit per record that no record or group is over, **When** the user views anything, **Then** the limit per record changes no warning and no total.
5. **Given** an unscheduled policy that is not in force (expired or not yet started), **When** the user views coverage, **Then** its limits have no effect.
6. **Given** a $2,500 limit per record, an unscheduled $2,200 firearm and an unscheduled $1,000 optic mounted on it, **When** the policy says **Separate**, **Then** both are covered; **and When** it says **Together**, **Then** both are under-insured and the pair is $700 short, counted once.
7. **Given** a $10,000 unscheduled limit, a $2,500 limit per record and unscheduled records worth $8,000, $2,100, $1,900 and $1,000, **When** the user views coverage, **Then** the unscheduled policy counts $7,500 of $10,000, only the $8,000 record is under-insured, and $5,500 is shown as short.
8. **Given** records over the limit per record, **When** the user views the unscheduled policy's card, **Then** one warning line gives how many and the total short, and activating it shows each with its value, the amount short and a link.
9. **Given** a database upgraded with unscheduled coverage in force and no limit per record recorded, **When** the user views a record it covers whose total is within the limit, **Then** it shows "Limit not recorded", not "Covered", and the Insurance page says the limit isn't recorded; **and When** they enter the limit, **Then** each record shows its true coverage.

---

### User Story 2 - Say Whether Unscheduled Coverage Includes Unattached Accessories (Priority: P2)

The collector's insurer covers a scope while it is on a rifle, but not the spare optics in the safe. Their unscheduled policy doesn't cover unattached accessories, which is what HoploDex assumes until told otherwise, so it shows those spares as uninsured, while the mounted scope stays covered. A collector whose insurer does cover spares chooses that on the policy.

**Why this priority**: It is the issue's addendum, and it stands on its own: it changes which records the unscheduled coverage covers, with or without a limit per record.

**Independent Test**: With each choice, check mounted, nested and unmounted accessories and mounted firearms, then mount and unmount one and check again.

**Acceptance Scenarios**:

1. **Given** an unscheduled policy in force that doesn't cover unattached accessories, **When** the user views an unscheduled, unattached accessory with a value, **Then** it is uninsured, and its value is not in the unscheduled policy's total.
2. **Given** the same policy, **When** the accessory is mounted on a firearm, directly or through another accessory, **Then** it is covered by the unscheduled policy and counts toward its limits; **and When** it is unmounted, **Then** it is uninsured again.
3. **Given** the same policy and a spare upper receiver that is not mounted, with a red dot mounted on it, **Then** both are uninsured.
4. **Given** the same policy, **When** an unattached accessory is scheduled on a policy, **Then** its coverage is its schedule's, as for any scheduled record.
5. **Given** the same policy, **Then** every unscheduled firearm is covered by it whether or not it is mounted on another record: the choice is about accessory records only.
6. **Given** an unscheduled policy that covers unattached accessories, **Then** they are covered by it.
7. **Given** a new policy with the unscheduled coverage box ticked, **When** the user saves it without choosing whether unattached accessories are covered, or without a limit per firearm or accessory, **Then** the form refuses it with an error at that field; nothing is preselected or filled in.

---

### User Story 3 - The New Policy Details Through the Spreadsheet (Priority: P3)

The collector moves their collection to a new database through an export. Each policy arrives with its limit per record, how mounted accessories count toward it, and whether it covers unattached accessories.

**Why this priority**: 016's export is a complete copy of the policies; fields it left out would silently change coverage after a move.

**Independent Test**: Export policies with and without a limit per record and with each choice, import into an empty database in both formats, and compare; import rows with bad and blank values.

**Acceptance Scenarios**:

1. **Given** policies with each combination of the new fields, **When** the user exports and imports into an empty database (workbook or CSV), **Then** every policy has the same limit per record and the same choices.
2. **Given** the row of a policy with unscheduled coverage in which the limit per record, the mounted-accessories cell or the unattached-accessories cell is blank, or its column absent, **When** it is imported, **Then** it is a row error saying what to enter.
3. **Given** a row whose limit per record is 0, **When** it is imported, **Then** the policy's limit per record is $0.
4. **Given** a policy row with a limit per record that is not whole dollars, **or** a choice that is neither TRUE nor FALSE, **When** it is imported, **Then** the row is a row error naming the column and the reason, and no policy is created from it.
5. **Given** the blank import spreadsheet, **When** the user opens it, **Then** its policy table has the new columns, each with a header note.

### Edge Cases

- **Both unscheduled limits exceeded**: an amount is never counted as missing twice (FR-005).
- **A limit per record of $0**: accepted, as an unscheduled coverage limit of $0 is. The policy pays nothing for any one record, so every record it covers with a value above $0 is under-insured by its value, or by its group's combined value once.
- **Exporting a policy whose limit per record isn't recorded**: its limit and mounted-accessories cells are blank, so importing that row is a row error until they are filled, and the records naming the policy fail with it (016 FR-012). Recording them on the policy first avoids it.
- **A record with no value or valued at $0**: never flagged and adds nothing (020 FR-004), in a group too.
- **A disposed record**: left out (001 FR-025).
- **A scheduled firearm with unscheduled accessories mounted**: the accessories are attached, and the unscheduled policy covers them, each counted separately; the firearm's schedule covers only its own record.
- **A scheduled accessory on an unscheduled firearm, under Together**: it is not part of the group.
- **A suppressor or other firearm mounted on a firearm, under Together**: it is not combined with its host; it heads a group with the accessories mounted on it.
- **Mounting, unmounting or moving an accessory**: groups and coverage follow at once.
- **Unscheduled coverage removed from a policy**: the policy is schedule-only, and keeps no limit per record and neither choice (FR-002).
- **A renewal**: each policy has its own fields; only the unscheduled policy in force applies.
- **Deleting the unscheduled policy in force**: the deletion dialog's count of records that lose unscheduled coverage counts only the records the policy covers.

## Requirements *(mandatory)*

### Functional Requirements

**Recording**

- **FR-001**: A policy with unscheduled coverage MUST record a limit per record. It is required on the form and on import; blank is refused. It follows the app's rules for a coverage limit: whole dollars, **0 or more**, at most the app's amount maximum. 0 has no special meaning: it is a limit of $0. A limit per record greater than the unscheduled coverage limit MUST be refused with a field error; an equal one is accepted.
- **FR-002**: A policy with unscheduled coverage MUST record whether a firearm and its mounted accessories count toward the limit per record Separately or Together, and whether it covers unattached accessories. Saving MUST require both choices, with nothing preselected where none is recorded. A policy with no unscheduled coverage records no unscheduled limit, no limit per record and neither choice (a value for one is refused).

**Coverage**

- **FR-003**: Only unscheduled records are under the unscheduled policy's limits. A scheduled record is limited only by its own scheduled amount, and there is no limit on scheduled records together. Under the unscheduled policy in force, an unscheduled record it covers whose estimated value is greater than the limit per record MUST be flagged under-insured, short by the difference (as FR-004 modifies for Together). A value equal to the limit is not over it.
  _Amended by [spec 029](../029-storage-locations/spec.md): each unscheduled policy limits only the records at the locations it applies at (029 FR-009, FR-010)._
- **FR-004**: Under **Separate**, the limit per record applies to each covered record on its own. Under **Together**, it applies to each **group**: an unscheduled firearm with every covered, unscheduled accessory whose nearest firearm up its chain of mounts is that one. A mounted firearm is not part of its host's group. Every other covered accessory (unattached, or whose nearest firearm is scheduled) counts on its own. A group is over the limit when its combined value is; every record in it with a value is then under-insured, and the group's shortfall is counted once.
- **FR-005**: The unscheduled limit MUST be compared with the **counted total**: the sum, over each covered record or group, of its value capped at the limit per record. When the counted total is over the unscheduled limit, every covered record with a value is under-insured, as today (001 FR-017). The amount the unscheduled policy leaves missing is the covered records' total value, less the smaller of the unscheduled limit and the counted total.
  _Amended by [spec 029](../029-storage-locations/spec.md): the counted total is per policy, over its own records (029 FR-010)._
- **FR-006**: When the unscheduled policy in force doesn't cover unattached accessories, an unscheduled, unattached accessory with a value MUST be uninsured, listed under "Not covered" with the reason, and left out of the unscheduled policy's totals and counts.
- **FR-007**: An accessory is **attached** when it is mounted on a firearm, directly or through other accessories, however that firearm is insured; otherwise it is **unattached**. An accessory mounted on an accessory that is on no firearm is unattached.
- **FR-008**: Coverage MUST be worked out from the collection as it stands, with nothing stored per record (001 FR-036), and MUST reflect every change, mounting and unmounting included, as soon as it is saved.

**Showing it**

- **FR-009**: The Insurance page's coverage overview MUST count a record over the limit per record as under-insured, and its "short" figure MUST be the amount the unscheduled coverage leaves missing (FR-005) plus the scheduled shortfalls, as today.
- **FR-010**: The unscheduled policy's card MUST show its limit per record, how mounted accessories count toward it, that it doesn't cover unattached accessories when it doesn't, and the counted total against the unscheduled limit.
- **FR-011**: When records are over the limit per record, the card MUST show one warning line giving how many firearms and accessories are over and the total short. It MUST be a button with `aria-expanded`, closed at first, that opens the list of them with each value and amount short, linking to each record. Under Together a group over the limit is one row, naming the firearm and how many accessories it counts, with the combined value.
- **FR-012**: A record's coverage status, and the coverage dialog's explanation, MUST say why: over the limit per record (naming the policy, the limit and the amount short, and under Together the group), or not covered because the unscheduled policy doesn't cover unattached accessories. When a record is over the limit per record under a policy whose unscheduled limit is also exceeded, both reasons MUST be said.
- **FR-013**: The policy form MUST hold the unscheduled coverage fields in their own section, headed "Unscheduled coverage", behind a checkbox "This policy has unscheduled coverage", off on a new policy and on for a policy that has it. Ticking it opens the whole section at once, every control usable; typing a value MUST NOT make any control appear or change. All four fields are then required. Saving with the box off removes the unscheduled coverage and its settings. The form follows the app's patterns (labels, hints, field widths, required choices, changed-field markers, kept drafts).
- **FR-014**: The wording MUST be: the field "Limit per firearm or accessory"; the choice "How a firearm and its mounted accessories count", answered "Separate" or "Together"; and the choice "Accessories not mounted on a firearm", answered "Covered" or "Not covered".
- **FR-015**: New or changed text and controls MUST keep their labels, roles and keyboard operation; a warning never depends on color alone.

**Spreadsheet**

- **FR-016**: The policy table (016) MUST gain `limit_per_firearm_or_accessory`, `mounted_accessories_share_limit` (TRUE for Together, FALSE for Separate) and `covers_unattached_accessories` after 016's coverage limit column, which MUST be renamed from `blanket_coverage_limit` to `unscheduled_coverage_limit`, in export, import and the blank spreadsheet. Rows are held to the form's rules (016 FR-008): on a row with unscheduled coverage, a blank or absent cell in any of the three is a row error.

**Wording**

- **FR-019**: Everywhere the application shows text (screens, dialogs, hints, warnings, error messages and the spreadsheet's header notes), it MUST say "unscheduled coverage" where it said "blanket", so that it speaks of scheduled and unscheduled coverage. Names the user typed (a policy's name) are unchanged; the one spreadsheet column that said "blanket" is renamed (FR-016).

**Storage and upgrade**

- **FR-017**: The fields MUST be added by a new upgrade step. It gives every existing policy with unscheduled coverage the choice "unattached accessories not covered", and **no recorded** limit per record and Separate or Together choice: there is no amount, 0 included, until the user enters one.
- **FR-018**: While the unscheduled coverage in force has no recorded limit per record (only after an upgrade), the application MUST NOT say any record is covered by it:
  - A record it would otherwise report as covered shows the warning **"Limit not recorded"** instead, in the lists, on its page and in the coverage dialog, with the reason, and counts as needing attention wherever warnings are counted.
  - A record under it that is under-insured because the covered total is over the unscheduled coverage limit, or uninsured because it is an unattached accessory, says so as usual; both are true whatever the limit per record is.
  - The Insurance page's overview shows those records' value in its own "Limit not recorded" segment, never in "Covered".
  - The policy's card says "The limit per firearm or accessory isn't recorded, so coverage can't be confirmed. Edit the policy to enter it.", in place of any "to spare" figure. The card says the same for such a policy when it is not in force.
  - The policy form shows the field empty and the Separate or Together choice unselected, and requires both on the next save.

**What upgrading changes** (FR-017). It changes something only while an unscheduled policy is in force:

- Every current, unscheduled, unattached accessory with a value above $0 becomes **uninsured**, from covered or under-insured.
- Its value leaves the unscheduled policy's total, and it leaves the policy card's accessory count and the deletion dialog's count of records losing unscheduled coverage.
- Because the unscheduled total drops, a policy that was over its limit may now be within it, and its other records then change from under-insured to covered.
- On the Insurance page the covered or under-insured amounts shrink, the uninsured amount grows, the under-insured "short" figure may shrink, and "Not covered" lists those accessories. The Accessories page's badges and the warning counts follow.
- The collection, firearm and accessory value totals don't change. Neither do scheduled records, records with no value or valued at $0, or anything when no unscheduled policy is in force.
- Every record the unscheduled coverage in force would have reported as covered shows "Limit not recorded" until the policy's limit per record is entered (FR-018).
- Choosing "Covered" on the policy, and entering its limit per record, shows the earlier results for every record not over that limit.

### Key Entities

- **Insurance policy** (001 FR-027): gains, with unscheduled coverage only, the **limit per record**, **Separate or Together** (both unrecorded only on a policy from before the upgrade) and **covers unattached accessories** (yes or no).
- **Attached accessory** and **group**: derived from the mounts (006), not stored.

## Success Criteria *(mandatory)*

- **SC-001**: For any collection, every record the unscheduled policy in force would not pay in full, because of the limit per record or the accessory choice, is flagged and listed with the reason.
- **SC-002**: The amount shown as missing never counts a dollar twice, and where no record or group is over the limit per record and unattached accessories are covered, every warning and total equals what it was before this feature.
- **SC-003**: With 10,000 firearms and 10,000 accessories, mounted and not, listing, searching and the Insurance page stay within their budgets (search 500 ms, actions 1 s).
- **SC-004**: An export imported into an empty database reproduces every new field of every policy whose limit per record is recorded, in both formats.
- **SC-005**: No screen reports a record as covered by unscheduled coverage whose limit per record is not recorded.

## Assumptions

- One limit per record applies to every kind of record; separate limits by kind or category are not recorded.
- Sub-limits by cause of loss (theft only, for example), deductibles and replacement-cost terms are not modeled.
- No released version writes a policy table (016 is first released with this feature's release), so no released spreadsheet lacks the new columns.

## Relationship to Other Features

Amends 001 FR-017, FR-027 and FR-036 (blanket coverage), 006 FR-009 (which accessories the unscheduled total includes), 016's policy table and 024's policy card.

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
