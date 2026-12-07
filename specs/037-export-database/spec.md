# Feature Specification: Export Records to a New HoploDex Database

**Feature Branch**: `fm/hoplodex-324-export-database`

**Created**: 2026-12-06

**Status**: Final for implementation. The owner answered the three product decisions (2026-12-06, Clarifications); nothing is pending.

**Input**: GitHub issue #324, "Export records to another HoploDex database".

## Source Request

From issue #324, verbatim:

> Add an option to export records to another HoploDex database, started from the Export button the same way importing from another database will start from the Import button.
>
> ## Original request
>
> > It might be worth having an export to another HoploDex database option to round this out, initiated the same way from the export button
>
> ## Notes for the spec
>
> - **The counterpart of #31.** Importing from another HoploDex database (#31, spec 032) adds "Another HoploDex database" as the first choice in the Import dialog, then lists the databases this computer has opened plus "Choose another database file…". Export would offer the same choice from the Export button.
> - **It writes to another database.** Unlike import, which only reads the other file, export writes into it, so it needs that database's exclusive lock and its passphrase, and it has to follow that database's save rules and matching (records already there, policies, mounts) the way import does in the other direction.
> - **Reuse #31's mechanism** for choosing and opening the other database and for matching records, rather than building a second one.
>
> ## Related
>
> - #31 import records from other HoploDex databases.
> - #30 restore individual records from backups.
>
> Owner comment on the issue: Worth considering: export creates only a new database, not moving to an existing database

## What is true today

Checked in the code on 2026-12-06.

- The Export button opens one dialog that writes a spreadsheet (CSV or Excel) of the **Entire collection** or of the **Current results** (the collection page's search and filters), with photos and documents in folders beside it, unencrypted, into a folder the user chooses (001, 006, 016, 021, 022, 025, 029, 034). Which firearms, accessories, policies and storage locations each scope holds is already worked out for it.
- The Import button's dialog opens with "Import from: Spreadsheet files / Another HoploDex database" (032 FR-001).
- Spec 032 copies chosen records from another database into the open one through the save rules, in one all-or-nothing transaction, with every field, past disposition, photo, document, hidden identifier and date carried byte for byte (032 Q4, FR-010, FR-014). The code that does it takes the database written and the database read as two separate connections.
- A database is made by Create: a name and a folder in the dialog, the passphrase chosen twice in the application's native dialog, which also takes the acknowledgment that a forgotten passphrase can't be recovered (003 FR-003, FR-004). The database it makes starts with default settings, and the Create step then opens it. Saving the passphrase on this computer is a separate, later step (003 FR-017).
- The application has only ever written to the one open database.

## Clarifications

### Session 2026-12-06

The owner's comment on the issue ("export creates only a new database, not moving to an existing database") was put to them as three questions (decisions in the worker's `decisions.md`, 2026-12-06), each with a recommendation. Their answer, verbatim (relayed by Firstmate):

> export, recommended

Read as **1A, 2A and 3A**:

- **Q1. Into a new database only, or into an existing one too?** Chosen **A**: "a new database only." "Export to: Another HoploDex database" asks for a name, a folder and a new passphrase, as Create does, then copies. There is nothing to match, so no Keep/Replace/Add as new question and no policy question; no lock of someone else's database is needed and no older layout has to be upgraded. (Not B: an existing database only, with import's questions in reverse, its exclusive lock and an upgrade of an older layout; not C: both.) Merging into an existing database stays possible from the other side: open that database and use Import (032). The issue's notes on writing into an existing database, its lock, passphrase, save rules and matching therefore do not apply.
- **Q2. Afterwards?** Chosen **A**: "stay here." A confirmation says what was copied and where the file is, and the new file appears in recent databases; exporting never switches, locks or closes the open database. (Not B: an "Open it now" button.)
- **Q3. The new database's settings?** Chosen **A**: defaults, as a database made by Create starts. Nothing of this database's backup, lock or review settings is copied. (Not B: copy them.)

Firstmate's note on the scope: out of scope are exporting into an existing database, "Open it now", a "Selected records" scope and moving records. Issue #285 (spec 038, a label column for spreadsheet imports) is built at the same time; spreadsheet exports do not change.

Settled by earlier specs, so not asked: everything a record has travels with it, with its hidden identifiers and dates, byte for byte (032 Q4); copy only, nothing is removed from the open database (032 Q2); the new database is made as Create makes one (003 FR-003, FR-004); no new limit (032 Q8).

A clarify pass over the spec (2026-12-06) found no other ambiguity that changes the design or the tests. Nothing else was asked.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Export the collection to a new database (Priority: P1)

A collector wants a separate HoploDex database of their collection or part of it: for a relative, for an insurer's copy that stays encrypted, or to start a second collection from the first. From the Export button they choose "A new HoploDex database", say what to include, name it, choose a folder, and choose its passphrase. The records, with their photos and documents, are copied into the new database, and they are told where it is. Their own database is untouched and still open.

**Why this priority**: It is the issue's request, and the creating and the copying every other story uses.

**Independent Test**: Export a seeded database's entire collection, then open the new file with the passphrase chosen and compare each record's fields, photos and documents, and its policies, mounts and storage locations, with the original; check the original database is unchanged.

**Acceptance Scenarios**:

1. **Given** the Export dialog, **When** the user chooses "A new HoploDex database", **Then** the spreadsheet's format and folder choices give way to a name and a folder for the new database, "What to include" stays as it is, and the dialog says the copy is encrypted with its own passphrase.
2. **Given** a valid name and folder, **When** the user exports, **Then** the native passphrase dialog asks for a new passphrase twice and for the acknowledgment (as Create does); once it is given, the new database is made, filled and closed, and the dialog says what was copied and where the file is.
3. **Given** the finished export, **When** the user opens the new database from the chooser with that passphrase, **Then** every exported record equals the original's (fields, photos, documents, past dispositions, hidden identifiers, created, "value updated" and "verified" dates), and a later import of it into this database recognizes the records as already here (032).
4. **Given** the finished export, **When** the user looks at the open database, **Then** it is as it was: still open and unlocked, nothing changed, no extra backup made, and its passphrase and settings unchanged.
5. **Given** the finished export, **When** the user opens the database chooser, **Then** the new file is in the recent databases, with no passphrase saved for it.

---

### User Story 2 - Export only the current results (Priority: P1)

The collector has filtered the collection page (a search, a type, "with documents"). The dialog offers "Current results" with its counts, as for a spreadsheet, and only those records go into the new database.

**Why this priority**: Part of the Export button's meaning; the spreadsheet export already offers it, so leaving it out would break the pattern.

**Independent Test**: Filter the page, export the current results to a new database, and check that it holds exactly the records the spreadsheet export of the same scope would have written.

**Acceptance Scenarios**:

1. **Given** an active search or filter, **When** the user chooses "A new HoploDex database", **Then** "Current results" is offered with its counts, as it is for a spreadsheet, and "Entire collection" is the default.
2. **Given** "Current results", **When** the export finishes, **Then** the new database holds the firearms, accessories, policies and storage locations that scope holds for a spreadsheet, and nothing else.

---

### User Story 3 - What comes along stays consistent (Priority: P2)

A copied firearm was scheduled on a policy, has accessories mounted on it, and sits in a storage location. The new database holds the same arrangement for what was copied, and says what could not be.

**Why this priority**: Copying the records alone would silently change how they are insured, where they are kept and how they are mounted.

**Independent Test**: Export a scheduled, mounted, located firearm with the entire collection and with a filter that leaves out its policy's other firearms, its accessories or its host.

**Acceptance Scenarios**:

1. **Given** exported records scheduled on policies, **When** the new database is opened, **Then** the policies are there with their documents and amounts, the records are scheduled on them as before, and a policy outside the scope that no exported record uses is not copied.
2. **Given** exported firearms with accessories mounted on them, **When** both are in the scope, **Then** the mounts are made as they were; **when** an item's host is not in the scope (or the host's item is not), **then** the item arrives unmounted, and the confirmation says how many did.
3. **Given** exported records and policies that are kept in or apply to storage locations, **When** the new database is opened, **Then** those locations are there with their names, notes and hidden identifiers, and each record is in the same one; locations nothing exported uses are not copied.

---

### User Story 4 - A failed or interrupted export leaves nothing (Priority: P2)

The folder is full, the user cancels the passphrase dialog, the database locks, or the computer sleeps while an export runs.

**Why this priority**: A half-made database that looks like a real one, or damage to the open one, would be worse than no export.

**Independent Test**: Cancel the passphrase dialog, fill the folder's disk, and lock the database mid-export; check each leaves no new file and the open database unchanged.

**Acceptance Scenarios**:

1. **Given** the passphrase dialog, **When** the user cancels it, **Then** nothing is made, the Export dialog stays open with what the user entered, and nothing is said as an error.
2. **Given** a folder without room for the copy, or one that can't be written, **When** the user exports, **Then** it is refused with the reason (as Create and the spreadsheet export refuse), and no file is left.
3. **Given** the database locks, closes, switches or the computer sleeps during an export, **When** that happens, **Then** the export stops, the partly made file is removed, and unlocking does not resume it (as 031 FR-029).
4. **Given** a name that already has a file in the folder, **When** the user exports, **Then** it is refused naming the clash, and the existing file is not touched.

---

### Edge Cases

- A scope that holds no record: the new database is not offered a copy of nothing; the dialog says there is nothing to export (the spreadsheet export's own handling is kept for spreadsheets).
- The chosen name and folder name the open database's own file: refused as any existing file is.
- A database whose records an older version wrote (a longer make than today's entry rules allow): copied as it is, as 032 does.
- A very large collection (10,000 firearms and 10,000 accessories, or gigabytes of photos): the export runs with progress and without blocking the window, and is stopped safely by a lock or sleep; no limit is added.
- The disk fills part way: the export stops, the partly made file is removed, and the reason is the usual disk-full message.
- Flatpak: the folder must be one the application can reach, as for Create (003 FR-024, #260).
- An accessory that carries items of its own, nested to any depth: all are copied when in the scope, and each mount is made when both ends are.

## Requirements *(mandatory)*

### Functional Requirements

**Starting and choosing**

- **FR-001**: The Export dialog MUST open with a choice of destination, "Spreadsheet files" or "A new HoploDex database", in the same pattern as the Import dialog's "Import from" (032 FR-001); "Spreadsheet files" MUST be the default and the spreadsheet export MUST be unchanged by this feature.
- **FR-002**: Choosing the new database MUST keep "What to include" as it is (Entire collection, and Current results when the page narrows the collection, with the same counts and descriptions), replace the spreadsheet's Format and Save to folder with the new database's name and folder, and replace the "not encrypted" warning with a statement that the new database is encrypted with its own passphrase, which nobody can reset (Q1).
- **FR-003**: The name and folder MUST be asked and checked as Create asks and checks them (003 FR-003, FR-024), including the Flatpak reach check and the refusal of a name whose file already exists; the folder is chosen with "Choose a folder…", as the spreadsheet export's is, with no folder suggested (the export is started from an open database, where Create's first-run suggestion has no place), before the passphrase is asked for, so a refusal costs no typing. An existing file MUST NOT be overwritten, opened or touched.
- **FR-004**: The new passphrase MUST be chosen twice in the native passphrase dialog with the same checks and acknowledgment as Create's (003 FR-004; 003 contracts/ui-databases.md §2), never in the page. It MUST NOT be shown to the page, logged or kept, and MUST be wiped once the new database is made. It MUST NOT be saved on this computer (003 FR-017 is a separate, later step), and exporting MUST NOT ask for the open database's passphrase.
- **FR-005**: Cancelling the passphrase dialog MUST make nothing and leave the Export dialog as it was, without an error.

**What is copied**

- **FR-006**: The records exported MUST be those the spreadsheet export's scope holds for the same choice: for "Entire collection", every firearm (disposed ones too), accessory, insurance policy and storage location; for "Current results", the firearms the page lists, everything mounted on them at any depth, the policies those are scheduled on and every blanket policy, and the locations they and the policies use. The counts the dialog shows MUST be the counts the new database holds, except as FR-009 says.
- **FR-007**: Each copied record MUST arrive with all its fields, past dispositions, photos (and which is the main photo), documents, and its hidden identifiers and created, "value updated" and "verified" dates, photos' and documents' content, names and dates added byte for byte (032 Q4, FR-010). A copied policy MUST arrive with its documents, amounts, identifier and the records scheduled on it that are exported. A copied location MUST arrive with its identifier, name and notes.
- **FR-008**: The copy MUST be saved through the same rules as adding records to a database (the save rules 032 FR-014 uses), so what the new database holds is valid in its own right. Values that newer entry rules would refuse are copied as they were (032 FR-013, research.md §6). A record the rules refuse stops the export with the clash named, and nothing is made (FR-013).
- **FR-009**: Records outside the scope are not copied, so a mount, a scheduled policy or a location that reaches one is not made. A mounted item whose host is not copied arrives unmounted; the confirmation MUST say how many items arrived unmounted and why.
- **FR-010**: Copying MUST be copy only: nothing is removed from, or changed in, the open database (032 Q2). The open database MUST stay open and unlocked; the export MUST NOT switch, close, lock or write it, make a backup of it, or change its passphrase, settings or backup settings (Q2).

**The new database**

- **FR-011**: The new database MUST be made as Create makes one: in the current data layout, with a fresh database identifier, the default backup, lock and review settings, and no saved passphrase (Q3; 003 FR-003). Nothing of the open database's settings, backups or passphrase MUST be copied (Q3). The records keep their own identifiers (032 Q4), so importing the new database later recognizes them.
- **FR-012**: After a successful export the new database MUST be closed (the export never opens it as the session's database) and MUST be listed in the recent databases, without a saved passphrase (Q2). The dialog MUST then say what was copied, as the spreadsheet export's confirmation does (firearms, accessories, insurance policies, storage locations, photos and documents), where the file is, and that its passphrase is only the one chosen, which HoploDex does not keep. There is no "Open it now" (Q2).
  _Amended 2026-12-07: the listing has no last-opened time until the database is first opened. The chooser says "Never", and Import > Another HoploDex database says "never opened here" and lists it after every database that has a time._

**Safety, locking, performance**

- **FR-013**: The new database MUST be made whole or not at all. A refusal, a failure, a cancel, a lock, a close, a switch, a sleep or a full disk MUST leave no file (the partly made one is removed, securely as a deleted database is, except that when the app exits the overwrite is cut short and the file removed, as 003 FR-037 does); a lock, close, switch or sleep ends the export as 031 FR-029 says, and unlocking never resumes it.
- **FR-014**: Whether the folder has room for the copy MUST be checked before the new file is written, with the usual disk-full refusal (the existing check for creating a database and for the spreadsheet export), and a write that runs out of room later is handled as FR-013 says.
- **FR-015**: The export MUST NOT block the window, MUST show progress when it can take over a second, MUST NOT count as idle time (003 FR-034), and MUST be stopped safely by a lock or sleep (FR-013). A collection of 10,000 firearms and 10,000 accessories MUST stay exportable (constitution IV).
- **FR-016**: A log line MUST hold nothing from a record, nothing of the new database's name or path beyond its shape, and no passphrase (013 FR-016).
- **FR-017**: This feature MUST NOT change the schema (no migration), and MUST add no limit of its own (032 Q8): no cap on records, sizes or time beyond those records already have.
- **FR-018**: A scope that holds no record MUST NOT make a database: the dialog says there is nothing to export.

### Key Entities

- **New database export**: a one-time copy of a scope's records, with their policies, locations, photos and documents, into a database made for it, in the open database's session but never installed as the open one.
- **Export scope**: the set of firearms, accessories, policies and storage locations the spreadsheet export already works out for "Entire collection" or "Current results".

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After an export, every exported record, photo and document equals the original byte for byte, and the new database opens only with the passphrase chosen and holds exactly the scope's records, policies and locations.
- **SC-002**: Across every test of an export, the open database is unchanged after as before (its records, settings, backups, passphrase and lock), and it never closes or locks because of it.
- **SC-003**: A refused, cancelled or interrupted export leaves no file in the folder, in every case FR-013 lists.
- **SC-004**: With 10,000 firearms and 10,000 accessories, the export starts showing progress within 1 second and the window stays usable throughout.
- **SC-005**: A collector can export their whole collection to a new database in under a minute of their own time (dialog, name, folder, passphrase), apart from the copy itself.

## Assumptions

- "Records" are firearms and accessories (006 treats them alike) and insurance policies, as 032 treats them.
- The new database is encrypted in the current layout from the start, so no upgrade is involved, and the fixed lists (types, actions, registration classes, accessory kinds) are the same in every database (032 Assumptions).
- Exporting needs the open database open and unlocked, as the spreadsheet export does.
- A scope with no record is refused rather than making an empty database (FR-018): an empty one is what Create makes.
- Exporting into an existing database, an "Open it now" button, a "Selected records" scope and moving records are out of scope (owner and Firstmate, 2026-12-06); each could follow as its own issue.
- A crafted database is outside the threat model (owner, 2026-11-23); a damaged or older one is in scope and handled.
