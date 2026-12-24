# Feature Specification: Restore Individual Records from Backups

**Feature Branch**: `fm/hoplodex-030-restore-records`

**Created**: 2026-12-01

**Status**: Final, with the owner's decisions of 2026-12-01 in

**Input**: GitHub issue #30, "Restore individual records from backups".

## Source Request

From issue #30 (opened 2026-09-28), verbatim:

> users should be able to revert changes to a record by retrieving its old data from a backup. The app should provide a button to restore individual records from the backup databases, including fields, photos, and documents. The user should be shown the differences and they can choose what to restore. If a firearm record was scheduled on an insurance policy that only exists in the backup and if that insurance policy in the backup is still active according to the dates, the user should be asked what to do. They can either restore the firearm and ignore the insurance policy, or they can also restore that insurance policy. The restore from backup also needs to apply to insurance policies. Basically the entire constitutional or existing requirements issue about delete really means delete is sidestepped because it is pulling the information from a backup database. The restore functionality needs to be able to open multiple backups in case what the user wants isn't in the most recent backup. This feature might share some implementation with the next feature about import from other hoplodex databases.

The issue's "Notes for the spec" add: the mechanism is shared with #31 (import records from other HoploDex databases); a backup is encrypted with the passphrase the database had when it was made; the second connection is read-only, never takes the file's exclusive lock away from anything and never writes to the backup; the user may need to look further back than the most recent backup; the spec says how restoring from a backup fits constitution V; and restoring a firearm that was scheduled on a policy that exists only in the backup, and is still active by its dates, asks whether to restore the policy too, while policies can also be restored on their own.

## What is true today

Checked in the code on 2026-12-01.

- A backup is a whole copy of the database file (003 FR-025): same format, same database identity, its own passphrase (the one in use when it was made, 003 FR-029). The only restore today replaces the whole database (003 FR-028).
- Every firearm, accessory, insurance policy, photo and document has a hidden identifier, set when it is created and never changed, since 0.1.0 (009 FR-001). So the same record in a backup and in the database can be told with certainty, whatever has been renamed or edited.
- Photos and documents are never edited after they are added: each is either present or not. The only photo choice that changes is which one is the record's main photo.
- A backup made by an earlier version can have an older data layout.
- Deleting a record removes it from the database and leaves no trace that it existed (constitution V). Backups made before still hold it, which the backup settings already say (003 FR-029).

## Clarifications

### Session 2026-12-01

The owner answered the fifteen choices put to them. Their words, verbatim:

> Backup decisions: 3B, I disagree with the characterization that it expands the scope of what it was saved for. Unless and until the user changes their passphrase and if they've chosen to save it, then that same passphrase can still open any old file anyway. 4B (recommended) but be on the watch for issues that come up during locking. 14A if "offered" means it asks if you want to remount it. 1 - restoring changes from a backup for a record still in the current database should start from that record's page, not the collection etc views. Restoring deleted records should start from the database menu.

The brief that set the work adds: "Every other question (2, 5 to 13, 15): the recommended option." Each answer, with the text of the option chosen as it was put to them:

- **1 (where it starts), the owner's own answer, replacing A or B.** Options were: "A (recommended): as drawn. 'Restore from backup…' on each firearm, accessory and policy page, plus 'Restore records from a backup…' in the Database menu, which also reaches deleted records. The whole-database item keeps its name." and "B: the same, but the page button says 'Compare with backup…', so a disposed record doesn't show two 'Restore' buttons side by side." The owner's answer: "restoring changes from a backup for a record still in the current database should start from that record's page, not the collection etc views. Restoring deleted records should start from the database menu." Applied (FR-001, FR-009): changes to a record or policy still in the database start only from its page, never from the Collection, Accessories or another list; deleted ones start only from the Database menu, whose list shows deleted records only.
- **2: B.** "those, plus 'Choose another backup file…', accepted only if it is a backup or copy of *this* database. This covers backups left at an old folder or kept on a USB drive. Any other database is refused (that's #31)."
- **3: B.** "try the saved passphrase first and ask only if it doesn't open the backup. Less typing, but the saved passphrase then opens more than you saved it for." The owner's reasoning, which replaces the option's last clause: "I disagree with the characterization that it expands the scope of what it was saved for. Unless and until the user changes their passphrase and if they've chosen to save it, then that same passphrase can still open any old file anyway." The passphrase is still only ever typed in the native dialog and wiped once the backup is open (FR-003).
- **4: B ("(recommended)").** "compare with one at a time, but each stays open until you close the restore window. Switching back doesn't ask again. Locking, closing or switching databases closes them all. The passphrases themselves are never kept." The owner asks to be on the watch for issues that come up during locking: FR-029 says what happens in each case.
- **5: A.** "a table (Field, Now, In the backup) with a checkbox per row. Nothing is ticked at first, and there is a 'Choose all' button. It's compact."
- **6: A.** "fields that a save rule ties together are one row." (the groups are in FR-010). "A restored value keeps the **backup's** 'updated' date, not today's."
- **7: A.** "restore only adds back what's missing now (and can set the main photo). Things added since stay, and you delete them the usual way. A restore then can never destroy a photo or document."
- **8: A, with the list of deleted records only (from 1).** "it comes back as the same record, with all its fields, past dispositions and original creation date. Its photos and documents are ticked, and you can untick any. If its nickname is taken, you give another or none. If an active firearm now has its make, model and serial number (say you typed it in again), the restore is refused and names that record." The option's last sentence, that the list shows records "changed" too, does not apply: see 1.
- **9: A.** "one record or policy at a time. Afterwards you're back at the list with the backup still open."
- **10: A.** "a confirmation naming what gets replaced, with no extra backup. An extra backup per restore would push older backups out of the 'number kept'."
- **11: A.** "asked in the comparison itself. Restore stays unavailable until you answer."
- **12: A.** "any policy that hasn't ended (end date today or later), including one that starts in the future, such as a renewal."
- **13: A.** "also offer the records it covered in the backup that still exist and aren't on it now, with the backup's amounts. Unscheduled ones start ticked; ones now on another policy start unticked."
- **14: A.** "offered when the other record still exists. 'Mounted on' is a choice like any field. For a deleted record, it can also take back the items that were mounted on it. Those that aren't mounted anywhere now start ticked; those now on another host start unticked." The owner's condition: "if 'offered' means it asks if you want to remount it." It does: remounting is always an explicit choice the user makes in the window, never automatic (FR-013).
- **15: A.** "no constitution amendment; the spec states how this fits." See FR-026.

### Session 2026-12-02

The limit on backups open at once was put to the owner as a decision (the plan had chosen eight and refused a ninth). Their answer, verbatim: "1 c but limit it to no more than 5 open at a time." Option c was: no cap that refuses; opening one more closes the one used least recently, and opening it again asks for its passphrase again (trying the saved one first). FR-006 now says so.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Put a changed record back (Priority: P1)

A collector sees that a record's notes were overwritten and a receipt was removed last week. From the record's page they open a backup, see what differs between the record now and in the backup, choose the notes and the receipt, and restore them. Everything else stays as it is.

**Why this priority**: It is the request's first sentence, and the comparison and choosing that every other story uses.

**Independent Test**: Change fields, delete a photo and a document, restore chosen ones from a backup made before, and check the record and the backup file.

**Acceptance Scenarios**:

1. **Given** a record changed since a backup, **When** the user opens that backup from the record's page and gives its passphrase, **Then** only what differs is listed, each with its value now and in the backup, and nothing is chosen.
2. **Given** that comparison, **When** the user chooses some of the differences and restores, **Then** exactly those take the backup's values and everything else keeps its current value.
3. **Given** a photo or document removed since the backup, **When** the user chooses it and restores, **Then** it is back on the record with the same content, name and date added.
4. **Given** a photo or document added since the backup, **When** the user restores anything, **Then** it stays.
5. **Given** a choice that the save rules refuse (a serial number another active firearm of the same make and model now has), **When** the user restores, **Then** nothing is changed and the clash is named.

---

### User Story 2 - Bring back a deleted record (Priority: P1)

A collector deleted the wrong rifle. They open the Database menu, choose to restore records from a backup, see the rifle listed as deleted since that backup, and restore it with its photos and documents.

**Why this priority**: A deletion can't be undone any other way short of replacing the whole database.

**Independent Test**: Delete a firearm and an accessory that have photos, documents, a mount and past dispositions, restore each, and compare with what was deleted.

**Acceptance Scenarios**:

1. **Given** a backup that holds records the database no longer has, **When** the user opens it, **Then** those are listed as deleted since the backup.
2. **Given** a deleted record, **When** the user restores it, **Then** it returns as the same record, with its fields, past dispositions, main photo, and the photos and documents the user left chosen.
3. **Given** a deleted record whose nickname another active firearm now uses, **When** the user restores it, **Then** they are asked for another nickname, or none, before it is saved.
4. **Given** a deleted firearm whose make, model and serial number an active firearm now has, **When** the user tries to restore it, **Then** it is refused, naming that firearm.

---

### User Story 3 - Look further back (Priority: P2)

The newest backup already has the mistake. The collector looks in an older one, which was made before they changed the passphrase, and restores from it.

**Why this priority**: Without it a mistake older than the last backup can't be undone.

**Independent Test**: Make several backups across a passphrase change and restore a value only the oldest holds; lock the database with backups open and check that none stays open.

**Acceptance Scenarios**:

1. **Given** several backups, **When** the user chooses to restore records, **Then** all the database's backups are listed newest first, with their dates and sizes.
2. **Given** a comparison with one backup, **When** the user chooses another, **Then** that backup's passphrase is asked for if it isn't open yet, and the comparison is with it.
3. **Given** a backup made before the passphrase was changed, **When** the saved passphrase doesn't open it and the user gives the passphrase of that time, **Then** it opens; the database's own passphrase is not changed by anything restored.
4. **Given** a saved passphrase that opens the backup, **When** the user opens it, **Then** no passphrase is asked for.
5. **Given** backups that are open, **When** the database locks (idle, manual, screen lock) and is unlocked again, **Then** they are all closed, any temporary copy is gone, no comparison is shown, and opening one asks again as the first time did.
6. **Given** a wrong passphrase, **When** it is entered, **Then** the passphrase dialog says so and asks again, and nothing else happens.
7. **Given** a backup that doesn't hold the record, or in which nothing differs, **When** it opens, **Then** that is said, and another backup can be chosen.
8. **Given** a file that is damaged, isn't a backup of this database, or was made by a newer version, **When** the user tries to open it, **Then** it is refused with the reason and the database is unaffected.

---

### User Story 4 - Decide about a policy that is gone (Priority: P2)

A restored firearm was scheduled on a policy that has since been deleted but has not ended. The collector is asked whether to restore the policy too, or the firearm without it.

**Why this priority**: Restoring the record alone would silently change how it is insured.

**Independent Test**: Delete a policy and a firearm scheduled on it, restore the firearm and answer each way.

**Acceptance Scenarios**:

1. **Given** a record to be restored whose coverage in the backup is on a policy the database no longer has, and that policy has not ended, **When** the user restores it, **Then** they must choose between restoring the record only (it comes back unscheduled) and also restoring the policy; neither is chosen for them.
2. **Given** that question, **When** they also restore the policy, **Then** the policy returns with its fields and documents, and the record is scheduled on it with the backup's amount, all in one step.
3. **Given** the policy in the backup has ended, **When** the record is restored, **Then** nothing is asked; it comes back unscheduled and this is said.
4. **Given** the policy still exists in the database, **When** the record's coverage is restored, **Then** it is scheduled on that policy with the backup's amount and nothing is asked.
5. **Given** a policy that can't be restored (its name is used by another policy now, or it has unscheduled coverage and its dates overlap another's), **When** the question is asked, **Then** restoring the policy is unavailable and says why.

---

### User Story 5 - Restore an insurance policy on its own (Priority: P3)

A collector changed a policy's limit and agent by mistake, or deleted a policy. They restore it from a backup, and for a deleted one choose which of the records it covered then to schedule on it again.

**Why this priority**: The request applies restore to policies, and records are useful without it.

**Independent Test**: Change a policy and delete another; restore each, with their documents.

**Acceptance Scenarios**:

1. **Given** a policy changed since a backup, **When** the user restores from its page, **Then** differences in its fields and documents are listed and chosen as a record's are.
2. **Given** a deleted policy, **When** the user restores it from a backup, **Then** it returns as the same policy with its documents.
3. **Given** records that were scheduled on it in the backup and still exist, **When** it is restored, **Then** they are listed with their amounts and the user chooses which to schedule on it again; those on another policy now start unchosen and say so.

---

### Edge Cases

- The database is locked (idle, by the user, screen lock), closed or switched, or the computer sleeps, while a backup is open or a comparison is being built or applied: FR-029. Every backup is closed, every temporary copy deleted, nothing chosen is kept, and nothing is half restored.
- A restore fails part way (disk full, a value the rules refuse): nothing of it is kept.
- The chosen file is the open database itself, or another name for it: refused before it is read.
- The backup is open in another running HoploDex as a database: reported as in use.
- The backup is removed (rotation on another computer, deleted outside the app) while it is open: what can't be read is reported and nothing is half restored.
- A record in the backup has a value that newer entry rules would refuse (a longer make): it is restored as it was, as an edit that leaves it alone would keep it.
- A record deleted and then typed in again is a different record: the backup's shows as deleted, and restoring it is subject to the same uniqueness rules as any new record.
- Restoring would pass a record's 50-photo, 50-document or 1 GiB limit: refused, saying which.
- A record that was mounted on one now deleted: the mount is offered only when the other record exists.

## Requirements *(mandatory)*

### Functional Requirements

**Opening a backup**

- **FR-001**: A firearm's, an accessory's and an insurance policy's page MUST offer restoring changes to that one from a backup. That is the only place changes to a record or policy still in the database are restored from: the Collection, Accessories, Insurance and other lists MUST NOT offer it. Records and policies deleted since a backup are restored only from the Database menu, which MUST offer restoring them from a backup.
- **FR-002**: The user MUST be able to choose any of the database's backups at its backup location, listed newest first with date and size, or choose another file ("Choose another backup file…") that is a backup or copy of this database. A file of any other database MUST be refused.
- **FR-003**: A backup MUST first be tried with the database's saved passphrase, when the user has chosen to save it, and only if that does not open it asked for. The passphrase asked for is the backup's own, typed in the application's native passphrase dialog. Every passphrase MUST be handled as 003 FR-007 requires: never shown to the page, logged or stored by this feature, and wiped once the backup is open. A wrong guess with the saved passphrase MUST NOT count against or be shown as the user's wrong entry.
  _Amended by [spec 044](../044-passphrase-period/spec.md): a saved passphrase whose chosen period has run out is not tried; the passphrase is asked for._
- **FR-004**: A backup MUST only ever be read. Nothing the application does while restoring may change the file, take another program's lock on it, or take or weaken the open database's own lock. The open database's own file MUST be refused as a source.
- **FR-005**: A backup in an older data layout MUST be readable without being changed. Any copy made to read it MUST be encrypted as the backup is and securely deleted when the backup is closed, and at the next start of the application if it was killed.
- **FR-006**: The user MUST be able to look in another backup without leaving the restore, one comparison at a time. Backups opened stay open until the restore is closed, so going back to one does not ask for its passphrase again, and every one MUST be closed, and any copy deleted, when the restore is closed or the database is locked, closed or switched. No passphrase is kept to make that possible. At most five backups are open at once (the owner's choice): opening a sixth closes the one used least recently, and is never refused. Opening a closed one again tries the saved passphrase first, then asks, as any open does, and the window says that one was closed.
- **FR-029**: When the database locks, by idle time, by the user, or by the screen locking or the computer sleeping (003 FR-034 and its sessions), while a restore is open: the screen locking closes the open backups even when the database's setting keeps it open, as it drops a held backup check today (003 FR-007), and the restore window then says so and offers to open them again. Otherwise: every open backup is closed, every temporary upgraded copy is securely deleted, the restore window closes with its choices, and the user is shown the usual locked screen with nothing of the comparison. A lock arriving during a comparison being built is not delayed by it, and nothing it was building is shown after unlocking. A lock arriving during the apply MUST NOT cut it in half: the apply either has finished, with all of what was chosen saved, or not saved at all, and the backup is closed either way. Unlocking never resumes a restore or restores a backup; the user starts again. A temporary copy left by a killed application is deleted at the next start of the application.
  _Amended by [spec 043](../043-lock-per-computer/spec.md): whether a screen lock locks is this computer's setting, not the database's._
- **FR-007**: A file that is missing, damaged, not a HoploDex database, from a newer version, in use, or not this database's MUST be refused with the reason, leaving the open database unaffected.

**Comparing and choosing**

- **FR-008**: Records and policies MUST be matched between the backup and the database by their hidden identifiers, never by name or serial number.
- **FR-009**: The restore from the Database menu MUST list what the backup holds that the database no longer has (deleted since), for firearms, accessories and policies. Records that only differ are not listed there: they are compared from their own pages (FR-001). What was added since is not listed.
- **FR-010**: A comparison MUST show only what differs, each with its value now and in the backup, in the record page's words. Fields that a save rule ties together MUST be one choice: serial number with "no serial number"; type with action, barrel length and capacity where the type changes which apply; origin with its country, importer and original markings; registration with its details; status with disposition; estimated value with the day it was updated; coverage with its scheduled amount; and a policy's start and end dates, which its save rule orders.
- **FR-011**: Nothing is chosen until the user chooses it, with one control to choose every difference.
- **FR-012**: Photos and documents present only in the backup MUST be shown (photos as pictures, documents by name, date and size) and be choosable one by one. Those present only now are shown as staying, and restoring MUST NOT remove them. The main photo is a choice when it differs.
- **FR-013**: "Mounted on" MUST be a choice when it differs and the other record exists. A deleted record MUST also offer to take back the records that were mounted on it and still exist and are active, those mounted nowhere now chosen at first and those on another host not (a disposed item is in no mount, so it is not offered: `set_mount` would refuse it and fail the whole restore). Remounting is always an explicit choice the user makes in the window, with the host named, and is never done automatically: restoring never mounts or unmounts a record that is not chosen, nor moves one off its current host unless the user chooses it by name.

**Restoring**

- **FR-014**: A restore MUST save through the same rules as editing, adding and import, apart from entry rules that an unchanged older value is already excused from. It MUST be all or nothing.
- **FR-015**: A restore that replaces current values MUST be confirmed with the application's standard destructive-action confirmation, naming the record and what is replaced. No extra backup is made first.
- **FR-016**: A deleted record or policy MUST be restored as the same one (the same hidden identifier, and the same for its photos and documents), with the date it was first created, its past dispositions, and the photos and documents left chosen (all are chosen at first). Its other fields are not chosen one by one.
  _Amended by [spec 029](../029-storage-locations/spec.md): a deleted record or policy comes back in the storage location whose permanent uid it had, else in none (029 FR-016)._
- **FR-017**: A restored record whose nickname an active firearm now has MUST ask for another nickname or none. One whose make, model and serial number an active firearm now has (001 FR-032) MUST be refused, naming it.
- **FR-018**: One record or policy is restored at a time; afterwards the list returns with the backup still open.
- **FR-019**: Restoring MUST NOT change the backup, any other backup, or the database's passphrase, settings or backup settings.
- **FR-020**: A restore is a change to the collection: it makes a backup due, and its records are searchable and counted as any other.

**Insurance**

- **FR-021**: When what is being restored schedules a record on a policy the database no longer has, and that policy has not ended on the day of the restore, the user MUST be asked to choose between restoring without it (the record is unscheduled) and also restoring the policy, with neither chosen for them. This applies to a deleted record and to the coverage choice of a changed one.
- **FR-022**: When that policy has ended, nothing is asked: the record is restored unscheduled, and the comparison says so.
- **FR-023**: When restoring the policy is not allowed by the policy rules (name in use, unscheduled-coverage overlap), that choice MUST be unavailable with the reason.
- **FR-024**: A policy restored along with a record MUST come back with its fields and documents. Other records are not scheduled by it.
  _Amended by [spec 029](../029-storage-locations/spec.md): a restored policy applies at the locations whose uids it had, those that are gone left out (029 FR-016)._
- **FR-025**: A policy MUST be restorable on its own, changed or deleted, its fields and documents chosen as a record's are. Records scheduled on it in the backup that exist now and are not scheduled on it MUST be listed with the backup's amounts for the user to choose, those unscheduled now chosen at first and those on another policy not.

**Privacy and performance**

- **FR-026**: Deleting MUST behave exactly as before: no record of deleted items is kept for restoring, and "deleted" means only that the backup holds something the database does not. Restoring reads from a file the user keeps and was told holds deleted records (003 FR-029).
- **FR-027**: A log line MUST hold nothing from a record, a backup's name or path beyond its shape, or a passphrase (013 FR-016).
- **FR-028**: Opening a backup and restoring MUST NOT block the window; whatever can take over a second shows progress, doesn't count as idle time (003 FR-034), and is stopped safely by a lock or sleep.

### Key Entities

- **Backup source**: a backup opened for reading during a restore. It exists only while the restore is open in the database's session, and is never saved.
- **Difference**: one choice in a comparison: a field or a group of tied fields, a photo, a document, the main photo, a mount, or a policy's schedule of a record.

## Success Criteria *(mandatory)*

- **SC-001**: After a restore, every chosen item equals the backup's, byte for byte for photos and documents, and every other item of the collection is unchanged.
- **SC-002**: Across every test, the backup file's bytes and modification time are the same after as before.
- **SC-003**: A collector can bring back a record deleted since the newest backup in under a minute, passphrase included.
- **SC-004**: With 10,000 records in both, the list of deleted and changed records appears within 1 second of the backup opening (apart from deriving its key and copying an older layout, which show progress), and opening a comparison or restoring a record with no large attachments completes within 1 second.
- **SC-005**: A refused or interrupted restore leaves the collection exactly as it was.

## Assumptions

- "Records" are firearms and accessories (006 treats them alike) and insurance policies, as the request asks.
- Restoring needs the database open. A database that doesn't open is restored whole, as today (003 FR-028).
- The fixed lists (firearm types, actions, registration classes, accessory kinds) are the same in a database and its backups; no version has let a user change them.
- Collection settings are not records and are not restored here.
- Importing from other databases is #31 and is not built here.
