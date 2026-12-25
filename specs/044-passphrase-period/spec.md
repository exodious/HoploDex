# Feature Specification: Ask for a Saved Passphrase Again After a Chosen Period

**Feature Branch**: `fm/hoplodex-passphrase-period`

**Created**: 2026-12-23

**Status**: Draft

**Input**: GitHub issue #446, "Option to require the passphrase again after a chosen period". The issue is reproduced under [Source Request](#source-request) so this spec stands on its own.

## Why

A passphrase saved in this computer's keyring opens its database for as long as the entry stays there. Months or years can pass without anyone typing it: whoever is at this computer account keeps access, and the collector, who never types it, can forget it without noticing. This adds an option that stops HoploDex using a saved passphrase once a chosen period has passed since it was last typed.

## Terms

- **Saved passphrase**: a database's passphrase kept in this computer's keyring (003 FR-017).
- **Period**: how long a saved passphrase may be used after it was last typed: 1 day, 3 days, 1 week, 2 weeks, 1 month, or Never (the option is off).
- **Start date**: the moment a database's period is counted from (FR-004).
- **Run out**: the period has passed since the start date (FR-005).

## The choices in daily use

Counted from the last time the passphrase was typed.

| Period | Days | Someone who opens HoploDex every day is asked | Someone who opens it about once a month is asked |
|---|---|---|---|
| 1 day | 1 | about once a day | every time (12 a year) |
| 3 days | 3 | about every third day (about 120 a year) | every time (12 a year) |
| 1 week | 7 | about weekly (52 a year) | every time (12 a year) |
| 2 weeks | 14 | about every other week (26 a year) | every time (12 a year) |
| 1 month | 30 | about monthly (12 a year) | nearly every time (about 11 a year) |
| Never | — | never | never |

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Be Asked for the Passphrase Again Once the Period Has Run Out (Priority: P1)

A collector whose passphrase is saved opens the database as usual. Once the period has passed since they last typed the passphrase, HoploDex asks for it instead of using the saved one. After they type it, the database opens without asking again until the next period runs out.

**Why this priority**: It is the whole request.

**Independent Test**: With a saved passphrase and a period chosen, open a database whose start date is recent, then one whose start date is older than the period.

**Acceptance Scenarios**:

1. **Given** a saved passphrase within its period, **When** the collector chooses Open on the database card, **Then** the database opens with no prompt, as today, and the start date does not move.
2. **Given** a saved passphrase whose period has run out, **When** the database card is selected and opened, **Then** the card says why the passphrase is needed, its button reads "Open…", it shows no "Remember on this computer" box, the saved passphrase is not read, and the passphrase dialog asks for it, saying why.
3. **Given** that dialog, **When** the right passphrase is typed, **Then** the database opens and a new full period starts: the option is still on, the passphrase is still saved, nothing has to be ticked or saved again, and the next open within the period asks for nothing.
4. **Given** that dialog, **When** it is canceled or the passphrase is wrong, **Then** nothing opens, the saved passphrase stays in the keyring, and the start date does not move.
5. **Given** a database whose period has run out, **When** it is opened to import from it or to restore records from a backup of it, **Then** its saved passphrase is not tried, the passphrase dialog asks, saying why, and the start date does not move.
6. **Given** the period runs out while the database is open, **When** work goes on, **Then** nothing is interrupted, locked or asked; the next open asks, unlocking after a lock included.
7. **Given** two databases with saved passphrases typed on different days, **When** each is opened, **Then** each is judged by its own start date.
8. **Given** passphrases saved before the option was turned on, by this version or an earlier one, **When** the option is turned on, **Then** none is asked for at once: each period starts at that moment.
9. **Given** a start date more than one day later than the computer's clock, **When** the database is opened, **Then** it counts as run out.
10. **Given** a passphrase just changed, or just saved with "Remember", **When** the database is next opened within the period, **Then** nothing is asked.
11. **Given** a database card drawn while the period still ran, **When** Open is chosen after it has run out, **Then** the passphrase dialog asks, saying why, and nothing says the saved passphrase failed.
12. **Given** a database whose period has run out, **When** the list of databases to import from is shown, **Then** it does not say "(passphrase saved)" for it.
13. **Given** a database whose period has run out and which needs an upgrade, **When** the passphrase is typed and the upgrade confirmed, **Then** it opens and a new period starts; **When** the upgrade is canceled instead, **Then** the start date does not move.

---

### User Story 2 - Choose the Period (Priority: P1)

The collector chooses the period in Database settings, under Locking. It applies to every database on this computer.

**Why this priority**: The option is the collector's to set.

**Independent Test**: Choose a period, close HoploDex, start it again and open a database whose start date is older than the period; choose Never and open it again.

**Acceptance Scenarios**:

1. **Given** Database settings on a computer where the option was never set, **When** Locking is looked at, **Then** "Ask for a saved passphrase again after" reads Never and offers 1 day, 3 days, 1 week, 2 weeks, 1 month and Never, and says that it counts from when the passphrase was last typed to open the database, or from when this is turned on.
2. **Given** a choice is made, **When** the dialog is left in any way, **Then** the choice has already been saved for this computer, with no passphrase asked, and every database is judged by it.
3. **Given** a shorter period is chosen, **When** a database last typed longer ago than that is next opened, **Then** it asks.
4. **Given** a database whose period has run out, **When** a longer period or Never is chosen (from another open database), **Then** it opens with the saved passphrase again if the new period has not passed.
5. **Given** the choice is Never, **When** a database with a saved passphrase is opened, **Then** it opens with it however long ago it was typed, as today.
6. **Given** the option turned off and then on again, **When** the databases are opened, **Then** every saved passphrase's period starts when it was turned on again.
7. **Given** a stored period that is not one of the choices, or cannot be read, **When** HoploDex starts, **Then** it reads as Never and nothing else in the settings file is lost.

---

### User Story 3 - Know Beforehand (Priority: P2)

The collector can see when the passphrase will next be needed, while the database still opens without it.

**Why this priority**: Someone who has forgotten the passphrase, and opens only through the keyring, needs to see the date coming, and nothing on screen may promise more than the period allows.

**Independent Test**: Choose a period and read the date on the database card and in Database settings.

**Acceptance Scenarios**:

1. **Given** a period chosen and a saved passphrase within it, **When** the database card is selected, **Then** it shows the date and time from which the passphrase will be asked for.
2. **Given** the same, **When** Database settings is looked at, **Then** its statement about reopening after a lock is followed by the date and time from which HoploDex asks again.
3. **Given** the choice is Never, or no passphrase is saved, **When** the same places are looked at, **Then** no date is shown.
4. **Given** a period chosen and a saved passphrase, **When** the line under "Remember the passphrase on this computer" is read, **Then** it ends with that date and time, or, run out while open, says the passphrase will be asked for next time; with Never it is as today.
5. **Given** a period chosen, **When** the passphrase dialog says what remembering gives away, **Then** it does not say that locking will never need the passphrase again, only that it will not for that period.
6. **Given** a database left open until after its period ran out, **When** Database settings is then opened, **Then** it says the passphrase will be asked for next time, and shows no date that has passed.
7. **Given** a database card drawn while the period still ran, **When** an open is canceled or fails after it has run out, **Then** the card shows the run-out state, with no date that has passed.

---

### Edge Cases

**Turning the option on and off**

- Turned on, from Never: every saved passphrase's period starts then. Nothing is asked at once, however long ago it was typed.
- Changed from one period to another: the start dates stay; the new length applies at once.
- Turned off: the start dates are dropped. Turning it on again starts them all afresh, so anyone who can change the setting can restart every period.

**The clock**

- Set forward: the period runs out early and the passphrase is asked for. Typing it records the clock's time; if the clock is later put right and that time is more than a day ahead, it is asked for once more. Nothing is lost.
- Set back: a start date more than a day ahead of the clock counts as run out. If that date is the one the option was turned on (the clock was wrong then), typing the passphrase replaces it. A clock set back by less than the time already passed plus the one-day allowance goes unnoticed, so a 1-day period can stretch to about 2 days.

**The settings file (`machine.json`)**

- Missing, or damaged and set aside: the recent list and the "passphrase saved" marks are gone with it, so every database has to be chosen again and its passphrase typed. The option reads as Never until chosen again.
- The period part alone unreadable: it reads as Never. One database's date alone unreadable: counted from when the option was turned on, which is never later than the true date.
- Edited by another program running as this user: it can move a date or turn the option off, and HoploDex then uses the saved passphrase again.
- An earlier HoploDex version run on the same settings: it uses saved passphrases with no period, and drops the option and the dates when it next writes the file. After updating again the option reads as Never; turning it on starts every period then.

**The keyring**

- Unavailable: the database asks for its passphrase, as today.
- Saved entry removed outside HoploDex, or no longer opens the database: as today (003 FR-018, US5-5); saving the typed passphrase starts a new period.

**The passphrase**

- Changed on this computer: the new one was typed and saved, so a new period starts.
- Changed on another computer: the saved copy no longer opens the database, so it is asked for as today.
- Forgotten: see the date beforehand (User Story 3). After it, the database opens with the saved passphrase only if the period is made longer or turned off from a database that still opens; a new database will do.

**Opening with nobody there**

- Nothing in HoploDex opens a database on its own. Automatic backups are written from the database that is already open, and a linked copy exchanges changes only while its database is open. The period never stops either.

**Other**

- A database file moved and found again with **Locate…** keeps its entry, with its saved passphrase and date; the existing rule for a re-located entry still asks once. Opened with **Open another database file…** instead, it is a new entry with nothing saved, as today. The same database listed at two places shares one saved passphrase and one period.
- A database that is only imported from or restored from asks every time once run out, until it is opened itself.
- A database removed from the list has its saved passphrase forgotten, as today.
- A backup opened directly is listed on its own with no saved passphrase marked, so it asks.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: HoploDex MUST offer to stop using a saved passphrase after 1 day, 3 days, 1 week, 2 weeks or 1 month (30 days), or Never. The default MUST be Never.
- **FR-002**: The period MUST be one setting for this computer, for every database, chosen in Database settings under Locking and saved as it is chosen.
- **FR-003**: Once a saved passphrase's period has run out, HoploDex MUST NOT read or use it for anything (opening, unlocking after a lock, opening to import or restore records) and MUST NOT remove it from the keyring.
- **FR-004**: A database's start date MUST be when this computer last saved its passphrase in the keyring while the option was on, or, where it has not since the option was turned on from Never, when the option was turned on. Saving only follows the passphrase being typed into HoploDex's passphrase dialog and accepted (opening, unlocking, taking over, changing the passphrase, "Remember", restoring from a backup). Using a saved passphrase, opening a database to import or restore records from it, and anything the page sends MUST NOT move it.
- **FR-005**: A saved passphrase MUST count as run out when the period has passed since the start date, or the start date is more than one day later than the computer's clock.
- **FR-006**: The period, when it was turned on, and each database's date MUST be kept in this computer's settings file, and MUST NOT be stored in a database, a backup, an export or the keyring. Turning the option off MUST drop the dates.
- **FR-007**: A period running out MUST NOT close, lock or interrupt an open database.
- **FR-008**: When the period has run out, the database card, and every passphrase dialog that asks because of it (opening, unlocking, importing from a database and restoring records from a backup), MUST say why.
- **FR-009**: While a period runs for a saved passphrase, the date and time it runs out MUST be shown on its database card and in Database settings. No screen may show as still to come a date and time that has passed when it is drawn; it shows the database as run out.
- **FR-010**: With Never, opening MUST behave as it does today.
- **FR-011**: Typing the right passphrase after the period has run out MUST start a new full period. The option MUST stay on and the passphrase MUST stay saved, and the collector MUST NOT have to tick, save or turn on anything again.
- **FR-012**: A passphrase whose period has run out is still saved, so its database card MUST NOT show the "Remember on this computer" box, and MUST NOT say that the database opens without a passphrase, selected or not. The import list MUST NOT say "(passphrase saved)" for it.
- **FR-013**: A change of the period MUST apply at once in both directions, a period already run out included, with no passphrase asked. It can be made from any open database, a newly created one included. This is the maintainer's decision.
- **FR-014**: While a period is chosen, no sentence HoploDex shows about a saved passphrase may promise opening or unlocking without it past the time the period runs out.

### Wording

| Where | Text |
|---|---|
| Database settings, Locking: label | Ask for a saved passphrase again after |
| Its choices, in order | 1 day, 3 days, 1 week, 2 weeks, 1 month, Never |
| Under it | Counted from when you last typed the passphrase to open the database, or from when you turn this on. |
| Database card, period running | The saved passphrase works until {date and time}. After that you'll be asked to type it again. |
| Database card, run out | This computer asks for a saved passphrase again after {period}. Enter it to open the database. |
| Passphrase dialog, run out, first line (opening, importing, restoring records) | This computer asks for a saved passphrase again after {period}. |
| Database settings statement, period running | Because the passphrase is saved on this computer, anyone using this computer account can reopen the database after it locks. HoploDex asks for the passphrase again from {date and time}. |
| Database settings statement, run out while open | The passphrase is saved on this computer, but it will be asked for the next time this database is opened. |
| Database settings, This computer, under "Remember the passphrase on this computer", period running | The passphrase is remembered on this computer: the database opens without asking for it until {date and time}. |
| The same, run out while open | The passphrase is remembered on this computer, but it will be asked for the next time this database is opened. |
| Database card, "Opens without a passphrase on this computer" | Unchanged while the period runs (the date is shown below it on the selected card); not shown once run out. |
| Passphrase dialog, the remember warning's sentence about locking, with a period chosen | For {period} after it is typed, locking will not need the passphrase on this computer, though it still clears the collection from memory, deletes opened document copies, and releases the database for other computers. |
| Import list, "(passphrase saved)", run out | Not shown. |
| Guide, "Remembering the passphrase on this computer": the sentence ending "the database opens here without asking for it" now ends | …and the database then opens here without asking for it, unless you have chosen a time after which HoploDex asks again and that time has passed. |
| The same section: "Locking no longer needs the passphrase here either, …" becomes | Unless that time has passed, unlocking after a lock doesn't need the passphrase here either, though locking still does everything else described under Locking. You choose the time under Locking in Database settings, and it applies to opening and unlocking alike. |

With Never, the card, the dialogs, the settings statements and the import list are as today. The choice's label and hint, and the guide, read as above whatever is chosen.

### Key Entities

- **Period** (new): Never, or one of the five lengths, with the moment it was turned on. One per computer.
- **Saved date** (new, one per database on this computer, only while the option is on): when its passphrase was last saved in the keyring.
- **Saved passphrase** (existing): unchanged; still one keyring entry per database.

## What This Does Not Protect Against

- **Anyone at the computer can switch it off.** With any database open, the period can be made longer or set to Never at once, with no passphrase. That includes a database created for the purpose, so a saved passphrase whose period has run out can be made to work again by anyone using this computer account. The option makes the passphrase get typed in ordinary use; it does not keep out a person at the computer who sets out to get round it. This is the maintainer's decision.
- Anyone who opens the database while the period still runs can copy everything (export database, export to a spreadsheet, export documents). The copies never expire.
- The passphrase stays in the keyring. Whoever can read the keyring entry can read the passphrase and open the database or any copy of it, in any tool, at any time.
- It is a rule HoploDex follows, not a property of the database file. Someone who can edit this computer's settings file, set its clock, or run an earlier HoploDex can get round it.
- After a damaged settings file, or one run of an earlier version, the option stays off until it is chosen again, and nothing says so.
- It does not lock an open database; that is the lock settings' job.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With a period chosen, no open uses a saved passphrase whose start date is that long ago or longer.
- **SC-002**: With Never, every open behaves as before this feature.
- **SC-003**: No database, backup or export changes on account of the option.
- **SC-004**: Opening stays within 1 second at 10,000 firearms (003 SC-003), measured by the existing performance test.

## Assumptions

- A period is measured in whole days of 24 hours from the start date; 1 month is 30 days.
- The one-day allowance in FR-005 covers clock corrections, such as a computer that starts two operating systems with different ideas of the hardware clock.
- Nothing new goes into the keyring, and no database migration is needed. The settings file gains values that earlier versions ignore.

## Out of Scope

- The idle lock choices, locking at sleep and at screen lock.
- The passphrase dialog's design, beyond the line saying why it is asking and the one sentence in its remember warning.
- Removing the saved passphrase when the period runs out.
- Asking for a passphrase, or any confirmation, before the period is changed.
- Detecting a clock set back by less than the time already passed plus one day.

## Clarifications

### Session 2026-12-23

- Q: Which periods, and is the option on by default? → A: 1 day, 3 days, 1 week, 2 weeks, 1 month (30 days) and Never; off (Never) by default.
- Q: One period for the computer or one per database, and where is it set? → A: One for the computer, in Database settings, Locking.
- Q: Does unlocking after a lock ask once the period has run out? → A: Yes, every open does.
- Q: Does making the period longer or turning it off wait for the passphrase to be typed? → A: No. The date is shown beforehand, and a change applies at once.
- Q: When does the period start for a passphrase saved before this version? → A: On the day the option is turned on.
- Q: Does a longer period or Never also apply to a passphrase that has already run out? → A: Yes, from any database, a new one included (the maintainer's decision).
- Q: Does typing the passphrase to import or restore records restart the period? → A: No, only opening or unlocking does. Those dialogs say why they ask.
- The maintainer: once someone types the passphrase after the period has expired, the timer resets; they do not have to turn the feature on again (FR-011).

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
