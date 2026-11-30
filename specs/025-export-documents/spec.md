# Feature Specification: Export Attached Documents

**Feature Branch**: `fm/hoplodex-291-export-documents`

**Created**: 2026-11-29

**Status**: Final

**Input**: GitHub issue #291, "Export attached documents with the spreadsheet": export also writes every attached document, of firearms, accessories and insurance policies, next to the spreadsheet as it writes photos, and the export dialog says documents are included. Carried along: the import Replace confirmation (spec 016) says documents are kept when policies are among the replaced records.

## Source Request

From issue #291 (opened 2026-11-28), verbatim:

> ## Problem
>
> Export writes the spreadsheet and every photo, but none of the attached documents. Documents attached to firearms and accessories (spec 007), and to policies once #118 lands, never leave the database through an export, so an export isn't a complete copy of the collection. Spec 001 FR-018 covers only recorded data and photos.
>
> Found while specifying policy documents (#118).
>
> ## Wanted
>
> - Export also writes every attached document, of firearms, accessories and policies, in its original format, next to the spreadsheet the way photos are, so each document can be matched to its record.
> - The export dialog says that documents are included, as it does for photos.
> - An export already holds sensitive collection details, such as serial numbers. Documents add no sensitivity of a new kind, so they need no warning beyond what the export dialog already says.
> - How documents are named and laid out, and how they link to their records in the spreadsheet, are for the spec to settle.
>
> ## Out of scope
>
> Importing documents. Import doesn't read photos either.
>
> ## Done when
>
> - An export holds every attached document of every record type, byte for byte, each traceable to its record.
> - The export dialog says that documents are included.
> - Tests cover documents on a firearm, an accessory and a policy, a record with no documents, and the largest allowed document.

Recorded decisions: the owner, 2026-11-28, on whether export includes documents: "Export absolutely should include the documents. Is that correct that firearms and accessories documents aren't exported today?", then "Export by its nature includes sensitive data - the serial numbers and other collection details are sensitive. The documents being exported doesn't add any more sensitivity to it". The owner put #291 on the 0.2.0 milestone.

Carried along at the owner's request (2026-11-29, from PR #292): spec 016's import Replace confirmation says "Their photos and documents are kept." only when a firearm or an accessory is among the replaced records. Since spec 019 a policy's documents are kept too, so the confirmation says so when policies are replaced.

## Clarifications

### Session 2026-11-29

The owner answered "All recommended" to the questions put together after investigating the export.

- Q: Where do documents go, and how are they named and linked to their records? → A: A `{base}_documents` folder beside the photos folder, with files named as photos are (`{n}_{name}` for a firearm, `a{n}_{name}` for an accessory, `p{n}_{name}` for a policy), listed in a new `document_filenames` column in all three tables (FR-001, FR-002).
- Q: Are exported documents marked as coming from elsewhere, as the copy opened in another app is? → A: Yes, where the folder supports the mark; where it doesn't, the document is still exported (FR-011).
- Q: How does the export dialog say that documents are included? → A: It names documents wherever its note names photos; the result counts documents and adds a "Documents" path line (FR-008, FR-009).
- Q: Do the points settled by following how photos work stand? → A: Yes: the folder is always made; a stopped or failed export removes its documents; two documents of one name get `-2`, `-3`; a `;` in a written name becomes `_`, in photos' names too; import ignores `document_filenames` and the blank import spreadsheet leaves it out; and the Replace confirmation's wording (FR-012).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An export is a complete copy of the collection (Priority: P1)

A collector exports their collection before moving to a new computer, to keep a copy their insurer can read, or simply to have their records outside the app. Their firearms carry receipts, bills of sale and registration paperwork; an accessory carries its warranty card; their insurance policy carries its declarations page and rider. Today the export holds the spreadsheet and the photos but none of this paperwork. With this feature every attached document is written beside the spreadsheet, in the format it was attached in, and the spreadsheet says which document belongs to which record.

**Why this priority**: It is the whole request. An export without the documents is not a complete copy of the collection.

**Independent Test**: Give a firearm, an accessory and a policy each a document, leave another firearm without any, export the collection as CSV and as a workbook, and check that each document is in the export byte for byte, that each record's row names its own documents, and that the firearm without documents names none.

**Acceptance Scenarios**:

1. **Given** a firearm, an accessory and an insurance policy that each have documents, **When** the user exports the entire collection, **Then** every one of those documents is written beside the spreadsheet, each identical byte for byte to what was attached, under a name that keeps its original extension.
2. **Given** that export, **When** the user reads a record's row in the spreadsheet (the firearm, accessory or policy table), **Then** the row's `document_filenames` cell lists the names of exactly that record's documents as they were written, so each document can be found from its record and each record from its document.
3. **Given** a record with no documents, **When** it is exported, **Then** its row's document list is empty and nothing is written for it.
4. **Given** a record with a document at the largest size a document may be (30 MiB), **When** it is exported, **Then** the document is written whole and identical, and the export completes.
5. **Given** two documents of one record with the same name, **When** they are exported, **Then** both are written, under distinct names, and the row lists both names as written.
6. **Given** the user exports only the current results of a search or filter, **When** the export completes, **Then** it holds the documents of exactly the records it exports (the matching firearms, what is mounted on them, and the policies the export includes) and no others.
7. **Given** a collection with no documents at all, **When** the user exports it, **Then** the export completes as before and its document lists are empty.
8. **Given** an export that is stopped, or that fails part way (a full disk, a folder that goes away), **When** it ends, **Then** everything this export wrote is removed, its documents included, and nothing an earlier export wrote is touched (003 FR-037, issue #74).
9. **Given** the export completes, **When** the result is shown, **Then** it counts the documents written alongside the records and photos, and names where they were written.

---

### User Story 2 - The export dialog says documents go too (Priority: P1)

Before exporting, the collector reads the export dialog's note on what leaves the encrypted database. It now says that the documents are written too, alongside the spreadsheet and the photos, so nobody is surprised to find their bill of sale in the export folder. It adds no new warning: an export already holds serial numbers and other sensitive details, and documents add no sensitivity of a new kind.

**Why this priority**: The issue's second "Done when"; the dialog must describe what the export writes.

**Independent Test**: Open the export dialog and read its note; check it names the documents wherever it names the photos, and that it has no warning or confirmation it didn't have before.

**Acceptance Scenarios**:

1. **Given** the export dialog, **When** the user reads its note before choosing a folder and after, **Then** it says the documents are written to the folder with the spreadsheet and the photos, unencrypted and outside the database.
2. **Given** an export holding accessories or policies, **When** the user reads the note, **Then** what it says about accessories and policies includes their documents.
3. **Given** the export dialog, **When** the user exports, **Then** no confirmation, checkbox or warning is asked that wasn't asked before (an export to a network folder still asks the one confirmation it asked before, 003).

---

### User Story 3 - The import Replace confirmation says a policy's documents are kept (Priority: P3)

The collector imports an edited spreadsheet and chooses to replace an existing policy with its row. The Replace confirmation says that the policy's details are overwritten, and now also that its documents are kept, as it already says for a firearm's or an accessory's photos and documents.

**Why this priority**: A one-sentence wording fix carried along at the owner's request; nothing about what import does changes.

**Independent Test**: Import a spreadsheet whose rows match an existing policy only, then one whose rows match a firearm and a policy, choose Replace for each, and read the confirmation.

**Acceptance Scenarios**:

1. **Given** only policies are among the rows to replace, **When** the Replace confirmation opens, **Then** it says their documents are kept.
2. **Given** a firearm or an accessory is among the rows to replace, **When** the confirmation opens, **Then** it says their photos and documents are kept, as before.

---

### Edge Cases

- **A document stored before an upgrade with a path in its name** (a database made before issue #68 could hold one): it is written under its base name only, inside the export, never anywhere else, as a photo is.
- **A document whose stored name is empty or only characters a file name can't hold**: it is written under a fallback name for its record and still listed in the row.
- **A name too long in bytes** (stored names are capped in characters, and one in another script can pass the 255 bytes a file name may take): it is shortened as it is written, keeping its extension.
- **A document or photo whose name holds `;`**: the written name has `_` in its place, so the row's list splits correctly.
- **A folder that can't hold the from-elsewhere mark** (such as a FAT-formatted drive): the document is written without it and the export completes.
- **A document larger than the most a value may be read** (only possible in a database made by an older build with other limits): the export fails as a whole with a message naming the document and its record and the most HoploDex exports, removes what it wrote, and the collection is unchanged, as for a photo that is too large today.
- **The disk fills while documents are written**: the export fails with the folder named, as today, and removes what it wrote (003, issue #74).
- **The database locks or the computer sleeps during an export**: the export stops, as today, and removes what it wrote (003 FR-037).
- **Many large documents**: an export may be many gigabytes; it writes one document at a time, holding at most one in memory, and reports progress as it does today.
- **A document with the same name as a photo of the same record**: documents and photos are written apart, so neither replaces the other.
- **A spreadsheet re-imported after export**: import ignores the documents' column, as it ignores the photos', and reads no file of the export but the spreadsheet (001 FR-019). Importing documents is out of scope.
- **A blank import spreadsheet** (015): it does not have the documents' column, as it doesn't have the photos'.
- **An export from a Flatpak to a folder out of reach**: refused before anything is written, as today (011 FR-004).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Export MUST write every document attached to each record it exports, firearms, accessories and insurance policies, in its original format and identical byte for byte to what was attached, into a folder `{base}_documents` beside the spreadsheet and the photos folder. The folder is made by every export, with or without documents, as the photos folder is, and is part of the export's reserved name: an export takes a name only when its documents folder is free too, and never reuses or clears an existing one.
- **FR-002**: A document MUST be written as `{n}_{name}` for a firearm's, `a{n}_{name}` for an accessory's and `p{n}_{name}` for a policy's, where `{n}` is the number the record's photos are named with and `{name}` is the document's stored name. The firearm, accessory and policy tables MUST each have a `document_filenames` column, after `photo_filenames` where there is one and last otherwise, listing the names the record's documents were written under, separated by `;`, in the order the record page shows them. No row lists another record's document.
- **FR-003**: A written name MUST keep the stored name's extension, MUST be a single file name inside its folder whatever the stored name holds, MUST be distinct within its folder (`-2`, `-3`, … before the extension), and MUST NOT contain `;`, which becomes `_`, so the list splits into exactly the written names. A name too long for a file system (a long name in a non-Latin script) MUST be shortened, keeping its extension, rather than fail the export. The same holds for photos' written names.
- **FR-004**: A record with no documents MUST have an empty `document_filenames` cell, and nothing written for it.
- **FR-005**: An export of the current results (001, 006 FR-020, 016 FR-003) MUST write the documents of exactly the records it exports.
- **FR-006**: Import MUST ignore the `document_filenames` column, as it ignores `photo_filenames` (001 FR-019); the blank import spreadsheet (015 FR-003) MUST NOT include it.
- **FR-007**: An export that stops or fails MUST remove everything it wrote, its documents folder included, and nothing else (003 FR-037, issue #74). A document too large to read MUST fail the export with a message naming the document, its record and the most HoploDex exports.
- **FR-008**: The export's result MUST count the documents written, after the photos ("…, 2 photos and 5 documents"), and show the documents folder's path on a "Documents" line after the "Photos" one.
- **FR-009**: The export dialog's note MUST name documents wherever it names photos: "The spreadsheet, the photos and the documents will be written to …"; accessories "with their serial numbers, values, photos and documents"; and, when policies are included, "Insurance policies go too, with their policy numbers, the company's and agent's contacts and their documents." It MUST NOT add a warning, a confirmation or a choice: documents add no sensitivity of a new kind (owner, 2026-11-28).
- **FR-010**: Export MUST hold at most one document's content in memory at a time, and its progress MUST keep moving while records with documents are written.
- **FR-011**: Each written document MUST carry the operating system's mark for a file from elsewhere, the one the copy opened in another app carries (007 FR-010; Windows and macOS, Linux having none). Where the folder can't hold the mark, the document MUST still be written. The spreadsheet and the photos are not marked.
- **FR-012**: The import Replace confirmation MUST say that the replaced records' documents are kept when policies are among them: "Their documents are kept." when only policies are replaced, and "Their photos and documents are kept." when a firearm or an accessory is among them, as before.
- **FR-013**: No log line about the export may name a document, a record or a folder, or hold a document's content (013 FR-016, unchanged).

### Key Entities

- **Export**: the spreadsheet (one workbook, or one CSV file per table), the photos folder and now the documents, written under one free name in the chosen folder. Only the spreadsheet is read back by import.
- **Document** (unchanged): a file attached to exactly one firearm, accessory or insurance policy (019 FR-001), with its original name, type and content.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of the documents attached to the exported records are in the export, each identical byte for byte, and each is named by exactly its own record's row.
- **SC-002**: An exported spreadsheet, documents' column included, imports back with the same results as before this feature.
- **SC-003**: Exporting a record with a document at the largest allowed size (30 MiB) completes, and the export of a collection of 10,000 firearms and 10,000 accessories without documents takes no longer than before beyond measurement noise.
- **SC-004**: A user reading the export dialog can tell, before exporting, that the documents are included.

## Assumptions

- No new warning or confirmation: the owner settled that documents add no sensitivity of a new kind (2026-11-28). The from-elsewhere mark (FR-011) shows only in other programs and asks nothing in HoploDex.
- Importing documents is out of scope; import ignores the documents' column and every file but the spreadsheet.
- No free-space check is added before an export: a disk that fills fails the export cleanly and removes what it wrote, as it does for photos today.
- The confirmation before exporting to a network folder (003) keeps its wording; it counts the records the export holds, and a record's documents go with it.
- Spec 023 (value and audit dates) adds spreadsheet columns to the same export; whichever lands second takes the other's columns in its column order.
