# Feature Specification: Linked Copies on the Desktop

**Created**: 2026-12-17

**Status**: Built in [pull request #447](https://github.com/exodious/HoploDex/pull/447)

**Input**: GitHub issue #442, "Work on a linked copy of a collection on a second computer (desktop screens)", over the core that [spec 041](../041-copy-changes/spec.md) built (issue #432, merged in #441). The issue and the owner's decisions are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Why

Someone who keeps their collection on two computers has two bad choices today. They can share one file, which both computers must reach and only one can open at a time, or they can copy the file about and lose whatever the other copy changed. Spec 041 built the part that makes this safe: each computer keeps its own copy, and the copies pass encrypted changes files to each other through a folder both can reach. It has no screens, so nothing in HoploDex can use it yet.

This feature is the other half: the screens, and the automatic exchange that puts the core to work. The owner's point (2026-12-16) is that the person should not have to approve every change on every computer. The app does the routine work and asks only when it needs a decision.

## Terms

- **Linked copy**: a collection that has been linked, so it records what changes in it and exchanges those changes with the other copies of the same collection. Each linked copy belongs to one computer's installation of HoploDex.
- **Exchange folder**: the folder, on a removable drive or a shared folder, that every linked copy reads changes from and writes changes to. It is chosen on each computer and is remembered on that computer only.
- **Exchange**: reading the other copies' waiting changes, applying them, and writing this copy's own.
- **Conflict**: the same field group of a record changed on two copies before either saw the other's change, to different values; or a change a record's save rules refuse. Defined by 041 FR-017, FR-018 and FR-020.
- **Notice**: a report that another copy was made, moved, removed or tampered with, which this copy must answer before it applies or writes anything else (041 FR-035, FR-036, FR-030, FR-039).
- **Status strip**: the message area on a linked collection's screens that says what needs attention.
- **What changed**: the list, shown after changes from other copies were applied, of the records that are new, changed or deleted.

## Clarifications

### Session 2026-12-17

Every question below was the owner's to answer. Questions 1 to 6 and 8 to 11 are decided (the owner took the recommended answers, 2026-12-18); **question 7 is decided too (way B)**. Questions 1 to 8 were raised with the owner while the work was first scoped; 9 to 11 came from this session's coverage scan. The markers in FR-007, FR-008, FR-009 and FR-019 point at questions 8, 1, 2 and 4.

- Q1: Should a conflict row show what each copy holds, and name a record only the other copy has? (FR-008) → A: **Decided: A.** A small core change adds a record label and, for a conflict, both values as text, built like restore's differences. The core change is part of this feature (spec 041 gets a one-line amendment) (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q2: Should a refused save name the change it refused, so it can be asked about like a conflict? (FR-009) → A: **Decided: A.** The core adds the item's key to the refusal's details. The core change is part of this feature (spec 041 gets a one-line amendment) (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q3: How often should a linked copy that is open look for a new file in the exchange folder? (FR-004) → A: **Decided: every 60 seconds, looking at file names only, with nothing read until the names change** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q4: What wording and placement for the status strip and the *what changed* summary? (FR-019) → A: **Decided: A.** A strip under the header, one message at a time, with the summary as a dialog (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q5: Should the *what changed* summary outlive the session? → A: **Decided: no. The summary is memory only** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q6: Should sleep and shutdown write unsent changes? (FR-011) → A: **Decided: no. Sleep and shutdown write nothing; the next quiet stretch, lock, close or open sends** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q7: Should the whole-copy compare (041 FR-024), the recovery when copies no longer match, get its screen in this feature? → A: **Decided: way B, build the screen now, guiding the person one step at a time** (the owner, 2026-12-18: "I think that question 7 on linked copies way B is fine so long as the app will guide the user without just hitting them with a wall of text.") The condition is FR-026; the steps are in [Detail for question 7](#detail-for-question-7).
- Q8: When a change arrives for a record whose form is open, should it wait until the form closes? (FR-007) → A: **Decided: wait. A change for a record whose form is open applies once the form closes** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q9: Should the Linked copies dialog have a manual *Exchange now* button, which the owner's decision of 2026-12-16 does not list? → A: **Decided: yes, the dialog has a manual *Exchange now* button** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q10: When a lock or close could not send changes because the folder was unreachable, should the next chooser show a notice? (FR-011) → A: **Decided: yes, one short chooser notice when a lock or close could not send** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)
- Q11: After *Move this copy here*, should the passphrase be asked once for the move and the open together? → A: **Decided: ask twice, once to move and once to open, each in the app's own dialog** (the owner, 2026-12-18: "I'll go with the recommended answers", given on condition that the spec process raised no new question and changed none of these; his later answer on questions 9 to 11 was "linked copies, 9-11 recommended".)

### Detail for question 7

**What it is.** Exchanging changes files keeps copies in step while every file arrives and every copy's numbering is intact. It cannot repair a copy that has fallen out of step for a reason the files can't carry back: an old backup of the collection file put back in place, a copy of the file made in a file manager and used, files lost for good (the person has given up on them), two copies that report they no longer hold the same records (`Mismatch`), or tampering (041 FR-029, FR-023). The core has one recovery for these, 041 FR-024: compare another copy's collection file with this one (as *Restore records* compares a backup), choose what to take, then make a new linked copy from the result and retire the other. A record only this copy holds stays; a record only the other holds can be taken; a record that differs is a choice. Nothing is deleted on its own.

**Decided: way B.** *Linked copies* gets *Compare with another copy…* on each problem row (and in the dialog's footer). It brings the other copy's collection file to this computer (the person picks it with the file chooser; the core opens a scratch copy of it) and lists the differences. The owner's condition is that the app guides the person without a wall of text, so it is one dialog of five short steps, each with a line or two of text (mockups in the issue's comment):

1. **What happened.** Which copy, and that sending changes can't fix it. Nothing is deleted from this copy. *Next*.
2. **Choose the file.** *Choose file…* with the app's file chooser; one line says the passphrase is asked next. *Next*.
3. **Passphrase.** The app's own passphrase window asks for the other copy's passphrase (never typed on the page); the dialog waits, with *Cancel*.
4. **Choose.** Each difference is a row with no default: *Keep mine* or *Take theirs* (*Leave it* or *Add it* for a record only the other copy has), with *Keep all mine* and *Take all theirs*. *Apply choices* stays off until every row has a choice. All or nothing.
5. **Next copy.** What was taken, and two lines saying to make a new linked copy from this one for that computer and then remove the old copy from the list. *Make a linked copy…* opens the usual form. The app does neither on its own.

It adds `compare_other_copy` and `apply_other_copy` commands, one dialog, FR-022 to FR-026, user story 7, about nine tests and one attack-surface note. It needs the passphrase typed to be the other copy's; a different one gives `PASSPHRASE_INCORRECT` as in restore. It changes nothing in 041.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Make a Linked Copy and Start Exchanging (Priority: P1)

A person with a collection on one computer wants to work on a copy of it on a second computer. From the Database menu they open *Linked copies* and choose *Make a linked copy*. They give this copy a name (the first time only) and the new copy a name, choose the exchange folder if they have not yet, and say where to save the new copy. They type the passphrase in the app's passphrase dialog. The app makes the copy and tells them to move it to the other computer, open it there and choose the same folder there.

**Why this priority**: nothing else exists without a linked copy.

**Independent Test**: Make a linked copy, open it as a second installation, choose the folder on both, and see that each lists the other in *Linked copies*.

**Acceptance Scenarios**:

1. **Given** an unlinked collection, **When** the person makes a linked copy, **Then** both copies exist, hold the same records, and the dialog says what to do next on the other computer.
2. **Given** another copy's changes are waiting and not yet applied, **When** the person tries to make a linked copy, **Then** it is refused with a plain message and an *Exchange now* button, and nothing is changed or written (041 FR-003).
3. **Given** a linked copy on its first open on a computer with no exchange folder chosen, **When** it opens, **Then** the status strip asks to choose one, and nothing is exchanged until it is chosen.
4. **Given** an unlinked collection, **When** it is opened, locked or closed, **Then** nothing about linking appears and nothing is written to any folder (041 acceptance criteria).

---

### User Story 2 - Changes Flow Both Ways Without Asking (Priority: P1)

Both computers use their copy as normal. Changes made on one arrive on the other with no prompt: when a copy is opened, when a new file arrives while it is open, and after a quiet stretch. A copy's own changes go out when it is closed, when it is locked and after a quiet stretch. Afterwards a summary lists what arrived: new records, changed records with what changed, and deleted records, each with the copy that sent it.

**Why this priority**: this is the feature's purpose, and the owner's decision of 2026-12-16 is that routine changes need no approval.

**Independent Test**: With two installations and one folder, add, edit and delete records on each, and see both end up with the same records, no prompt shown, and the summary naming each change.

**Acceptance Scenarios**:

1. **Given** the other copy added, changed and deleted records, **When** this copy opens, **Then** all three are applied without a prompt and the summary lists each, the deleted ones by name.
2. **Given** a collection is open, **When** a new file arrives in the folder, **Then** its changes are applied without a prompt and the screens show them.
3. **Given** the person saved a change and then did nothing for 5 minutes, **When** the quiet stretch ends, **Then** the change is written to the folder.
4. **Given** the person locks or closes the collection with unsent changes, **When** it locks or closes, **Then** the changes are written first, and an unreachable folder never stops the lock or close; a notice says the changes were not sent.
5. **Given** a record form is open, **When** a change to that record arrives, **Then** nothing is applied until the form is closed, so the form's save cannot silently overwrite it.
6. **Given** the summary is showing, **When** the person dismisses it, locks or closes, **Then** it is gone and was never written to the database, a file or the log.

---

### User Story 3 - Settle a Conflict (Priority: P1)

When the same field of a record was changed on both copies, or the app's save rules refuse an incoming change, the status strip says how many conflicts there are and that nothing from other copies applies until they are settled. The person keeps working. When ready, they open *Settle conflicts*, which lists each conflict by record and field with *Keep mine* or *Take theirs* and no choice preselected, and applies once every row has a choice.

**Why this priority**: without it a conflict would block the exchange for good.

**Independent Test**: Change the same field differently on both copies, see the strip, settle on either copy, and see both copies match and the other copy not asked again.

**Acceptance Scenarios**:

1. **Given** a conflict, **When** changes arrive, **Then** none of the incoming changes apply, the clean ones included, the strip shows the conflict count, and this copy's own changes are still written.
2. **Given** the *Settle conflicts* dialog, **When** a row has no choice, **Then** *Apply choices* is off.
3. **Given** a record changed here and deleted on the other copy, **When** it is settled, **Then** the person chooses to keep it or delete it; and for one changed there and deleted here, to bring it back or leave it deleted.
   _Amended 2026-12-19: the row does not yet say which copy deleted a record ([issue #453](https://github.com/exodious/HoploDex/issues/453))._
   _Amended 2026-12-21: it does: the deleting copy's side reads "Deleted", and the other side says what that copy hasn't seen ([issue #453](https://github.com/exodious/HoploDex/issues/453))._
4. **Given** the app's save rules would refuse an incoming change (for example the same make, model and serial number added on both), **When** it arrives, **Then** it is shown as a conflict with the rule's message, and *Keep mine* settles it.
5. **Given** choices are applied, **When** the other copy next reads, **Then** it takes the settlement without asking again, unless it settled the same conflict differently (041 decision 3).

---

### User Story 4 - Answer a Notice and Remove a Lost Copy (Priority: P2)

When another copy was made, moved, removed or found tampered with, the status strip says so and nothing is exchanged until the person answers. The *Notices* dialog says what happened, which copy did it, when that copy says it did it and when this copy first heard. The person accepts, removes the copy, or (for a new copy) removes it and the copy that made it. A person who has lost a computer can remove its copy from any other, after reading what removal cannot take back. After an accepted removal they are offered a passphrase change, now or later.

**Why this priority**: it is what keeps a lost or stolen copy from reading or changing the collection (041 FR-029).

**Independent Test**: Make a copy from copy A, see the notice on copy B, accept it, and see B write and apply again; remove a copy and see the removed copy's later files never applied.

**Acceptance Scenarios**:

1. **Given** a notice needs an answer, **When** the person has not answered, **Then** nothing from the copy it concerns is applied and nothing more is written, and no screen answers for them.
2. **Given** a removal, **When** the person confirms, **Then** the confirmation first lists what removal cannot take back (041 FR-031).
3. **Given** a name or date in a notice, **When** it is shown, **Then** it is shown as the text that copy wrote, said to be only what that copy claims, never as markup or a link.

---

### User Story 5 - Move a Copy to a New Computer (Priority: P2)

A linked copy opened on a computer it does not belong to is refused, as 041 FR-006 requires. For someone who has replaced their computer, the database chooser offers *Move this copy here*, after they confirm the copy is no longer used on any other computer and type the passphrase in the app's dialog. The other copies are asked to accept the move, and until they do the status strip says it is waiting.

**Why this priority**: without it a reinstalled or replaced computer loses its linked copy.

**Independent Test**: Try to open a linked copy as another installation, see it refused, move it, open it, and see the other copy's notice.

**Acceptance Scenarios**:

1. **Given** a linked copy of another computer, **When** it is opened, **Then** it is refused with no "open anyway".
2. **Given** the confirmation box is not ticked, **When** the person looks at *Move*, **Then** it is off.
3. **Given** the move is done, **When** the other copies have not yet accepted, **Then** the strip says the move is waiting to be accepted.

---

### User Story 6 - Unlink, and See What Has Gone Wrong (Priority: P3)

The person can unlink a copy, choosing to send their unsent changes first; if it is the last linked copy they are told every file of the link in the folder is securely deleted. *Linked copies* also shows each copy with when it was last heard from (so an absent copy is visible), the files that never arrived with a way to give up on one that is gone for good, files that were not read and why, and problems: copies that no longer match, a file number that went backwards, tampering.

**Why this priority**: it completes the life of a link and makes absent or broken copies visible.

**Independent Test**: Unlink with *send first* and see the changes in the folder; leave a copy absent and see its age and the removal offer.

**Acceptance Scenarios**:

1. **Given** the folder cannot be reached, **When** the person unlinks, **Then** it is refused and nothing changes; *Choose another folder* is offered.
2. **Given** a file that never arrived, **When** the person gives up on it after the warning, **Then** the files after it can apply.
3. **Given** copies that no longer match, **When** they are reported, **Then** the person is offered *Compare with another copy…* (US7), and nothing is changed on their behalf.

---

### User Story 7 - Compare with Another Copy When Copies No Longer Match (Priority: P3)

When *Linked copies* reports that copies no longer match, the person can choose *Compare with another copy…*. A dialog of five short steps guides them: what happened, choosing the other copy's file, its passphrase (in the app's own window), choosing what to keep for each difference, and finally making a new linked copy from the result. Each step has a line or two of text and one action, so the person is never shown a long explanation up front.

**Why this priority**: it is the only recovery when files cannot bring copies back in step (041 FR-024); without it the person must give up what only one copy holds.

**Independent Test**: Make two copies that differ without exchanging (put an old backup of one back), compare, choose per difference, and see this copy hold exactly what was chosen, nothing deleted that was not chosen, and no scratch copy left behind.

**Acceptance Scenarios**:

1. **Given** copies reported as not matching, **When** the person opens *Compare with another copy…*, **Then** step 1 says in a few lines what happened and that nothing is deleted from this copy, and *Next* is the one action.
2. **Given** step 2, **When** the person chooses the open collection's own file, or a file that is not a HoploDex collection, **Then** it is refused with a short message and they stay on the step.
3. **Given** step 3, **When** the passphrase is wrong, **Then** the app's window asks again under its field; **When** it is cancelled, **Then** the dialog returns to step 2 and nothing was read.
4. **Given** step 4, **When** any row has no choice, **Then** *Apply choices* is off; **When** every row has one, **Then** the choices apply all or nothing, and nothing the person did not choose is changed or deleted.
5. **Given** step 5, **When** the person chooses *Make a linked copy…*, **Then** the usual form opens; **When** they choose *Finish*, **Then** no copy has been removed or unlinked.
6. **Given** the dialog is closed at any step, or the app locks or stops, **Then** the scratch copy is securely deleted.

---

### Edge Cases

- The exchange folder is on a drive that is not connected: the strip says it cannot be reached and changes wait; there is no error dialog.
- A lock, close, sleep or shutdown arrives while an exchange is running: the exchange stops and saves nothing.
  _Amended 2026-12-26: making a linked copy stops too, until the new copy has passed its check, and the chooser says so; a stopped copy the others were already told of stays listed as Removed ([commands and the session](../../docs/architecture/commands-and-session.md#a-lock-during-a-passphrase-change-or-a-new-linked-copy))._
- A copy's name is very long or looks like markup: it is limited like a database name and shown as plain text.
- The same collection is opened by the other installation while this one is open: refused as 041 FR-006 requires.
- A person unlinks while changes are unsent and the folder is unreachable: the app refuses and says why, rather than losing changes.
- Many changes arrive at once at the 10,000-item scale: the page stays usable and the exchange does not block it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: *Linked copies* (Database menu) MUST hold everything about a link: this copy's name, the exchange folder, *Exchange now*, the list of copies, *Make a linked copy*, *Remove* for another copy, *Unlink this copy*, files that never arrived, files not read, and problems. An unlinked collection MUST show only an explanation and *Make a linked copy*.

  _Amended 2026-12-19: the *Made* and *Last moved* columns and the approved wording of the unlinked view are deferred ([issue #454](https://github.com/exodious/HoploDex/issues/454))._
  _Amended 2026-12-22: the list shows made by and when, first opened, last moved and last heard from, badges a left or removed copy, and leads to *Notices*, which lists openings and departures without buttons (#450, #454). An unlinked collection shows two paragraphs saying what linking is for._
- **FR-002**: The exchange folder MUST be chosen on each computer with the folder chooser, be remembered on that computer only, and never be stored in the collection or a changes file. A computer's settings saved by an older version MUST still load.
- **FR-003**: Clean incoming changes, deletes included, MUST apply without a prompt (owner, 2026-12-16, decisions 1 and 1a).
- **FR-004**: Changes MUST be read when a linked copy is opened and whenever a new file arrives while it is open (decision 2a), and written when it is closed, when it is locked and after a quiet stretch of 5 minutes with something saved since the last write.
- **FR-005**: While any conflict is unsettled, nothing from other copies MUST apply (decision 4a), a message MUST say so, work MUST go on, and this copy's own changes MUST still be written.
- **FR-006**: A change the app's save rules refuse MUST be treated as a conflict and asked about, with the rule's message (decision 3).
- **FR-007**: Incoming changes MUST NOT be applied while a record form or a dialog that saves records is open; they MUST apply once it closes. (decided, question 8) An explicit *Settle conflicts* or a take from another copy does not override this: `settle_conflicts` and `apply_other_copy` refuse with `OPERATION_IN_PROGRESS`, applying and losing nothing, until the form is closed. A cycle and a settle ask again just before the apply commits, and roll it back if a form has opened (the owner, 2026-12-19).
- **FR-008**: Each conflict row MUST show what this copy holds and what the other copy holds, and name the record. The core's change list gains a record label and, for a conflict, both values as text, a small change to 041's core that the owner approved (question 1).
  _Amended 2026-12-19: blank values for some field groups and rows without a serial number are deferred ([issue #453](https://github.com/exodious/HoploDex/issues/453))._
  _Amended 2026-12-21: every row has words for both copies, and a firearm or accessory is named with its serial number, in *Settle conflicts*, compare and *What changed*, one line per record there ([issue #453](https://github.com/exodious/HoploDex/issues/453))._
- **FR-009**: A refused change MUST be shown on the item it refused. The core's refusal gains the item's key in its details, a small change to 041's core that the owner approved (question 2). Every refused save names it, a delete, a mount and an added photo or document included (the owner, 2026-12-19).
- **FR-010**: A summary of what changed MUST list new, changed and deleted records with the copy that sent each, and MUST exist only in memory: dropped on dismissal, lock and close, and in no log line, file or database. A change held back because it points at a declined one is not listed (the owner, 2026-12-19).
- **FR-011**: A lock or close MUST write unsent changes first; an unreachable folder MUST never delay or block it, and a notice MUST say the changes were not sent. Sleep and shutdown MUST write nothing. So that a folder that hangs holds nothing up, what is done in it runs apart from the session, given up on after 3 seconds with no answer or 20 without progress, and at once on a stop (the owner, 2026-12-19).
  _Amended 2026-12-19: quitting the app waits up to 30 seconds for the exchange's background threads to finish (`EXIT_WAIT` in `session/mod.rs`), which the owner accepted; it fixes a crash at exit on macOS._
- **FR-012**: Every notice MUST be answered by the person before anything else is applied or written; no screen answers for them. A removal MUST first show what it cannot take back. After an accepted removal the person MUST be offered a passphrase change.
- **FR-013**: Making a linked copy MUST be refused while another copy's changes wait to be applied, with *Exchange now* offered (owner's earlier decision, option B; 041 FR-003).
- **FR-014**: *Move this copy here* MUST need a ticked confirmation and the passphrase typed in the app's own dialog; a linked copy of another computer MUST never be opened.
  _Amended 2026-12-30: a sleep, or a screen lock that locks, stops the move until the copy's keys change, and it says the file was not changed ([commands and the session](../../docs/architecture/commands-and-session.md#a-lock-during-a-restore-a-move-here-an-exchange-or-a-comparison))._
- **FR-015**: Unlinking MUST offer to send unsent changes first, MUST refuse an unreachable folder, and MUST say when it securely deletes every file of the link.
- **FR-016**: Names, dates and messages written by other copies MUST be shown as plain text, with nothing interpreted as markup or a link.
- **FR-017**: A copy's name MUST follow the database-name rule (120 characters, 200 bytes) and MUST never be taken from the computer.
- **FR-018**: Applied and replaced changes files MUST be deleted only by the core's secure delete; the desktop MUST delete no changes file itself (constitution: deleted means gone).
- **FR-019**: The status strip MUST show the most urgent of: a notice waiting, conflicts, no folder here, folder not reachable, a problem, a move waiting to be accepted, and what changed. An unlinked collection MUST show none. It is a strip under the header (decided, question 4). While *no folder here*, *folder not reachable*, *a problem* or *a move waiting* is shown, a summary not yet dismissed MUST stay reachable from a *What changed* button beside it.

  _Amended 2026-12-19: the approved strip wording is deferred ([issue #454](https://github.com/exodious/HoploDex/issues/454))._
  _Amended 2026-12-22: the strip says which question waits, counting waiting questions per copy; counts applied records once each over any number of applies, with their sender; offers *Try again* for an unreachable folder; and keeps its live region when it has nothing to say (#454). *Settle conflicts* says how many other changes apply with the choices and lists them, and applies none that wasn't shown. One exception is accepted: when the newer changes leave nothing to choose, *Settle* closes, they apply like any other and the strip lists them._
- **FR-020**: An unlinked collection MUST behave exactly as before: one shared file, the open marker, "open anyway", nothing recorded and nothing written to a folder.
- **FR-021**: Every new screen MUST follow the project's UI consistency rules (dialogs as forms with one primary button, the one Enter rule, native dialogs for passphrases) and join the screenshot walk.
- **FR-022**: *Compare with another copy…* MUST pick the other copy's file with the file chooser (never a path typed in the page), MUST ask for its passphrase in the app's own passphrase window, and MUST refuse the open collection's own file and a file that is not a HoploDex collection (`LINK_COPY_UNREADABLE`).

  _Amended 2026-12-19: asking before the two refusals is deferred ([issue #452](https://github.com/exodious/HoploDex/issues/452))._
  _Amended 2026-12-22: the open collection's own file, an unreadable one, one that isn't whole 4,096-byte pages and an unencrypted database are refused as the file is chosen, before the passphrase window (#452). What passes and is still no collection is found when it is opened._
- **FR-023**: The comparison MUST list every difference with no default choice; a record only the other copy holds MUST be added only by *Add it*, and nothing MUST be deleted from this copy.
- **FR-024**: Applying MUST be all-or-nothing and MUST need every notice answered first (the core's rule); the scratch copy MUST be securely deleted when the dialog closes, on lock, and when the app stops.
- **FR-025**: After the apply, the dialog MUST offer *Make a linked copy…* and MUST NOT remove or unlink any copy on its own.
- **FR-026**: The compare flow MUST guide the person one step at a time (what happened, choose the file, passphrase, choose per difference, make a linked copy), with a line or two of text per step and one main action, never one long explanation up front (the owner's condition for question 7).

  _Amended 2026-12-19: the bulk choices in step 4 are deferred ([issue #452](https://github.com/exodious/HoploDex/issues/452))._
  _Amended 2026-12-22: step 2 has *Back*, and step 4 has *Keep all mine* and *Take all theirs*, for the list and for each record (#452)._
- **FR-027**: The automatic exchange MUST NOT let a folder full of planted files hold up the app. Every scan of the exchange folder MUST read at most 1,000 files or 64 MB of headers and list at most 100,000 names, and say once, as one problem, that the folder holds too many files, and nothing that acts on the listing (tidying, re-keying, pruning) MAY be done from a listing cut short; a scan run by the automatic exchange MUST also read at most each writer's next 64 files, none below what is already applied, and open no file named for a writer that is neither this copy nor a known copy; MUST check for a stop (a lock, a close, a quit) at every file; MUST list at most 100 refused files and count the rest; and MUST NOT read a file again that it has already read, applied or refused, while its size and time are unchanged, since a finished file is written once (a file that could not be opened or read has not been read, and is tried again). What it has read is kept in memory only, with the open collection, so a lock, a close or a new launch starts with none (the owner, 2026-12-19: "it shouldn't re-read files it already read. These files are supposed to be write once anyway, so it shouldn't affect legitimate files and it would further limit the impact of malicious ones"; and: "I don't expect it to remember what it's already read between app launches"). This is the fourth small, additive change to 041's core, which the owner approved with the limits as proposed. Removing a copy, unlinking and giving up on a file go ahead over the limit, by names only: the removed copy's files are deleted by name, the send before an unlink writes its changes file, and tidying and re-keying wait for a write that can read the folder (the owner, 2026-12-19).

### Key Entities

- **Linked copy**: this collection's link state, name, and the other copies it knows, with when each was made, first opened, moved and last heard from (all from 041).
  _Amended 2026-12-19: showing when each copy was first opened and its state on the screens is deferred ([issue #450](https://github.com/exodious/HoploDex/issues/450))._
  _Amended 2026-12-19: the *Made* and *Last moved* columns are deferred ([issue #454](https://github.com/exodious/HoploDex/issues/454))._
  _Amended 2026-12-22: both are shown (FR-001)._
- **Exchange folder setting**: one path per recent database on this computer.
- **Conflict**: a record, a field group, what each side holds, and a choice.
- **Notice**: what happened, which copy did it, when it says and when first heard, and the answers allowed.
- **Comparison with another copy**: the differences between this collection and another copy's file, each with what both hold and a choice; held in memory with a scratch copy that is deleted when the dialog closes.
- **Summary**: a transient list of new, changed and deleted records and the copy that sent each.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With two computers using one folder, edits made on each end up identical on both with no prompt, and the summary names every change and delete.
- **SC-002**: No change on either copy is overwritten without a choice by the person; a conflict settled on one copy is not asked again on the other.
- **SC-003**: A lock or close with an unreachable folder finishes as it does today, and the person is told the changes were not sent.
- **SC-004**: A person making a linked copy needs no more than one screen of choices plus the passphrase dialog, and is told exactly what to do on the second computer.
- **SC-005**: A notice, a move or a removal is never accepted, answered or applied without the person's own action.
- **SC-006**: An unlinked collection behaves as before in every test of spec 003, and writes nothing to any folder.
- **SC-007**: At 10,000 firearms and 10,000 accessories, an exchange never blocks the page, and a settle, a summary and the folder check stay within the project's budgets (actions within 1 second).
  _Amended 2026-12-24: measured at this size for the desktop layer ([issue #451](https://github.com/exodious/HoploDex/issues/451)), each figure the middle of three, in a release build in a Linux dev container on an 8-CPU virtual machine with nothing else running on it; the collections of the two desktop tests carry a 200 KB photo per firearm and 1,000 documents of 100 KB, while the summary test uses 10,000 firearms and 10,000 accessories with no photos or documents, because naming a record reads none. **Settling 10 conflicts misses: 6.97 s on the original copy, 6.96 s on the second. A page's wait during an exchange of 1,000 changed records misses: 7.87 s on each copy.** The others are within 1 s: the status read (0.18 ms), the summary of 1,000 changed records (3.6 ms) and the changes folder check (0.95 ms)._
  _Amended 2026-12-24: a page may wait while an exchange runs, but for no more than 1 second, the limit for moving between pages ([issue #451](https://github.com/exodious/HoploDex/issues/451))._
  _Amended 2026-12-30: the match check compares saved content hashes and an exchange lets pages in between its steps ([issue #451](https://github.com/exodious/HoploDex/issues/451)); how in [commands and session](../../docs/architecture/commands-and-session.md). Both misses are now within 1 s, measured the same way: settling 10 conflicts 0.60 s on the original copy and 0.59 s on the second, the longest page wait 0.74 s on each._
- **SC-008**: A summary's record names appear in no database, file or log.
- **SC-009**: Each step of the compare flow shows no more than about 40 words of explanation plus its controls, and a person who has never seen it reaches the end without leaving the dialog (an E2E journey and the text length are tested).

  _Amended 2026-12-22: the approved wording of step 5 is 47 words (48 with no copy named), so its limit is 50._

## Assumptions

- The core of spec 041 is used as merged, except for the two small changes the owner approved (questions 1 and 2, FR-008 and FR-009), each recorded in 041 as a one-line amendment.
- No new database migration: the exchange folder lives in the computer's own settings and the summary lives in memory.
  _Amended 2026-12-30: the core also changed for SC-007, adding saved content hashes and the step `0018_content_digests` ([issue #451](https://github.com/exodious/HoploDex/issues/451)); see [database](../../docs/architecture/database.md)._
- A quiet stretch is 5 minutes after the last saved change (decision 2a).
- The folder is looked at for new files about once a minute while a linked copy is open; the interval is the owner's answer to question 3.
- Sleep and shutdown write nothing, since their close does no slow work; the next quiet stretch, lock, close or open sends (question 6).
- The summary does not outlive the session (question 5).

## Out of Scope

- A kept history of exchanged changes.
- Database settings and unsaved form edits: only records and what belongs to them are exchanged (041).
- Changing the core beyond the two small changes of questions 1 and 2.

## Relationship to Other Specs and Issues

- **041** (core): every behavior of linking, files, compare, apply, notices, keys and removal. This feature adds only screens and timing; it amends 041 only if questions 1 and 2 are answered yes.
- **003** (databases): unlinked collections, the open marker, "open anyway", locking, closing and backups are unchanged; a lock and a close gain the write in FR-011.
- **031** (restore records): the field-group labels.
- **035** and **036** (bulk edit, audit mode): unchanged; their saves are recorded like any other when the collection is linked.
- **#442**: this feature. **#432**: the core.

## Source Request

Filed as GitHub issue #442, "Work on a linked copy of a collection on a second computer (desktop screens)", over the core merged as #441 (issue #432). The issue, as filed:

> Add the desktop screens and commands over the linked-copies core (#432, merged in #441), so someone who works on their collection on two computers can link a copy, exchange changes through a folder both reach, and settle conflicts.
>
> This covers desktop-to-desktop linking:
>
> - Make a linked copy, choose the exchange folder on each computer, and see the list of copies.
> - Exchange changes automatically: clean changes (deletes included) apply without asking and are listed in a "what changed" summary; the user is asked only for a conflict, a change the app's save rules refuse, and a notice (a new copy, a move, a removal).
> - Read changes on open and when a new file arrives while open; write them on close, on lock and after a quiet stretch (5 minutes) while open.
> - While a conflict is unsettled, nothing from other copies applies; a banner says so and work goes on.
> - Settle conflicts per field group, on either copy.
> - Move a linked copy to a new computer from the database chooser, unlink, and remove a lost copy.
> - A linked copy belongs to one installation and is never opened as the same file by another. The shared file with the open marker and "open anyway" stays for unlinked collections.
>
> No new migration is expected. `docs/attack-surface.md` and the per-PR security review are part of the work.
>
> The spec and its open questions are in the first comment.

**The owner's decisions:**

- 2026-12-12: linking two desktop installations is a real desktop feature, so this covers desktop-to-desktop linking. A linked copy belongs to one installation and is never opened as the same file by another; the shared file with the open marker and "open anyway" stays for unlinked collections.
- 2026-12-16, on the exchange: "at present it sounds like every sync change will have to be approved by the user per device. I was thinking it should only do that when it needs a decision from the user, like when there's a conflict or for approving a new copy of the database to sync with". Decided the same day ("linked copies, recommended"):
  1. Clean incoming changes apply automatically; the user is asked only for conflicts and for notices (a new copy, a move, a removal).
  2. (1a) Deletes from another copy apply automatically and are listed in a "what changed" summary afterwards.
  3. (2a) Read on open and whenever a new file arrives while open; write on close, on lock, and after a quiet stretch while open, 5 minutes as proposed.
  4. (3) A change the app's save rules refuse is treated like a conflict and asked.
  5. (4a) While a conflict is unsettled nothing applies (the core's all-or-nothing apply); a banner says there is a conflict to settle and work continues.
  6. No core change is needed.
- Earlier, on the new-copy rule (option B): keep refusing a new copy while waiting changes are unapplied (041 FR-003).
