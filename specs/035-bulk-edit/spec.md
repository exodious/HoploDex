# Feature Specification: Bulk Edit the Selected Records

**Feature Branch**: `fm/hoplodex-362-bulk-edit`

**Created**: 2026-12-06

**Status**: Implemented. Every point is decided, and [Clarifications](#clarifications) records the owner's answers, including those to FR-011, FR-012 and FR-013.

**Input**: User description: GitHub issue #362, "Bulk edit the selected records from the selection bar". The request is reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-12-06

The owner was given twelve numbered choices, each with options, what it means in the app and a recommendation, and answered: "Bulk edit recommended plus: 1 include Type, Action, Barrel length, Capacity, Caliber, Cartridge (caliber should behave as on the edit screen where it is suggested from the cartridge), Make, Model". So every choice takes its recommendation, and choice 1 gains those eight fields. Serial number, nickname and the other identifiers stay out. Where the edit form's rules don't settle how a bulk edit behaves for the added fields, the points go back to the owner before they are built.

- Q: Which fields can a bulk edit set? (1) → A: The recommended six, Condition, Finish, How acquired, Acquired from, Date acquired and (accessories) Kind, plus Type, Action, Barrel length, Capacity, Caliber, Cartridge, Make and Model. Not Price paid, Notes, Estimated value, Origin, Registration, Insurance, Mounted on, Disposal, Serial number, Nickname, photos or documents (FR-003).
- Q: Notes? (2) → A: Not offered.
- Q: Estimated value? (3) → A: Not offered.
- Q: Accessories mounted on a selected firearm? (4) → A: "Never edited along with their host. Only the ticked rows change."
- Q: A mixed selection of firearms and accessories? (5) → A: "The backend command accepts records of both kinds. The dialog offers the fields that apply to at least one selected record. A field that applies to only one kind changes only those records, and the dialog says how many it leaves out." No page can build such a selection today (FR-005).
- Q: The shape of the dialog? (6) → A: "One 'Edit…' button, one dialog, several fields. Each field has a checkbox and starts unticked ('unchanged'); ticking it enables its control. One Apply, one Undo for the whole edit."
- Q: Storage location? (7) → A: "It stays on 'Move to location…'." Edit… has no Storage location field.
- Q: How is the edit confirmed? (8) → A: "The dialog is the confirmation. The primary button names what happens ('Apply to 2 records') and a line above it counts who changes and who is left out, as Move to location does. No second question; Undo follows."
- Q: Undo? (9) → A: "Yes, like Mark verified and Move to location," putting back the previous values of the fields the edit changed, in one step, until the user selects again or leaves the page.
- Q: A record the edit can't apply to? (10) → A: "Skip and report. The dialog counts the records that will change and those left out and why, and Apply changes the ones that can; the result line repeats the counts. If something unexpected fails while writing, nothing is changed at all and the bar says so."
- Q: Disposed records? (11) → A: "Left out and counted," as in the other bulk actions.
- Q: Speed of an edit of a searchable field? (16) → A: "2 recommended", given against a list where item 2 was this choice: keep as is. Measured at 10,000 firearms, the edit takes 0.4 to 0.6 s when only fields outside the search index are ticked (Condition, Date acquired), and about 1.8 s (Finish) to 2.6 s (Make) when a searchable one is ticked, because each record's search row is rewritten. It runs asynchronously with the Apply button showing it is working, with no new limit on the number of records (SC-004).
- Q: Clearing a value? (12) → A: "Allowed," by choosing "Not recorded" (blank for text), counted in the dialog, and restored by Undo.

## User Scenarios & Testing *(mandatory)*

In this spec a **record** is one firearm or one accessory. A bulk edit's **fields** are the ones FR-003 lists. A record is **left out** of an edit when FR-007 says so, and **unchanged** when it already holds every value the edit would set.

### User Story 1 - Set the Same Details on Many Records at Once (Priority: P1)

A collector bought nine firearms from one estate and wants each to say how, from whom and when it was acquired, and to grade them all "Good". They tick the rows, choose **Edit…**, tick the fields to change, give each its value and apply.

**Why this priority**: It is what the issue asks for: the selection bar's checkboxes used to edit many records without opening each one.

**Independent Test**: Select several firearms on the Collection page, set Condition, How acquired and Acquired from in the dialog, apply, and check each record's page, then Undo.

**Acceptance Scenarios**:

1. **Given** three firearms selected, **When** the user chooses **Edit…**, **Then** a dialog opens listing the fields, each unticked and showing nothing to change, with Apply unavailable.
2. **Given** the dialog, **When** the user ticks Condition and chooses "Good", **Then** its control is enabled, Apply names "Apply to 3 firearms", and a line says 3 selected firearms change.
3. **Given** Condition "Good" ticked, **When** the user applies, **Then** all three firearms have Condition "Good", every field the user left unticked is as it was, the selection is cleared and the bar says "Changed Condition on 3 records." with **Undo**.
4. **Given** the result, **When** the user chooses **Undo**, **Then** each firearm's Condition is what it was, and the bar says "Undone."
5. **Given** two accessories selected on the Accessories page, **When** the user ticks Kind and chooses "Magazine" and applies, **Then** both are Magazines.
6. **Given** a field ticked with "Not recorded" chosen, **When** the user applies, **Then** that field is cleared on every record that had a value, and the dialog said how many that would be.

---

### User Story 2 - Know What an Edit Will Do Before It Does It (Priority: P1)

The collector selects 14 records that include two disposed ones and one that already says "Good", and wants to see what the edit will touch before pressing Apply.

**Why this priority**: A bulk edit changes many records at once; the counts are its confirmation (constitution III), and the rest of the safety is Undo.

**Independent Test**: Select a mix of active, disposed and already-matching records, tick a field, and check the counts, the button and the result.

**Acceptance Scenarios**:

1. **Given** three records, one disposed, **When** the user ticks a field, **Then** the dialog says "2 of the 3 selected records change. Left out: 1 disposed." and Apply reads "Apply to 2 records".
2. **Given** a record that already holds the new value, **When** the user ticks that field, **Then** the dialog counts it as unchanged rather than changed, and the result line does too.
3. **Given** a ticked field that would clear a value on some records, **When** the dialog shows the counts, **Then** it says how many records have a value that will be cleared.
4. **Given** every selected record would be left out or unchanged, **When** the dialog shows the counts, **Then** Apply is unavailable and a line says why.
5. **Given** an edit applied, **When** something unexpected fails while it is written, **Then** no record is changed and the dialog says so.

---

### User Story 3 - Correct What a Group of Records Are (Priority: P2)

The collector imported a spreadsheet in which twelve rifles came in as "Other", with the wrong action, and a cartridge but no caliber. They select them and set Type, Action, Cartridge and Caliber together.

**Why this priority**: These fields describe what a firearm is rather than how it was acquired, and carry the form's rules about what a type uses and how a caliber follows a cartridge. They are the owner's addition, and they are what makes a bulk edit a repair tool for imported data.

**Independent Test**: Select several firearms, set Type, Action, Barrel length and Capacity, and Cartridge and Caliber, and check each record, the counts, and the records the edit leaves out.

**Acceptance Scenarios**:

1. **Given** firearms selected, **When** the user ticks Type and chooses "Rifle", **Then** the dialog offers only the actions a Rifle allows once Action is ticked, and applying sets every record's type.
2. **Given** Action ticked with "Pump action", **When** the selection includes a Handgun, **Then** the dialog counts it as left out, because a Handgun has no Pump action, and applies to the others.
3. **Given** Barrel length or Capacity ticked and a Suppressor selected, **Then** the Suppressor is counted as left out, because a Suppressor has none.
4. **Given** Cartridge ticked and a round chosen, **When** Caliber is also ticked, **Then** the dialog's Caliber behaves as the form's does: filled from the cartridge and marked as from the cartridge or a guess, or offered as a suggestion when the user has already typed one (FR-012).
5. **Given** Make or Model ticked, **When** the new make and model would make an active firearm the same as another active firearm of the same serial number, **Then** that record is left out and counted, as the form refuses it.
6. **Given** a required field ticked (Make, Model, Type, or a firearm's Caliber), **When** it is blank, **Then** Apply is unavailable and the field says it is required, as on the form.

---

### Edge Cases

- **One record selected**: Edit… works the same, for one record.
- **Only disposed records selected**: Edit… is unavailable with the reason ("Only disposed records are selected"), as the other bulk actions are.
- **Select all**: every record the list holds, drawn or not, is edited, up to the same 50,000-record cap as the other bulk actions, which refuse more with the same message.
- **Accessories mounted on a selected firearm** are not edited with it (FR-006). A mounted record that is itself selected is edited like any other.
- **A selection that stops being valid while the dialog is open**: the dialog is modal, so the selection can't change under it. A record deleted elsewhere is reported by the apply, which changes nothing.
- **A record whose values an edit leaves exactly as they were** appears in no Undo and changes no timestamp.
- **Entry fields' spelling**: a Make, Model, Cartridge, Caliber or Acquired from typed in a different spelling of one the database already holds snaps to the existing spelling, as on the form (004 FR-009).
- **Tiles view**: selecting tiles and editing is the same as the list.
- **Undo after the list changed**: Undo is only offered on the page the edit was made on, until a new selection or leaving the page (023 FR-007).

## Requirements *(mandatory)*

### Functional Requirements

**The bar and the dialog**

- **FR-001**: The selection bar on the Collection and Accessories pages (023 FR-007) MUST offer **Edit…** beside Move to location…, while records are selected. It MUST be unavailable, with the reason, when only disposed records are selected, as Mark verified and Move to location are.
- **FR-002**: **Edit…** MUST open a dialog listing the fields the selection offers (FR-003, FR-005). Each field MUST start unticked, meaning unchanged, with its control disabled; ticking it enables the control. Apply MUST stay unavailable until at least one field is ticked, every ticked field holds a valid value, and at least one record would change (FR-008). Enter in a single-line field MUST apply when Apply is available, as the one Enter rule (#44) has it for every dialog; the dialog MUST be a form with a submit button.

  _Amended 2027-01-02: with a field checked, Cancel, Escape and × ask "Discard changes?", closing, switching or quitting asks to save, and a lock keeps the input as pending changes; Apply and Save also wait for a chosen value in each checked list, saying it is required ([#496](https://github.com/exodious/HoploDex/issues/496))._
- **FR-003**: The fields a bulk edit can set:
  - firearms: Make, Model, Type, Action, Caliber, Cartridge, Barrel length, Capacity, Finish, Condition, How acquired, Acquired from, Date acquired;
  - accessories: Make, Model, Kind, Caliber, Cartridge, How acquired, Acquired from, Date acquired (Make and Model subject to FR-013).

  A bulk edit MUST NOT set any other field: Serial number, No serial number, Nickname, original make, model and serial, Origin and its details, Registration and its details, Year of manufacture, Estimated value and its date, Last verified, Price paid, Notes, Accessories text, Insurance policy and scheduled amount, Mounted on, Storage location, any disposal field, photos and documents. Last verified, Storage location and disposal keep their own actions (Mark verified, Move to location…, Dispose).
- **FR-004**: Each field's control, rules and limits MUST be the edit form's: the same lists (Condition, How acquired, Type, Action, Kind), the same entry fields with their suggestions and snapping (Make, Model, Cartridge, Caliber, Acquired from), the same date field and the same rule that a date can't be in the future, the same units and limits for Barrel length and Capacity, and the same text limits. A field the form requires (Make, Model and Type, and Caliber on a firearm) MUST NOT offer "Not recorded"; every other field MUST, and choosing it clears the field.
- **FR-005**: The dialog MUST offer a field when it applies to at least one selected record, and a field MUST be set only on the records it applies to (the firearm-only fields on firearms, Kind on accessories). The line above Apply MUST say how many selected records a field leaves out because they lack it ("Condition applies to firearms only; 2 accessories are left out"). The backend command MUST accept records of both kinds, though no page builds a mixed selection today.
- **FR-006**: A bulk edit MUST change only the ticked rows. It MUST NOT edit what is mounted on them, and the dialog says nothing of mounts.

**Applying, counts and Undo**

- **FR-007**: A record MUST be left out of an edit, and counted with its reason, when it is disposed, when it lacks a ticked field (FR-005), or when saving it with the new values would be refused by the rules the form applies: a type that has no Action, Barrel length or Capacity given one, an Action the type doesn't allow (004 FR-017), an entry-field or other value the form would refuse, or a Make and Model that would make an active firearm a duplicate of another active firearm with the same serial number (001 FR-024). Every other rule is checked as the form checks it, the same messages being used for the reasons.
- **FR-008**: Before Apply, the dialog MUST say, as one line that updates as fields are ticked and valued: how many selected records change, how many are unchanged because they already hold every new value, and how many are left out, by reason; and how many records have a value a ticked field will clear. The primary button MUST name the count ("Apply to 2 records"). The dialog is the confirmation: no second question follows (029 FR-005 does the same).
- **FR-009**: Apply MUST change every record the counts say will change, in one step that either changes all of them or none: an unexpected failure MUST leave every record as it was, nothing changed at all, and say so in the dialog, which stays open. The records changed MUST have their last-changed time updated and nothing else about them changed beyond the ticked fields (and FR-011). No ticked value MUST be applied to a record the counts left out.
- **FR-010**: After Apply the dialog MUST close, the selection MUST clear, the list MUST reload, and the bar MUST say what was done ("Changed Condition and 1 other field on 12 records. Left out: 2 disposed.") with **Undo**, announced as the other results are. Undo MUST put back, for every record the edit changed, the value each ticked field had before, in one step; the bar then says "Undone.". The result and Undo last until a new selection or leaving the page. The dialog MUST keep showing the records it was opened on until it closes, and a list reload that fails after the edit was applied MUST NOT be reported as the edit failing.
- **FR-011**: Changing Type MUST clear, on each record it changes, what the new type doesn't use: an Action the new type omits or doesn't allow, and a Barrel length or Capacity it omits, as the form does at save. The dialog MUST count how many records have a value that is cleared this way (under the field's name, with the other clears of FR-004), and Undo MUST put those values back. A value the same edit sets (Action, Barrel length or Capacity ticked with a value) is kept if the new type takes it, and refused like any other value if it doesn't. Owner's answer (13 A): "1 recommended", on "clear what the new type does not use, counted in the dialog, restored by Undo".
- **FR-012**: The dialog's Caliber MUST work as the form's field does: a Cartridge chosen in the dialog fills it, or suggests it once it has been edited, with the form's hints and its Guess marker, and a Suppressor's caliber is never derived. Its value is then set on every record the edit changes. Cartridge alone never changes any record's caliber: a record's caliber changes only when Caliber is ticked. Owner's answer (14 A): "1 recommended", on "one Caliber value as the form's field works; Cartridge alone never changes caliber".
- **FR-013**: Make and Model MUST be offered for accessories as well as firearms, with the form's rules for each. Owner's answer (15 A): "1 recommended", on "Make and Model offered for accessories too".
- **FR-014**: The edit MUST be refused when the selection is empty or holds more than 50,000 records, with the message the other bulk actions use ("Choose from 1 to 50000 records."). A record named twice MUST be counted once.

**Everything else**

- **FR-015**: Edit… and its dialog MUST keep the labels, roles and keyboard operation the shared components provide; a count or reason never depends on color alone (029 FR-015). The dialog MUST follow the other dialogs' layout: short fields in the form grid classes, and the footer's Cancel and primary button.
- **FR-016**: The edit MUST NOT write any record's values, names or counts of a user's records to the log (013 FR-016), and MUST NOT leave the device. It changes data already in the database and adds no file, network use or setting.
- **FR-017**: The spreadsheet export, import, backup and restore MUST be unaffected: no column or table is added.

### Key Entities

- **Bulk edit**: one or more ticked fields, each with a value or "Not recorded", applied to the selected records. It has no stored form: nothing records that an edit happened beyond the changed records and the Undo held by the page.
- **Left-out record**: a selected record an edit does not change, with its reason.
- **Previous values**: for each record an edit changed, what each ticked field held before, kept by the page until a new selection or leaving it, so Undo can put them back.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every field in FR-003 and every combination of ticked fields, the result of a bulk edit on a record is the same as editing that field on the form and saving: the same stored values, and a left-out record exactly where the form would show an error.
- **SC-002**: No record changes unless the dialog's counts counted it as changing, and no value of an unticked field changes, on any run.
- **SC-003**: After Undo, every changed record's ticked fields hold what they held before the edit, including fields that were empty.
- **SC-004**: With 10,000 firearms and 10,000 accessories, applying an edit of fields the search index doesn't hold (Condition, Date acquired) to 10,000 selected records, and the dialog's counts for them, each complete within 1 second (the constitution's action budget), with the dialog showing it is working. An edit of a field the index holds takes about 2 to 3 seconds at that size, with the same working indicator (owner's choice 16 A).
- **SC-005**: From ticking rows to seeing the result, an edit of several fields takes one dialog and one button press, with no per-record step.

## Assumptions

- Only the dialog's counts, not a before-and-after list, show what will change (owner's choice 8).
- A record's **history** of edits is not kept; only the changed records and the page's Undo remain.
- The Estimated value's date, the verification date, mounts and storage location are untouched by a bulk edit.
- A bulk edit of a firearm's Type changes which of its other fields apply, as on the form; how its recorded values are handled is FR-011.
- The existing 50,000-record cap is not a new limit.

## Out of Scope

- Setting Notes, Estimated value, Price paid, Origin, Registration, Insurance scheduling, Mounted on, Storage location (it stays on Move to location…), disposal, or any identifier on many records (owner's choices 1, 2, 3 and 7).
- Editing what is mounted on selected records along with them (choice 4), and a per-record preview of an edit (choice 8).
- Raising or lowering values by a percentage.

## Relationship to Other Features

Amends 023 FR-007's selection bar, which gains Edit…, and builds on 029 FR-005's Move to location… for its dialog-as-confirmation pattern and its disposed and left-out counts. It reuses the entry rules, type rules and caliber behavior of 004 and 005, and 001's rules for dates and duplicates. Issue #364 (spec 036, an audit mode and undo for Mark verified and Still current) also touches the selection bar and is reconciled on merge, as is issue #361 (spec 034, a has-documents filter), which touches the list filters.

## Source Request

This feature was filed as GitHub issue #362, "Bulk edit the selected records from the selection bar".

**The issue, verbatim:**

> ## Request (2026-12-04)
>
> > new feature for 0.3.0, use the checkbox functionality for doing bulk edits
>
> ## Context
>
> The collection and the Accessories page already let the user tick rows (with Select all) and act on the selection from the selection bar: Mark verified (#243, #244, https://github.com/exodious/HoploDex/pull/298) and Move to location (#16, https://github.com/exodious/HoploDex/pull/320), each with Undo. `src/features/browse/selection.ts` was written to be general, so that later bulk actions use it as Mark verified does. This asks for bulk edits through that same selection.
>
> ## Open questions for the spec
>
> - Which fields a bulk edit can set, and which it can't (fields that must differ per record, such as serial numbers and nicknames, and ones with cross-field rules, such as a disposal or scheduled coverage).
> - How a mixed selection of firearms and accessories is handled when a field applies to only one kind.
> - How the edit is confirmed before it applies, and whether it gets Undo like the existing bulk actions.
> - What happens to a record the edit can't apply to (a rule it would break): skipped and reported, or the whole edit refused.

**Recorded decisions:** the owner's answers to the twelve choices and the added fields are in [Clarifications](#clarifications); the three open points are FR-011, FR-012 and FR-013.
