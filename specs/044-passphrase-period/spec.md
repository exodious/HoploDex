# Feature Specification: Ask for a Saved Passphrase Again After a Chosen Period

**Feature Branch**: `fm/hoplodex-passphrase-period`

**Created**: 2026-12-23

**Status**: Draft

**Input**: GitHub issue #446, "Option to require the passphrase again after a chosen period". The issue is reproduced under [Source Request](#source-request) so this spec stands on its own.

## Why

A passphrase saved in this computer's keyring opens its database for as long as the entry stays there. Months or years can pass without anyone typing it: whoever is at this computer account keeps access, and the collector, who never types it, can forget it without noticing. This adds an option that stops HoploDex using a saved passphrase once a chosen period has passed since it was last typed.

## Terms

- **Saved passphrase**: a database's passphrase kept in this computer's keyring (003 FR-017).
- **Period**: how long a saved passphrase may be used after it was last typed.
- **Typed date**: when this computer last saw a database's passphrase typed into HoploDex's passphrase dialog and accepted (FR-004).
- **Run out**: the period has passed since the typed date, or there is no usable typed date (FR-005).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Be Asked for the Passphrase Again Once the Period Has Run Out (Priority: P1)

A collector whose passphrase is saved opens the database as usual. Once the period has passed since they last typed the passphrase, HoploDex asks for it instead of using the saved one. After they type it, the database opens without asking again until the next period runs out.

**Why this priority**: It is the whole request.

**Independent Test**: With a saved passphrase and a period in force, open a database whose typed date is recent, then one whose typed date is older than the period.

**Acceptance Scenarios**:

1. **Given** a saved passphrase typed within the period, **When** the collector chooses Open on the database card, **Then** the database opens with no prompt, as today, and the typed date is unchanged.
2. **Given** a saved passphrase whose period has run out, **When** the database card is selected and opened, **Then** the card says why the passphrase is needed, the saved passphrase is not read or used, and the passphrase dialog asks for it, saying why. The card shows no "Remember on this computer" box, since the passphrase is still saved.
3. **Given** that dialog, **When** the right passphrase is typed, **Then** the database opens and a new full period starts: the option is still on, the passphrase is still saved, nothing has to be ticked or saved again, and the next open within the period asks for nothing.
4. **Given** that dialog, **When** it is canceled or the passphrase is wrong, **Then** nothing opens, the saved passphrase stays in the keyring, and the typed date is unchanged.
5. **Given** a database whose period has run out, **When** it is opened to import or restore records from it, **Then** its saved passphrase is not tried and the passphrase dialog asks.
6. **Given** the period runs out while the database is open, **When** work goes on, **Then** nothing is interrupted, locked or asked; the next open asks.
7. **Given** two databases with saved passphrases typed on different days, **When** each is opened, **Then** each is judged by its own typed date.
8. **Given** a saved passphrase with no typed date (saved before this version, or the record removed), **When** a period is in force, **Then** it counts as run out.
9. **Given** a typed date more than one day later than the computer's clock, **When** the database is opened, **Then** it counts as run out.
10. **Given** a passphrase just changed, or just saved with "Remember", **When** the database is next opened within the period, **Then** nothing is asked.

---

### User Story 2 - Choose the Period (Priority: P1)

The collector turns the option on and chooses the period in Database settings.

**Why this priority**: The option is the collector's to set.

**Independent Test**: Choose a period, close HoploDex, start it again and open a database whose typed date is older than the period; turn the option off and open it again.

**Acceptance Scenarios**:

1. **Given** Database settings, **When** it is looked at, **Then** the period choice is there with its present value, and says what it does and what it covers.
2. **Given** a new period is chosen and saved, **When** a database is next opened, **Then** the new period decides, measured from the typed date already recorded.
3. **Given** the option is off, **When** a database with a saved passphrase is opened, **Then** it opens with the saved passphrase however long ago it was typed, as today.
4. **Given** a stored period that is not one of the choices, or is unreadable, **When** HoploDex starts, **Then** the default applies and nothing else in the settings file is lost.

---

### User Story 3 - Know Beforehand, and Not Be Caught Out (Priority: P2)

The collector can see from which date the passphrase will be needed, while they can still open the database without it.

**Why this priority**: Someone who has forgotten the passphrase, and opens only through the keyring, loses access when the period runs out. They need to see it coming.

**Independent Test**: Turn the option on and read the date on the database card and in Database settings.

**Acceptance Scenarios**:

1. **Given** a period in force and a saved passphrase typed within it, **When** the database card is selected or Database settings is looked at, **Then** the date from which the passphrase will be asked for is shown.
2. **Given** the option is off, or no passphrase is saved, **When** the same places are looked at, **Then** no date is shown.

---

### Edge Cases

**The clock**

- Set forward: the period runs out early and the passphrase is asked for. Typing it records the clock's date; if the clock is later put right and that date is now more than a day ahead, it is asked for once more. Nothing is lost.
- Set back: a typed date more than a day ahead of the clock counts as run out. A clock set back by less than the time already passed makes the period last that much longer, which HoploDex does not detect. Changing the clock normally needs administrator rights.

**The settings file (`machine.json`)**

- Missing, or damaged and set aside: the recent list and the "passphrase saved" marks are gone with it, so every database asks for its passphrase anyway. The period returns to the default and must be chosen again.
- Edited by another program running as this user: it can move a typed date or turn the option off, and HoploDex then uses the saved passphrase again. Removing a typed date makes HoploDex ask.
- Earlier HoploDex version run on the same settings: it uses the saved passphrase with no period, and drops the period and the typed dates when it next writes the file. After updating again, the period is back at the default and every typed date is missing.

**The keyring**

- Unavailable: the database asks for its passphrase, as today. Typing it records the typed date.
- Saved entry removed outside HoploDex, or no longer opens the database: as today (003 FR-018, US5-5); the next typed passphrase records the date and is saved again.

**The passphrase**

- Changed on this computer: the new one was typed, so the typed date is set.
- Changed on another computer, or an older backup restored: the saved copy no longer opens the database, so it is asked for as today.

**Opening with nobody there**

- Nothing in HoploDex opens a database on its own. Automatic backups are written from the database that is already open, and a linked copy exchanges changes only while its database is open. The period never stops either.

**Other**

- A database file moved, or re-located in the list, keeps its typed date, as it keeps its saved passphrase (both go by the database, not its path). The existing rule for a re-located entry still asks once.
- A backup opened directly becomes a database of its own with no saved passphrase, so the period does not concern it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: HoploDex MUST offer an option to stop using a saved passphrase after a chosen period since it was last typed on this computer. Choices and default: [NEEDS CLARIFICATION: Q1, the period choices and the default, including whether the option is on by default].
- **FR-002**: The period MUST apply [NEEDS CLARIFICATION: Q2, to every database on this computer like the lock settings, or per database].
- **FR-003**: Once run out, HoploDex MUST NOT read or use the saved passphrase for anything (opening, or opening to import or restore records) until the passphrase has been typed again. It MUST NOT remove it from the keyring. Whether unlocking after a lock is asked like any other open: [NEEDS CLARIFICATION: Q3].
- **FR-004**: The typed date MUST be set only when a passphrase typed into HoploDex's passphrase dialog is accepted as that database's own current passphrase: creating it, opening it, taking it over, changing its passphrase, saving it with "Remember", restoring it from a backup, or opening it to import from it. Using a saved passphrase MUST NOT set it, and nothing the page sends MUST set it.
- **FR-005**: A saved passphrase MUST count as run out when the period has passed since the typed date, when there is no typed date, or when the typed date is more than one day later than the computer's clock.
- **FR-006**: The typed date MUST be kept in this computer's settings file, per database, and MUST NOT be stored in a database, a backup, an export or the keyring. It MUST be recorded whether or not the option is on, so turning it on measures from the last time the passphrase was typed.
- **FR-007**: A period running out MUST NOT close, lock or interrupt an open database.
- **FR-008**: When the period has run out, the database card and the passphrase dialog MUST say that the passphrase is needed because it has not been typed for that long.
- **FR-009**: While a period is in force for a saved passphrase, the date from which it will be asked for MUST be visible before it arrives.
- **FR-010**: With the option off, opening MUST behave as it does today.
- **FR-011**: Typing the right passphrase after the period has run out MUST start a new full period. The option MUST stay on and the passphrase MUST stay saved, and the collector MUST NOT have to tick, save or turn on anything again.
- **FR-012**: A passphrase whose period has run out is still saved, so its database card MUST NOT show the "Remember on this computer" box.

### Key Entities

- **Period** (new): off, or one of the choices. Kept in this computer's settings file.
- **Typed date** (new, one per database on this computer): when its passphrase was last typed and accepted. Kept in this computer's settings file.
- **Saved passphrase** (existing): unchanged; still one keyring entry per database.

## What This Does Not Protect Against

- Anyone who opens the database while the period still runs can copy everything (export database, export to a spreadsheet, export documents). The copies never expire.
- The passphrase stays in the keyring. Whoever can read the keyring entry can read the passphrase and open the database or any copy of it, in any tool, at any time.
- It is a rule HoploDex follows, not a property of the database file. Someone who can edit this computer's settings file, set its clock, or run an earlier HoploDex can get round it.
- It does not lock an open database; that is the lock settings' job.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With a period in force, no open uses a saved passphrase that was last typed that long ago or longer.
- **SC-002**: With the option off, every open behaves as before this feature.
- **SC-003**: No database, backup or export changes on account of the option.
- **SC-004**: Opening stays within 1 second at 10,000 firearms (003 SC-003), measured by the existing performance test.

## Assumptions

- The period is measured in whole days of 24 hours from the typed date.
- The one-day allowance in FR-005 covers clock corrections, such as a computer that starts two operating systems with different ideas of the hardware clock.
- Nothing new goes into the keyring, and no database migration is needed.

## Out of Scope

- The idle lock choices, locking at sleep and at screen lock.
- The passphrase dialog's design, beyond the sentence saying why it is asking.
- Removing the saved passphrase when the period runs out.
- Detecting a clock set back by less than the time already passed.

## Clarifications

### Session 2026-12-23

- The owner: once someone types the passphrase after the period has expired, the timer resets; they do not have to turn the feature on again (FR-011).

## Source Request

This feature was filed as GitHub issue #446, "Option to require the passphrase again after a chosen period".

**The issue, as filed:**

> ## Source Request
>
> Add an option to require the passphrase again after a chosen period, even when it is saved in the system keyring, so a saved passphrase does not keep a database openable indefinitely without anyone typing it.
>
> ## To decide
>
> - The period choices and the default (including whether the option is on by default).
> - Whether it applies per computer, like the other lock settings, or per database.
> - What counts as "typing it": only a full open, or also unlocking after an idle lock.

**A later comment on the issue:**

> #457 (for #445) makes the lock settings a setting of the computer, kept in its settings file and no longer stored in each database. That is where "the other lock settings" above now live. The three questions under "To decide" are still open.
