# Feature Specification: Locking Is a Setting of This Computer

**Created**: 2026-12-18

**Status**: Approved by the owner, 2026-12-19

**Input**: GitHub issue #445, "Lock settings: make them a setting of this computer, with safer defaults". The issue and the owner's decisions are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Why

When HoploDex locks is stored inside each database, so it travels with the file. Switch the lock off on one computer and every other computer that opens that file has no idle lock and no lock at sleep. A restored backup, or a file copied from another computer, changes how *this* computer locks. A new database starts at settings that anyone can turn off, and on a computer with several databases each one has to be set.

Locking protects whoever is at this computer. Sleep and screen lock are facts about this computer, only one database is open at a time, and the idle time watches this computer's windows. Linked copies of a collection (041) already do not exchange database settings, so a per-database value already differs between copies. The Database settings dialog already holds other choices that belong to the computer (documents, the remembered passphrase).

## Terms

- **Lock settings**: *idle time* (how long without input before the open database locks) and *lock when the screen locks*.
- **This computer's settings file**: `machine.json` in the app's configuration folder, where the recent databases and the other per-computer choices are kept (003 FR-013).
- **Lock** and **idle lock**: as in 003 FR-033, FR-034.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A Computer Locks Safely Without Being Set Up (Priority: P1)

A collector installs HoploDex, or updates it, and opens a database. Without opening any settings, it locks after 10 minutes without use, when the computer goes to sleep, and when the computer's screen locks.

**Why this priority**: It is the point of the request: safer by default.

**Independent Test**: Start with no lock settings in this computer's settings file, open a database, and cause each of the three locks.

**Acceptance Scenarios**:

1. **Given** a computer whose settings file has no lock settings, **When** a database is open and no input reaches HoploDex for 10 minutes, **Then** it locks as in 003 FR-034 and FR-035.
2. **Given** the same computer, **When** it goes to sleep, or wakes after a sleep HoploDex was not told of, **Then** the open database locks as in 003 FR-037, with no setting that can stop it.
3. **Given** the same computer and an operating system that reports screen locks, **When** the screen locks, **Then** the open database locks as in 003 FR-038.
4. **Given** an operating system that does not report screen locks, **When** the settings are looked at, **Then** the screen-lock choice is shown unchecked and unavailable, with the reason, and nothing locks when the screen does.
5. **Given** a settings file whose lock settings hold a time that is not one of the choices, or are unreadable, **When** HoploDex starts, **Then** the defaults apply, and nothing else in the file is lost.

---

### User Story 2 - Choose How This Computer Locks, For Every Database (Priority: P1)

The collector changes the idle time, or whether the screen lock locks, in Database settings, among the settings of this computer, and it applies to every database opened on this computer.

**Why this priority**: It is the second half of the request: the setting belongs to the computer.

**Independent Test**: Change the idle time in one database, close it, open another, and check that the other locks at that time.

**Acceptance Scenarios**:

1. **Given** Database settings, **When** it is looked at, **Then** "Locking" is among the settings of this computer, beside "Documents" (above the "This computer" heading), says "Applies to every database on this computer. Saved for this computer as soon as you choose.", and is no longer among the settings that Save and Cancel apply to.
   _As built, accepted by the owner on 2026-12-19: Locking is its own section beside Documents, above the "This computer" heading (FR-009)._
2. **Given** the idle time, **When** it is chosen, **Then** the choices are 1, 2, 5, 10, 15 and 30 minutes, there is no "Off", and no other number can be saved.
3. **Given** the collector chooses a time, **When** the choice is saved, **Then** it takes effect at once, the idle time starting again, as it does today.
4. **Given** the choice is changed, **When** the database is next closed, **Then** no backup is made on its account: the collection did not change.
5. **Given** two databases opened in turn on this computer, **When** either is open, **Then** the same lock settings apply to it.
6. **Given** the command is refused or fails, **When** a choice is made, **Then** the dialog says so and keeps the old value; a settings file that can't be written is logged and not reported, as for every setting of this computer, and the dialog shows the value read back.
7. **Given** the passphrase is saved on this computer, **When** the Locking group is looked at, **Then** it still says that anyone using this computer account can reopen the database after it locks (003 FR-036).
   _Amended by [spec 044](../044-passphrase-period/spec.md): with a passphrase period chosen, the statement also says when the passphrase is asked for again, and once run out says it will be asked for._

---

### User Story 3 - Be Told Once That Locking Moved (Priority: P1)

A collector who updates and had chosen their own locking is told, once, that locking is now a setting of this computer and where it stands.

**Why this priority**: Nothing is carried over, so a collector who had turned the lock off or set 2 hours would otherwise find the new behaviour unexplained.

**Independent Test**: Start the update on a computer that has a settings file without lock settings, and look at the chooser, twice.

**Acceptance Scenarios**:

1. **Given** a computer that already has a settings file from an earlier version, **When** the new version starts for the first time, **Then** the chooser shows the notice in [Notice and release note](#notice-and-release-note) until dismissed, and it is not queued again on any later start.
2. **Given** a computer with no settings file (a new installation), **When** the new version starts, **Then** no notice is shown, since nothing changed for it.
3. **Given** the notice is on show, **When** the collector dismisses it, **Then** it is gone, and the lock settings are as they were.
4. **Given** the notice was queued and HoploDex quit before it was shown, **When** it starts again, **Then** it is shown then, as the other chooser notices are.

---

### User Story 4 - The Database No Longer Holds Lock Settings (Priority: P1)

The upgrade removes the three stored lock settings from each database, and a database made by this version never has them.

**Why this priority**: Nothing reads them any more, and a stored value that means nothing invites the belief that it does.

**Independent Test**: Upgrade a release database from before this version; create a new database; look at the table's columns.

**Acceptance Scenarios**:

1. **Given** a database from any earlier version, **When** it is upgraded, **Then** one new step removes `idle_lock_enabled`, `idle_lock_minutes` and `lock_on_screen_lock` from `collection_settings`, and every other setting in that row (backups, review periods, photo answers) is as it was.
2. **Given** a new database, **When** it is made, **Then** it has no lock columns, because it is made by the same steps.
3. **Given** a database an older HoploDex has not been updated to understand, **When** that HoploDex opens it after this upgrade, **Then** it refuses as it does for any database last used by a newer version: "…was last used by a newer version of HoploDex, which upgraded it. Update HoploDex to open it. The file has not been changed. A backup saved before that upgrade opens in this version…" (009 FR-018). Nothing in the file is changed by that attempt.
4. **Given** a backup, an exported database or a file copied from another computer, **When** it is opened, restored or imported here, **Then** it has no say in how this computer locks.
5. **Given** a database being upgraded, **When** the screen locks while it waits for or is in its upgrade, **Then** this computer's "lock when the screen locks" decides (003 FR-038), with no reading of the database for it.
   _Amended 2026-12-19: any screen lock dismisses a waiting upgrade question as Cancel does (nothing written, the database closed, the passphrase cleared), whatever the choice; an upgrade already running follows this computer's choice._

---

### Edge Cases

- A restore over the open database no longer needs to consider the replaced database's lock settings: the computer's settings are the same before and after it.
- A lock that comes while a database is being opened is honoured by this computer's settings, as today. A sleep during a restore stops the restore and leaves the file as it was, since the lock at sleep can't be turned off; a screen lock or Lock now during a restore still lock the restored database.
- The idle time is kept in the file as a number of minutes; a value that is not one of the six reads as 10 and is rewritten only when the collector next chooses (009 research.md §15).
- Turning "lock when the screen locks" on where the operating system does not report screen locks is not possible; a stored `true` there is not shown and has no effect, and takes effect if the file is used on a computer that reports them.
- Setting the idle time while no database is open is not possible (Database settings is in an open database); the chooser does not show it (the chooser is out of scope).
- A computer that is updated, used, and then downgraded keeps the new settings in its file untouched, which the earlier version ignores (009 research.md §15), but cannot open an upgraded database (User Story 4, scenario 3). _Amended 2026-12-19: the earlier version still reads the settings file, but drops the fields it does not know (`lock` and `lockNoticeShown`) on its first write, so after upgrading again the defaults apply and the notice is shown again._

## Requirements *(mandatory)*

### Functional Requirements

**Where the settings live**

- **FR-001**: The lock settings MUST be kept in this computer's settings file, once for the computer, and MUST apply to every database opened on it. They MUST NOT be stored in, read from, or written to a database, a backup, an export or a changes file.
- **FR-002**: With no lock settings in the file, or settings that can't be read, the defaults MUST apply: idle time 10 minutes, lock when the screen locks on. The file stays valid for the earlier version of the app (its `version` stays 1), and a value this version doesn't know reads as the default (009 research.md §15).
- **FR-003**: Nothing MUST be carried over from any database's stored values.

**What locks, and when**

- **FR-004**: An open database MUST lock after the idle time without input, as 003 FR-034 and FR-035 say. The idle time MUST be one of 1, 2, 5, 10, 15 or 30 minutes. There MUST be no way to turn the idle lock off.
  _Amended 2026-12-20: the idle time also dismisses an unanswered upgrade question (009 FR-010)._
- **FR-005**: An open database MUST lock when the computer goes to sleep or wakes from a sleep that wasn't announced, as 003 FR-037 says, with no setting that stops it.
- **FR-006**: Where the operating system reports screen locks, an open database MUST lock when the screen locks as 003 FR-038 says, unless the collector has turned that off. Where it doesn't, the choice MUST be shown as unavailable with the reason, and nothing locks at a screen lock.
- **FR-007**: A database waiting for its upgrade, or being upgraded, when the screen locks MUST be decided by the computer's choice alone (003 FR-038; 009 research.md §5).
  _Amended 2026-12-19: any screen lock dismisses a waiting upgrade question as Cancel does (nothing written, the database closed, the passphrase cleared), whatever the choice; an upgrade already running follows this computer's choice._
- **FR-008**: A lock that comes while a database is being opened, restored or replaced MUST be honoured under the computer's settings, which the same operation can't change. A sleep during a restore stops the restore and leaves the file as it was (FR-005); a screen lock or Lock now during one still lock the restored database.

**The settings**

- **FR-009**: Database settings MUST show "Locking" among the settings of this computer, beside "Documents" (above the "This computer" heading), with the sentence "Applies to every database on this computer. Saved for this computer as soon as you choose." It MUST offer the idle time (the six choices, labelled as today) and "Lock when the computer's screen locks", and keep the statements about what a lock does and about a saved passphrase (003 FR-036). There is no "Lock after a period without use" checkbox.
  _As built, accepted by the owner on 2026-12-19: Locking is its own section beside Documents, above the "This computer" heading, not inside it. The owner's words: "Keep the locking layout. It still says that it applies to every database on this computer, so it's fine."_
- **FR-010**: A choice MUST be saved when made, without Save, and MUST take effect at once, the idle time starting again. It MUST NOT count as a change to the collection and MUST NOT make a backup due. If the command is refused or fails the dialog says so and keeps the old choice (US2-6).
- **FR-011**: The command that saves the lock settings MUST accept only a listed idle time and refuse any other number with a message on the idle time field. It MUST write only this computer's settings file.
- **FR-012**: The database guide MUST describe the lock settings as this computer's, not the database's, and show them as they stand on this computer.

**The notice**

- **FR-013**: The first time this version starts on a computer that already has a settings file, one chooser notice (the wording under [Notice and release note](#notice-and-release-note)) MUST be queued, once for the computer, however many databases are opened. It MUST NOT be queued on a computer with no settings file. It MUST be kept until shown and dismissed, like the other chooser notices.

**The migration**

- **FR-014**: A new, numbered migration step MUST remove `idle_lock_enabled`, `idle_lock_minutes` and `lock_on_screen_lock` from `collection_settings`, keep every other column and value, and the triggers that depend on the table, and leave no row pointing at a missing record (the migrations README's rules). Earlier steps MUST NOT change.
- **FR-015**: A database made by this version MUST have no lock columns, and nothing MUST read or write them: not opening, saving, restoring, upgrading, exporting, importing or the human-testing seed.
- **FR-016**: The step MUST be covered by a release-upgrade test that upgrades every stored release database through it. Its line in `released.txt` is added before the release candidate that ships it, as the repository's rule is for every step (`docs/development/data-layout.md`), not in the pull request that adds the step.
- **FR-017**: A change to the other settings in the row MUST still make a backup due, as it does today (003 FR-025).

**Amended earlier text**

- **FR-018**: 003 FR-013, FR-034, FR-037, FR-038, its Key Entities and its clarification about where the settings live get an italic "Amended by spec 043" note beside them. They are not rewritten.

### Key Entities

- **Lock settings** (new, one per computer): idle time and lock when the screen locks, in this computer's settings file. They replace the three values of the collection settings.
- **Collection settings** (existing, one per database): loses the three lock values. Backups, review periods and photo answers stay.
- **Chooser notice** (existing): gains one kind, for the move.

## Notice and release note

For the owner's approval. Plain and short.

**The notice** (in the chooser until dismissed):

> Locking is now a setting of this computer, not of each database. It locks after 10 minutes without use, at sleep, and when the screen locks where this computer reports it, for every database you open here. Locking choices stored in your databases are no longer used. To change this, open a database and choose Database settings.

**The release note:**

> Locking is now a setting of this computer and applies to every database opened on it. It starts at safer defaults: lock after 10 minutes without use, at sleep, and when the screen locks where the computer reports it. The idle time is 1, 2, 5, 10, 15 or 30 minutes, and locking can no longer be turned off. Choices saved in your databases are not carried over; the upgrade removes them from each database, and a database that has been upgraded needs this version to open.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a computer that never opens Database settings, an open database locks at 10 minutes without use, at sleep and, where reported, at a screen lock.
- **SC-002**: No stored value in any database, backup or export changes when, or whether, this computer locks.
- **SC-003**: Every database upgraded from a release database has no lock columns, and every other setting in its row, and every record, is as it was.
- **SC-004**: Changing a lock setting makes no backup due and writes nothing to the database file.
- **SC-005**: Opening and locking stay within the existing budgets (003: actions within 1 s): reading the settings is a read of the already-loaded file.

## Assumptions

- The lock does not need to survive a settings file that someone with write access to the computer account edits: it holds no secret, and that account can already use a saved passphrase (the threat model, 2026-11-23; `docs/attack-surface.md`).
- The settings stay in the Database settings dialog; they are not added to About or to the chooser.
- Every lock still keeps unsaved input as pending changes (003 FR-039), which is why a short list of idle times refuses little.

## Out of Scope

- Requiring the passphrase again after a chosen period: GitHub issue #446.
- Locking when HoploDex's window is minimised or loses focus.
- Showing or changing the lock settings in the chooser or About.
- Carrying a database's old values over (decided against, 2026-12-18).
- Any new limit: the idle times and the default are the owner's decided values.

## Relationship to Other Specs and Issues

- **003** (database protection): FR-013 (settings that belong to a computer), FR-034 to FR-038 (the locks) and the clarification that placed the settings in the database are amended by this spec.
- **009** (upgrade readiness): the step follows its rules (research.md §7, §11, §13); the older-version message is its FR-018.
- **041** (copy changes): its statement that database settings aren't exchanged (spec.md, "Database settings") stays true and now also holds for the lock.
- **Issue #446**: the periodic passphrase requirement is tracked there and is untouched.

## Clarifications

### Session 2026-12-18

The owner's answers, from the scout report's six questions, and what was unasked.

- Q: Where do the lock settings live? → A: One set for the computer, for every database opened there, in this computer's settings file.
- Q: What happens to values already stored in databases? → A: Nothing is carried over. Every computer starts at the defaults, with a one-time notice and a release note.
- Q: The idle time choices, and whether Off stays? → A: 1, 2, 5, 10, 15 and 30 minutes, no Off. The lock at sleep always happens.
- Q: The default idle time? → A: 10 minutes.
- Q: The default for locking when the screen locks? → A: On where the operating system reports screen locks, still switchable, and shown unavailable where it can't be detected.
- Q: Is the periodic passphrase requirement part of this? → A: No, it is issue #446.
- Q: Should the old columns stay in the database? → A: No. A new migration step removes them, and new databases don't get them.
- Unasked, taken as default: the settings move into the "This computer" group of Database settings, worded as applying to every database on this computer.
  _As built, accepted by the owner on 2026-12-19: Locking is its own section beside Documents, above the "This computer" heading (FR-009)._
- Unasked, taken as default in this spec (for the owner to judge): the choice is saved as soon as it is made, as "Documents" is, rather than with Save (FR-010); the notice is not shown on a new installation (FR-013); a time that is not a choice reads as the default (FR-002).

## Source Request

This feature was filed as GitHub issue #445, "Lock settings: make them a setting of this computer, with safer defaults".

**The issue, as filed:**

> ## Source Request
> 
> Make the desktop's lock settings more secure by default, and make them a setting of the computer instead of the database.
> 
> ## Decided
> 
> - **Where the settings live:** one set of lock settings per computer, applying to every database opened there. They move out of the database into this computer's settings file, alongside the other "This computer" settings.
> - **Existing values:** nothing is carried over from databases. Every computer starts at the new defaults, and a one-time notice (plus the release note) says locking is now a setting of this computer.
> - **Idle lock choices:** 1, 2, 5, 10, 15 or 30 minutes. No "Off". Locking at sleep always happens.
> - **Default idle time:** 10 minutes.
> - **Lock when the screen locks:** on by default where the operating system reports screen locks, still switchable. Where it can't be detected, the option is shown as unavailable.
> - **Settings dialog:** the Locking settings move into the "This computer" group of Database settings, worded as applying to every database on this computer.
> - **Remove the old storage:** a new database migration removes the lock columns from the database, since nothing reads them any more, and new databases no longer have them. Released migration files are not edited; the new step does the removal.
> 
> ## Out of scope
> 
> - A periodic "type the passphrase again" requirement: tracked separately.
> 

**The owner's decisions, 2026-12-18:**

> Desktop lock, all recommended plus file an issue for a new feature to add an option to require the passphrase every X period […] [issue #446]. Also I figure another database migration to remove the table(s) from the database since they're no longer used, and to not create them anymore either

The recommendations that stood: one set per computer; nothing carried over, with a one-time notice and a release note; idle choices 1, 2, 5, 10, 15 and 30 minutes with no Off; a default of 10 minutes; lock when the screen locks on by default where reported; the periodic passphrase requirement kept out.
