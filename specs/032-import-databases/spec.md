# Feature Specification: Import Records from Other HoploDex Databases

**Feature Branch**: `fm/hoplodex-031-import-databases`

**Created**: 2026-12-02

**Status**: Final for implementation. The owner answered the eight product decisions and then the redesigned selection screen (both 2026-12-02, Clarifications); nothing is pending.

**Input**: GitHub issue #31, "Import records from other HoploDex databases".

## Source Request

From issue #31, verbatim:

> users should be able to import (copy, or move) records from other hoplodex databases, not just spreadsheets. This may not be a very common use case, but it exists nonetheless. If not for the previous feature about restoring from backups then this feature might not be worth implementing by itself, but it doesn't sound like a big stretch to have both features if either one was implemented.

The issue was moved into 0.2.0 by the owner: "pull in the 0.3.0 items to 0.2.0 and add them to the queue". Spec 031 (restore individual records from a backup, merged in #318) built the mechanism this shares: a read-only second source opened beside the open database, a comparison of its records with the collection, and an apply through the save rules in one transaction (031 plan.md "What #31 would add").

## What is true today

Checked in the code on 2026-12-02.

- The only ways to bring records in are a spreadsheet (001, 006, 016, 018, 028) and, from a backup of the *same* database, 031. 031 refuses any file that is not this database's (031 FR-002, FR-007).
- A database is one encrypted file with its own passphrase and its own hidden database identifier. Opening one beside the open one reads a second key and a second file; 031's source does exactly that, read-only (031 FR-004).
- Every record, photo, document and policy has a hidden identifier, set when it is created (009 FR-001). A spreadsheet row that carries one keeps it on a new record (006 FR-022), so a record that traveled between databases by spreadsheet is the same record in both.
- The spreadsheet import matches a row to an existing record by its identifier first and otherwise by make, model and serial number, ignoring case and spacing, with a year-of-manufacture exception (001 FR-026, 002 FR-008); a match is a conflict the user resolves as Keep existing, Replace existing or Add as new, and "Add as new" is withheld where 001 FR-032 forbids a duplicate (006, 016). Policies match by identifier, then by name (016 FR-009).
- A spreadsheet carries no photos, documents or coverage amounts apart from the policy a row names; a database carries all of them (031 FR-012, FR-021).
- A saved passphrase is kept per database, under the database's identifier, and the recent-databases list remembers, per file path, that one was saved (003 FR-017).
- A database made by an earlier version has an older data layout; 031 reads such a backup through a temporary encrypted copy that is upgraded and securely deleted.

## Clarifications

### Session 2026-12-02

The owner's answers, verbatim (relayed by Firstmate):

> Import decisions: 1B but I like that third screenshot where the user can choose other databases known to the app but also have a button to choose another database. 2A. 3A. 4A. 5A. 6A. 7A. 8A.
>
> I don't really like the UI mocked up for how imports are selected; I don't see a search box for instance - it looks very cumbersome for importing from another large database with lots of records. Maybe take some inspiration from the add to location screen?

How the answers were read (Firstmate's note): 1B is the toolbar's Import dialog with a first choice, "Spreadsheet files / Another HoploDex database", not a Database menu item; "that third screenshot" is the choose-a-database window (the list of databases this computer has opened plus "Choose another database file…"), kept. 2A is copy only: Move is left out of this spec entirely, noted as a possible follow-up, with nothing built for it, no move-specific locking and no delete code. The selection screen is redesigned on the Add to location dialog (`src/features/locations/AddToLocationDialog.tsx`, in pull request 320): a search box (make, model, serial number), a checklist with "Select all shown", rows that can't be chosen shown disabled with the reason, a count on the button, the per-match choice, mounted items and policies fitted into that shape, reusing that dialog's components. Any row cap or page size is the owner's call and is asked, not chosen.

Each decision as it was put to the owner (the option chosen first):

- **Q1. Where does importing from a database start?** Chosen **B**: "the toolbar's Import dialog gets a first choice, \"Spreadsheet files / Another HoploDex database\"." (Not A: "\"Import records from another database…\" in the Database menu, beside \"Restore records from a backup…\"; the spreadsheet Import dialog gets one line saying where it is.") The first window lists the other databases this computer has opened (name, last opened, whether a passphrase is saved) and "Choose another database file…"; the owner asked to keep it.
- **Q2. Copy and move?** Chosen **A**: "copy only now; move is left for later." (Not B: "both, chosen at the top of the window (default Copy). A move saves the records here first (all or nothing), then removes them from the other database under its exclusive lock, with that database's normal delete and compaction…"; not C: "B, plus a backup of the other database first.")
- **Q3. Records that are already here?** Chosen **A**: "as the spreadsheet import does: matching records are marked, and for each you choose Keep existing, Replace existing or Add as new, nothing chosen for you. Replace existing replaces all fields through the save rules, adds the photos and documents the record lacks, and never removes any."
- **Q4. What comes with a record, and which dates?** Chosen **A**: "a copied record comes with all of its fields, past dispositions, photos (and main photo), documents, hidden identifiers, its created date and its \"value updated\" and \"verified\" dates, byte for byte; no per-photo or per-document ticking."
- **Q5. Insurance policies and mounts?** Chosen **A** for both. Policies: "a policy is a third list in the window, matched by identifier then name, and chosen like a record. A chosen record scheduled on a policy that no policy here matches and that hasn't ended asks the 031 question, with neither answer preselected: copy it unscheduled, or also copy the policy with its documents. An ended policy asks nothing. A matching policy here is used with the other database's amount." Mounts: "a firearm's mounted items are listed under it and ticked with it; each can be unticked. An item whose host is neither copied nor already here arrives unmounted, and the window says so."
- **Q6. The other database's passphrase?** Chosen **A**: "try that database's own saved passphrase first (only for a file the recent list says has one saved), and ask in the native dialog only if it doesn't open it."
- **Q7. Backups and copies of this database?** Chosen **A**: "accept them like any other database. They match by identifier first, so they behave as the restore does; restoring one record's old values stays on its page."
- **Q8. Limits?** Chosen **A**, as proposed: "no new limit: no cap on records chosen at once, on file sizes or on time. What already applies stays: 50 photos, 50 documents and 1 GiB per record (a copy that would pass one is refused naming which), and 031's five open backups, which an open other database counts toward."

A clarify pass over the spec (2026-12-02) found no other ambiguity that changes the design or the tests. Nothing was asked.

### Session 2026-12-02 (the selection screen)

The owner rejected the first selection screen (above) and was shown a redesign on the Add to location pattern (`data/hoplodex-031-import-databases/decisions-2.md`, mockups `d1` to `d5`). Their answer, verbatim (relayed by Firstmate):

> The selection screen, the text above the box for what to do with a record already present should be in the form of a question. It's awkward as shown. And the two first checkboxes should be shown differently; more visually distinct from the per record checkboxes. Otherwise all recommended.

Read as: **1A, 2A, 3A** with two changes. Firstmate's note: the label above the already-here select becomes a plain question, for example "This record is already here. Replace it, or add it as a new record?", short and in the app's voice, the select's options staying Replace existing / Add as new; "Hide records already here" and "Select all shown" must look clearly different from the per-record checkboxes, using an existing app pattern if one fits, no new component; show both changes in the pull request's screenshots.

The options as put to the owner (the one chosen first):

- **P1. How many rows are drawn at once?** Chosen **A**: "draw 200 at most; \"Select all shown\" ticks only the ones drawn. Exactly Add to location. Nothing is refused: any record is reachable by searching or by the Show switch." (Not B: "draw 200, but \"Select all shown\" becomes \"Select all 312 matching\" and ticks every new record that matches the search, drawn or not"; not C: "a different number"; not D: "draw every row, no cap".) The limit of 200 rows is therefore the owner's answer, as Add to location's is (029 FR-005), with the line "Showing the first 200 of N. Search to find the rest."
- **P2. A mounted item only comes with its firearm?** Chosen **A**: "only with its firearm. Simple, and keeps the list short." (Not B: "also listed on its own, arriving unmounted (or mounted on the matching firearm here, when it has one)".) _Note, for the record: this narrows Q5A's "an item whose host is neither copied nor already here arrives unmounted" to a host that is copied; an item whose host is already here and not chosen can't be chosen by itself. The owner chose this knowing the option's text; a clarification of the overlap was sent to Firstmate (2026-12-02) and nothing has come back to change it._
- **P3. An unticked already-here record means keep what is here?** Chosen **A**: "as described. Because nothing is chosen at first, Keep existing is simply leaving a record unticked; ticking it asks Replace existing or Add as new (3A's three choices, with the third one a choice you make by ticking). The button stays off until each ticked one has an answer." (Not B: "every already-here row shows a select from the start".)

### Session 2026-12-03 (storage locations)

Storage locations (spec 029, merged after this spec was written) gave every place a permanent hidden identifier, and a record or policy now names where it is kept or applies. An import carries them through 031's restore path, which matches a location by that identifier and, finding none here, leaves the record without one (029 FR-016). The question put to the owner (Firstmate's relay) was what an import should do with another database's locations, which have their own ids and identifiers: A leave it (match by identifier only, say nothing), B match by identifier, else by name, else none, and say so, C also create the missing locations, D like B but never create and name each record or policy that arrived without its place. Their answer, verbatim:

> 2 B+D

How it was read (Firstmate's note): a copied record's and a copied policy's locations match by identifier, then by exact name (trimmed, ignoring case, per 029 FR-001), else none; a location is never created; the import check and the result list each record and policy that arrived without its place and why, in the existing notes like the unmounted notes; a policy left with no locations is "Locations not recorded"; a Replace keeps the existing record's own location and a mounted item follows its host, as now. See FR-021.


## User Scenarios & Testing *(mandatory)*

### User Story 1 - Copy records from another database (Priority: P1)

A collector keeps a second database for a relative's collection, or an old one from before they reorganized. From the toolbar's Import dialog they choose "Another HoploDex database", pick the file from the list of databases this computer has opened (or browse to one), give its passphrase if the saved one doesn't open it, search what that database holds, tick the firearms, accessories and policies they want, and copy them. The other database is not changed.

**Why this priority**: It is the issue's request, and the choosing and the saving every other story uses.

**Independent Test**: Make a second database with firearms, accessories, photos and documents (and an older-layout one), copy some into the open one, and compare each field, photo and document; check the second file's bytes and modification time.

**Acceptance Scenarios**:

1. **Given** another database, **When** the user opens it from the Import dialog (its saved passphrase is tried first, then the native dialog), **Then** its firearms, accessories and policies can be searched and listed, each marked as new here or as already here (naming the record it matches), and nothing is chosen.
2. **Given** that list, **When** the user chooses some new records and copies them, **Then** each arrives as a new record with every field, its photos, its documents and its past dispositions, and nothing else in the open database changes.
6. **Given** an other database of several hundred records, **When** the user searches by make, model or serial number, **Then** the list narrows to the matches and what was ticked stays ticked across searches, the count of ticked records is on the button, and the other database's file is unchanged .
3. **Given** a chosen record, **When** it is copied, **Then** its hidden identifier, photos' and documents' content, names and dates added, and its created and "value updated" dates are the other database's, so the copy is the same record and a later import of it is recognized.
4. **Given** the other database is in use by another program (or another running HoploDex), damaged, not a HoploDex database, or from a newer version, **When** the user tries to open it, **Then** it is refused with the reason and the open database is unaffected.
5. **Given** a record that the save rules refuse here (make, model and serial number of an active firearm, a name already in use), **When** the user copies, **Then** nothing is changed and the clash is named.

---

### User Story 2 - Records that are already here (Priority: P1)

The other database holds some firearms that the open one has too (the same serial number, or the same record from an earlier copy). The list says so, and for each the collector chooses to keep what is here, replace it with the other database's, or add it as a second record, as the spreadsheet import offers.

**Why this priority**: Without it an import duplicates records silently or refuses a whole batch.

**Independent Test**: Import a database that overlaps in each way (same identifier, same make/model/serial, the same serial with a different year, a no-serial firearm) and check what each choice does.

**Acceptance Scenarios**:

1. **Given** a record in the other database whose identifier a record here has, **When** the list is shown, **Then** it is marked as already here and the user must choose Keep existing, Replace existing or Add as new; nothing is chosen for them.
2. **Given** a firearm with no matching identifier whose make, model and serial number a record here has (letter case and spacing ignored, a year that differs excepted), **When** the list is shown, **Then** it is marked as already here by the same rule.
3. **Given** Replace existing, **When** the record is saved, **Then** its fields take the other database's through the save rules, its photos and documents that this record lacks are added, none is removed, and a restored value keeps the other database's dates.
4. **Given** Add as new, **When** the record is saved, **Then** it is a second record with a new identifier, and the choice is unavailable where 001 FR-032 forbids a duplicate.
5. **Given** Keep existing (a matching record left unticked, or chosen so), **When** the import runs, **Then** that record is not changed.

---

### User Story 3 - Policies and mounts come along sensibly (Priority: P2)

A copied firearm was scheduled on a policy that only the other database has, and has accessories mounted on it. The collector is asked about the policy and sees the mounts.

**Why this priority**: Importing the firearm alone would silently change how it is insured and where its accessories are.

**Independent Test**: Copy a scheduled, mounted firearm in each combination of policy known or unknown here and host and items chosen or not.

**Acceptance Scenarios**:

1. **Given** a chosen record scheduled on a policy that no policy here matches (by identifier, then name), and that has not ended, **When** the user copies, **Then** they must choose between copying the record unscheduled and also copying the policy, with neither chosen for them; an ended policy asks nothing and the record arrives unscheduled, which is said.
2. **Given** a policy here that matches, **When** the record is copied, **Then** it is scheduled on that policy with the other database's amount and nothing is asked.
3. **Given** policies listed on their own, **When** the user chooses one, **Then** it is copied with its documents, matched and resolved as a record is.
4. **Given** a chosen firearm with items mounted on it in the other database, **When** it is listed, **Then** its mounted items are shown under it, chosen with it, and the user can untick any; an item whose host is neither copied nor already here arrives unmounted and the window says so.

---

### Edge Cases

- The database locks (idle, manual, screen lock), closes, switches or sleeps while the other database is open, a list is being built, or an import runs: it follows 031 FR-029. Every source closes, nothing chosen is kept, an import that has started saves all of what was chosen or none of it, and unlocking never resumes it.
- The chosen file is the open database itself or another name for it: refused before it is read.
- The chosen file is a backup or copy of the open database: accepted and matched like any other (identifier first), as the owner chose (Q7); restoring one record's old values is still done from its page (031).
- The other database was upgraded or changed by its owner between listing and copying: what can't be read is reported and nothing is half saved.
- Copying would pass a record's 50-photo, 50-document or 1 GiB limit: refused, saying which.
- A record whose values newer entry rules would refuse (a longer make): copied as it was, as 031 restores one.
- A value that differs from a spelling already used here only by letter case or spacing is changed to the spelling here and reported, as the spreadsheet import does (004 FR-026).
- A firearm's nickname that is already used here: the record arrives without a nickname and the result says so, since a many-record import does not stop to ask (031 asks for one record).
- Two chosen records that clash with each other (the same make, model and serial number): the second is refused, naming the first.

## Requirements *(mandatory)*

### Functional Requirements

**Starting and opening**

- **FR-001**: The toolbar's Import dialog MUST open with a choice of source, "Spreadsheet files" or "Another HoploDex database" (Q1). Choosing the second MUST list the other databases this computer has opened, newest first with their names, when each was last opened and whether a passphrase is saved, and offer "Choose another database file…" through the OS chooser; no command takes a path from the page that the backend did not list or the user did not pick.
  _Amended 2026-12-07: the list also holds a database an export made and nobody has opened; it reads "never opened here" and comes after every database that has a time ([037 FR-012](../037-export-database/spec.md))._
- **FR-002**: The other database MUST be opened as 031's source is: read-only, never writing the file, never taking another program's lock, never touching the open database's lock, and refused if it is the open database's own file by identity (031 FR-004, research.md §3). It MAY be any other HoploDex database, whatever its identifier (031 FR-002 refused all but the open database's own).
- **FR-003**: The other database's passphrase MUST be tried from its own saved passphrase first, when the recent list says one was saved for that file, and only if that does not open it asked for in the application's native passphrase dialog (Q6). Every passphrase MUST be handled as 003 FR-007 and 031 FR-003 require: never shown to the page, logged or kept, and wiped once the database is open. A wrong guess with the saved passphrase MUST NOT show as the user's wrong entry.
  _Amended by [spec 044](../044-passphrase-period/spec.md): a saved passphrase whose chosen period has run out is not tried, and the list does not say "(passphrase saved)" for it._
- **FR-004**: A file that is missing, damaged, not a HoploDex database, from a newer version or in use MUST be refused with the reason, leaving the open database unaffected. A database in an older layout MUST be readable without being changed (031 FR-005).
- **FR-005**: An open source MUST count among 031's open backups: at most five are open at once, opening a sixth closes the one used least recently and is never refused (031 FR-006). It MUST be closed, with any temporary copy deleted, when the window closes or the database locks, closes or switches.

**Listing and choosing** (the owner's answers P1 to P3 and the two changes, Clarifications)

- **FR-006**: The window MUST list the other database's firearms, accessories and policies on the pattern of the Add to location dialog (029 FR-005): a search box over make, model and serial number (a policy by name), a checklist whose rows say whether the record is new here or already here (naming the record it matches), a "Select all shown" that ticks the new records drawn only, rows that can't be chosen shown disabled with the reason, and the count of chosen records on the button. "Select all shown" and "Hide records already here" MUST read as controls of the list, clearly different from the per-record checkboxes, using an existing pattern of the app (the toolbar row of the spreadsheet import's bulk controls and a segmented control), not a new component. Nothing is chosen until the user chooses it. What is ticked MUST stay ticked as the search, the Show switch and the filter change.
- **FR-007**: A record MUST match one here by hidden identifier first, among records of its own kind, then a firearm by make, model and serial number as the spreadsheet import does (001 FR-026, 002 FR-008), and a policy by name (016 FR-009). A firearm with no serial number matches by identifier only.
- **FR-008**: For every record that matches, the user MUST choose Keep existing, Replace existing or Add as new, with none chosen for them (Q3); Add as new is unavailable where 001 FR-032 forbids it, with the reason, and a policy never offers it (016). Leaving a matching record unticked is Keep existing (P3); ticking it asks, in a plain question, "This record is already here. Replace it, or add it as a new record?", with the options Replace existing and Add as new and none chosen, and the button stays off until each ticked one is answered. "Select all shown" MUST NOT tick a record that is already here.
- **FR-009**: Search and the list MUST stay usable with 10,000 firearms and 10,000 accessories in the other database (constitution IV): the search runs against the open other database, in the backend, and the page holds only the rows it draws. At most 200 rows are drawn at once, as Add to location draws (the owner's answer, P1), with the line "Showing the first 200 of N. Search to find the rest."; any record is reachable by searching or by the Show switch.

**What comes with a record**

- **FR-010**: Replace existing MUST take all of the other record's fields and add the photos and documents the record lacks, removing none (Q3); it does not change where the record is mounted or the policy it is scheduled on. A copied record MUST arrive with all its fields, past dispositions, photos (and which is the main photo) and documents, with the other database's hidden identifiers and its created, "value updated" and "verified" dates, content byte for byte, and no per-photo or per-document ticking (Q4; 031 FR-016, SC-001). Replace existing adds the photos and documents the record lacks and never removes one (031 decision 7A).
- **FR-011**: A chosen record scheduled on a policy that matches none here and that has not ended MUST ask: copy it unscheduled, or also copy the policy with its documents, neither preselected; an ended policy asks nothing and the record arrives unscheduled, which is said (Q5; 031 FR-021, FR-022). A matching policy here is used with the other database's amount. A policy that can't be copied (its name is in use, unscheduled-coverage overlap) makes that answer unavailable, with the reason (031 FR-023). A policy MAY also be chosen on its own, matched by identifier then name and resolved as a record is.
- **FR-012**: A chosen firearm's mounted items MUST be shown under it and chosen with it, each one removable (Q5); an item whose host is neither copied nor already here arrives unmounted and the window says so. A mounted item is listed only under its host (P2): disabled, with the reason, until the host is chosen. Items nest to any depth (an accessory can carry items): each level is shown, chosen with the firearm and removable, and what an already-here or blocked item carries is still offered, saying where it will mount (on the record here) or that it arrives unmounted. A mount here is made through the same rules as any mount (006), so one they refuse is reported.
- **FR-013**: Entry text MUST be snapped to the spellings already in use here and the changes reported, as the spreadsheet import does (004 FR-026). Values that newer rules refuse are excused when unchanged (031 research.md §6).

**Saving**

- **FR-014**: A copy MUST save through the same rules as adding and editing, all or nothing, in one transaction, and be confirmed (the standard confirmation, naming what is replaced) when it replaces anything. It MUST NOT make an extra backup. It makes a backup due (031 FR-020).
- **FR-015**: A copy MUST never write the other database, and its bytes and modification time MUST be the same after as before (031 SC-002). Move is not part of this feature (Q2): nothing opens the other database for writing, and nothing deletes from it.

**Privacy, locking, performance**

- **FR-016**: A lock, close, switch or sleep MUST end every source and any copy as 031 FR-029 says; an import that has started finishes whole or not at all.
- **FR-017**: A log line MUST hold nothing from a record, nothing of the other database's name or path beyond its shape, and no passphrase (013 FR-016).
- **FR-018**: Opening, listing, searching and saving MUST NOT block the window; whatever can take over a second shows progress, does not count as idle time (003 FR-034) and is stopped safely by a lock or sleep (031 FR-028).
- **FR-019**: This feature adds no limit of its own (Q8): no cap on the records chosen at once, on sizes or on time, beyond the limits records already have (50 photos, 50 documents, 1 GiB per record) and 031's five open sources. The one limit the owner set is how many rows a list draws at once, 200 (FR-009, P1); it caps what is drawn, not what can be chosen or imported.
- **FR-020**: This feature MUST NOT change the schema, the open database's passphrase, settings or backup settings, or the other database's passphrase, settings or backups.
- **FR-021**: A copied record's storage location and the locations a copied policy applies at MUST be matched here by the location's own identifier, then by its name (trimmed, ignoring A to Z case, 029 FR-001), else not matched; the other database's integer ids MUST NOT be used, and a location MUST NOT be created. A record with no match arrives with no location, and a policy left with none of its locations is "Locations not recorded" (029 FR-014). The check and the result MUST say, in their notes, which record or policy arrived without which place (for example "Colt Python: Home safe is not here, so it has no location."). A Replace keeps the record's own location, and an item that arrives mounted takes its host's (owner, 2026-12-03, "2 B+D").

### Key Entities

- **Other database source**: a HoploDex database opened for reading during an import, in the open database's session. It is 031's source with a different origin; it is never saved.
- **Import choice**: a record or policy ticked for import, with, where it matches, one of Keep existing, Replace existing, Add as new, and, for a scheduled record, the policy answer.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a copy, every chosen record equals the other database's (fields, photos and documents byte for byte), and every other record of the open database is unchanged.
- **SC-002**: Across every test of a copy, the other file's bytes and modification time are the same after as before; the open database's lock holds throughout.
- **SC-003**: With 10,000 firearms and 10,000 accessories in both, the list appears and a search answers within 1 second of the other database opening (apart from deriving its key and copying an older layout, which show progress), and a copy of one record without large attachments takes under 1 second.
- **SC-004**: A refused or interrupted import leaves the open database exactly as it was.
- **SC-005**: A collector can find and copy a handful of records out of a database of several hundred, one they have opened here before, in under a minute, passphrase included.

## Assumptions

- "Records" are firearms and accessories (006 treats them alike) and insurance policies, as 031 and 016 treat them.
- Importing needs the open database open; a database that doesn't open is restored whole, as today (003 FR-028).
- The fixed lists (firearm types, actions, registration classes, accessory kinds) are the same in every database; no version has let a user change them, so a type that exists in only one database cannot arise. Entry text (make, model, caliber and the like) is free text, snapped as above.
- Storage locations (spec 029, pull request 320, not yet merged) give each location a permanent hidden identifier, and a restore puts a record back in the location here with the backup's identifier, otherwise in none (029 FR-016). Whichever feature lands second carries that rule to this one: a copied record is in the location here whose identifier is the other database's, otherwise in none, and the window says so. Check pull request 320's state at plan time.
- Move (removing the records from the other database after copying them) is a possible follow-up, left out by the owner's answer (Q2). It would need the other database opened for writing under its exclusive lock, its delete and compaction, and a destructive confirmation; none of it is designed or built here.
- A crafted database is outside the threat model (owner, 2026-11-23); a damaged or older one is in scope and handled.
