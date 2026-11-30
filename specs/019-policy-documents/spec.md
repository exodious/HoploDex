# Feature Specification: Documents on an Insurance Policy

**Feature Branch**: `fm/hoplodex-118-policy-documents`

**Created**: 2026-11-28

**Status**: Clarified

**Input**: GitHub issue #118, "Attach documents to an insurance policy": attach documents to an insurance policy as a firearm or an accessory can have them (the policy itself, declarations pages, riders or endorsements, schedules, appraisals sent to the insurer, correspondence), reusing spec 007's document handling unchanged.

## Source Request

From issue #118 (opened 2026-10-16), verbatim:

> ## Request
>
> Attach documents to an insurance policy, as a firearm or an accessory can have them: the policy itself, declarations pages, riders or endorsements, schedules, appraisals sent to the insurer, and correspondence. (Raised 2026-10-16.)
>
> ## Today
>
> - Documents belong only to a firearm or an accessory. `document_attachments` (`src-tauri/src/db/migrations/0001_initial.sql`) has `firearm_id` and `accessory_id`, with a check that exactly one is set, and `RecordRef` (`src-tauri/src/models/record.rs`), the owner that photos, documents and disposition history take, is `Firearm | Accessory`.
> - Only `FirearmRecordPage` and `AccessoryRecordPage` show `DocumentList`. `PolicyPage` has no documents section.
> - #54 says that policies can already have attached documents (`document_attachments.kind = 'policy'`). They can't: that `kind` column is on `pending_changes` (a form's unsaved input kept at a lock), not on documents.
>
> ## Questions for the spec
>
> - **Owner shape:** add `Policy` to `RecordRef`, or give documents an owner type of their own? `RecordRef` also names a record in mounts, lists and links, where a policy doesn't belong, so widening it may let a policy in where it shouldn't go.
> - **Schema:** a `policy_id` column on `document_attachments` (`ON DELETE CASCADE`), with the exactly-one check widened to three owners. That's a table rebuild, so after 0.1.0 it needs #115's rebuild support in the migration runner.
> - **Deleting a policy:** `PolicyDeleteDialog` has to say that the policy's documents go with it, and they're securely deleted, as a record's are.
> - **Reuse 007 unchanged:** the type allowlist (`services::document_types`), preview, consent before opening in another app, drops through `add_*_from_path`, and the 50-document limit (`MAX_DOCUMENTS_PER_RECORD`).
> - **Search:** `document_names_fts` (007 FR-015) maps a document's file name back to its firearm or accessory, so the collection and Accessories searches find a record by its documents' names. Should a policy's documents be searchable, and where? The Insurance page has no search today.
> - **Export and import:** export writes no documents today, for any record. Settle this together with #54's question of whether policy documents are exported.
> - **Pending changes:** a policy form's unsaved input is already kept at a lock (003 FR-039). Adding or removing a document saves at once, as it does on a record page, so presumably nothing changes here. Confirm that.
> - **Human seed and screenshots:** seed a policy with a document in `examples/human_seed.rs`, and add the policy's documents section to the screenshot walk.
>
> Related: #54 (policy import and export; its documents question rests on this), #53 (record identifiers; `document_attachments` is one of the tables listed), #30 (restoring individual records), #115 (table rebuilds in migrations), spec 007 (document preview).

Recorded on the issue since (2026-10-18, from spec 009, PR #125): letting a policy own documents changes `document_attachments`' owner `CHECK`; after 0.1.0 that is a rebuild of the table as a new upgrade step, which the runner supports (`src-tauri/src/db/migrations/README.md`, "Changing a table: the rebuild"), and documents carry a `uid` now (#53). And (2026-11-28, from spec 017, PR #286): a policy's documents section reuses the document row and the confirmation before opening in another app as 017 left them.

The owner put #118 on the 0.2.0 milestone on 2026-11-28, wanting as many features done for 0.2.0 as possible without sacrificing quality.

## Clarifications

### Session 2026-11-28

Settled by investigation (facts about the code, not choices):

- Q: Do policies have documents today? → A: No. Only firearms and accessories own documents; the `kind = 'policy'` #54 mentions is on the store of a form's unsaved input, not on documents.
- Q: Does adding or removing a policy's document change how a policy form's unsaved input is kept at a lock (003 FR-039)? → A: No. Documents are on the policy's page, not in its form, and each one is saved (or deleted) the moment it is added (or removed), as on a firearm's or accessory's page. The form's draft is kept exactly as before.
- Q: Who owns a document now? → A: Exactly one of a firearm, an accessory or an insurance policy, never none and never two (FR-001).

The owner's answers, to the options and recommendations put to them:

- Q: Where does a policy's Documents section go on its page? → A: In a column beside the policy card, as the Documents column on a firearm's or accessory's page, moving below the card where the window is too narrow for two columns, as those pages do; chosen for consistency (FR-002).
- Q: How does the policy's delete dialog say its documents go too? → A: A line below the dialog's description, shown only when the policy has documents, giving how many: "Its 5 documents are deleted with it, and can't be recovered." ("Its document is…" for one). A policy without documents says nothing about them (FR-006).
- Q: Does the Insurance page's list of policies show how many documents each has? → A: No. The policy cards on the Insurance page are unchanged; the policy's name already opens its page (FR-014).
- Q: Can a policy's documents be found by a search, and where? → A: Not in this feature. No search finds a policy's documents, and they never make a firearm or an accessory match the collection or Accessories search. A search on the Insurance page is its own issue, #290 (FR-009).
- Q: Does export write a policy's documents? → A: Not yet. Export writes no documents today for any owner, and a policy's are no exception; exporting documents, a policy's with the other records', is tracked by #291 (FR-010).

The owner gave all five answers together on 2026-11-29 ("D1 B (for consistency), D2 A, D3 A, D4 A, D5 A"), and the points settled by investigation stand.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Keep a policy's paperwork with the policy (Priority: P1)

A collector's firearms are insured under a rider on their homeowner's policy. The insurer has sent the declarations page, the rider itself, a schedule of the insured firearms and, after a claim question, a letter. Today the collector can attach these only to one of the firearms, where they don't belong, or keep them outside HoploDex. With this feature they open the policy's own page and attach each one there, exactly as they attach a receipt to a firearm: by choosing files or dropping them on the window. Each one is then listed on the policy's page, where they preview it inside HoploDex, open it in another app after the operating system's confirmation, or delete it.

**Why this priority**: It is the whole request. Without it, the policy's own paperwork has no place in the collection.

**Independent Test**: Open a policy's page, attach a PDF by the file chooser and a TIFF by dropping it, preview each, open the PDF in another app (confirming in the operating system's dialog), delete one, and check the policy's page lists what is left. Close and reopen the database and check the remaining document is still there.

**Acceptance Scenarios**:

1. **Given** a policy with no documents, **When** the user opens its page, **Then** it shows a Documents section with an Attach button and an empty-state drop area worded for a policy's paperwork.
2. **Given** a policy's page, **When** the user attaches a file of a document type (PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument) by the file chooser or by dropping it on the window, **Then** it is stored with the policy, encrypted with the rest of the database, and appears in the policy's Documents list with its kind and the date it was added.
3. **Given** a policy's page, **When** the user attaches or drops a file that isn't a document type (a program, a script, a web page, a macro-enabled Office file, or a file whose content isn't what its name says), **Then** it is refused with the same message a firearm's page gives, and nothing is stored (007 FR-016).
4. **Given** a policy's page, **When** the user drops a photo (JPEG, PNG, HEIC or another photo type), **Then** it is refused with a message that says it wasn't attached and which document types a policy takes, since a policy has no photos (FR-007).
5. **Given** a policy's document, **When** the user activates its name or chooses "Preview" or "Open in another app…" from its row's "More actions" menu, **Then** it behaves exactly as a firearm's document does, including the operating system's own confirmation before a copy is written for another app (017 FR-001 to FR-008; 007 FR-008, FR-012, FR-017).
6. **Given** a policy's document, **When** the user deletes it and confirms, **Then** it is removed from the list and securely deleted from the database file, as a firearm's document is (001 FR-010).
7. **Given** a policy that already has 50 documents, **When** the user tries to attach another, **Then** the Attach button is unavailable with the reason, a drop is refused with the same message a full firearm's page gives (worded for a policy), and nothing is stored (001 FR-010, amended 2026-10-11).
8. **Given** a policy whose documents together are near the most one owner's attachments may total, **When** the user attaches one that would go past it, **Then** it is refused with a message worded for a policy, and nothing is stored (001 FR-010, amended 2026-11-04).
9. **Given** any control in the policy's Documents section, **When** the user works by keyboard alone or with a screen reader, **Then** every action can be reached and used, and each control's accessible name names its document, as on a firearm's page.

---

### User Story 2 - Delete a policy and its documents together (Priority: P1)

The collector deletes an old policy they replaced years ago. Its documents go with it, and the delete dialog says so before they confirm, so they are never surprised to find the declarations page gone. Nothing of the deleted documents is left readable in the database file.

**Why this priority**: Deleting a policy already exists; once a policy can own documents, deleting it without saying so would lose the user's paperwork silently, and leaving the deleted documents readable in the file would break the app's data-handling rules.

**Independent Test**: Give a policy two documents, open its delete dialog and check it says the documents are deleted with it; confirm; check the documents are gone, that the firearms scheduled under it were handled as chosen, and that neither the documents' content nor their names remain in the database file.

**Acceptance Scenarios**:

1. **Given** a policy with documents, **When** the user opens its delete dialog, **Then** the dialog says how many documents are deleted with it and that they can't be recovered (FR-006); a policy with no documents says nothing about documents.
2. **Given** that dialog, **When** the user confirms, **Then** the policy and every one of its documents are deleted in one step, and the firearms and accessories scheduled under it are moved or unscheduled as the user chose (001 FR-034, 006 FR-009, unchanged).
3. **Given** a deleted policy's documents, **When** the database file is examined, **Then** none of their content or file names can be found in it (as 004 SC-005 and 007 research.md §19 hold for a deleted firearm).
4. **Given** the user cancels the delete dialog, **When** they look at the policy's page, **Then** the policy and all its documents are still there.

---

### User Story 3 - An older database keeps every document when it is upgraded (Priority: P1)

The collector updates HoploDex and opens their database, made with 0.1.x. The app makes its usual backup before upgrading (009), upgrades the database, and every firearm's and accessory's document is still there, with the same name, kind, date and content, still previewable and openable as before. Their policies now have an empty Documents section.

**Why this priority**: The owner of a document becomes one of three, which changes how documents are stored; the upgrade must not lose or change one document, and it is the first upgrade step after a release.

**Independent Test**: Open a copy of each stored 0.1.x release database with this build, check a backup in the older layout was made first, and check every document row is unchanged, still found by the collection and Accessories searches by its name, and still opens.

**Acceptance Scenarios**:

1. **Given** a database from 0.1.0 or 0.1.1, **When** it is opened with this build, **Then** a backup is made before the upgrade (009 FR-013), the upgrade runs in one step that either completes or leaves the file as it was (009 FR-020), and every document keeps its owner, name, type, date, identifier and content.
2. **Given** that upgraded database, **When** the user searches the collection or the Accessories page by a word in a document's name, **Then** the same records are found as before the upgrade (007 FR-015).
3. **Given** the upgrade fails part way, **When** the user is told, **Then** the database file is unchanged and still opens with the build that made it (009, unchanged).

---

### User Story 4 - A policy's documents stay out of search and export, for now (Priority: P3)

The collector searches the collection for a word that is only in the name of a policy's letter, and exports the collection to a spreadsheet. Neither brings up the policy's documents: the search finds no firearm or accessory through them, and the export writes none of them, as it writes no firearm's or accessory's documents. A search on the Insurance page (#290) and exporting documents with every record's (#291) are their own issues.

**Why this priority**: It keeps a policy's documents from leaking into results where they don't belong; the features that would use them are tracked separately.

**Independent Test**: Give a policy a document whose name has a word no record has; search the collection and the Accessories page for it; export the collection; check nothing is found and nothing of the document is in the export.

**Acceptance Scenarios**:

1. **Given** a policy's document whose name holds a word no firearm or accessory has, **When** the user searches the collection or the Accessories page for that word, **Then** nothing is found (FR-009).
2. **Given** a database with a policy's document, **When** the user exports the collection, **Then** neither the document's name nor its content is in anything the export writes (FR-010).
   _Superseded by [spec 025](../025-export-documents/spec.md): the export now writes the document._

---

### Edge Cases

- **A policy deleted in another way**: there is no other way; a policy is deleted only through its delete dialog, which deletes its documents too (FR-005).
- **A previewed policy document when the policy is deleted**: the preview is in front of the page, so the delete dialog can't be reached until it is closed; nothing of the preview outlives the document (007, unchanged).
- **A document dropped while the policy's edit form is open**: the form is a dialog in front of the page; as on a firearm's page, a drop is taken only by the page in front (007 contracts/ui-document-preview.md §6, unchanged), and the form's unsaved input is unaffected.
- **The database locks while the policy's page is open**: as on a firearm's page, the list is cleared, any copy opened in another app is deleted (007 FR-011), and a policy form's unsaved input is kept (003 FR-039, unchanged). Every document already attached is saved.
- **The same file attached to a policy and to a firearm**: they are two separate documents with their own owners; deleting one leaves the other.
- **A firearm or accessory scheduled under a policy is deleted**: the policy's documents are unaffected; only the deleted record's own documents go.
- **A policy with documents is the one a firearm's page links to**: the firearm's page is unchanged; the policy's documents are on the policy's page, reached from the link.
- **A backup or restore**: a backup holds the whole database, so a policy's documents are in it and come back with a restore, as a firearm's do (003, unchanged).
- **Import replacing a policy's details** (once 016 lands): the policy's documents are kept, as a firearm's are when import overwrites its details.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each document MUST belong to exactly one owner: a firearm, an accessory or an insurance policy. The database MUST refuse a document with no owner or more than one.
- **FR-002**: A policy's page MUST have a Documents section that lists the policy's documents and lets the user attach (by the file chooser or by dropping files on the window), preview, open in another app and delete them, using the same list, rows, menu, viewer and dialogs as a firearm's and an accessory's pages, as specs 007 and 017 left them. The section is a column beside the policy card, laid out as a firearm's page lays out its Documents column, and moves below the card at the same narrow window widths.
- **FR-003**: Every rule 007 and 001 set for a document MUST apply to a policy's document unchanged: the document types and the content check at attaching and again before opening (007 FR-016, FR-017), the most one document may be (30 MiB), the most documents one owner may have (50), and the most one owner's attachments may total (1 GiB) (001 FR-010, as amended), the preview (007), and the operating system's own confirmation before a copy is written for another app, with the copy deleted when the database is closed or locked (007 FR-008 to FR-012; 017 FR-005 to FR-008). Messages that name the owner MUST call it a policy ("This policy has 50 documents, the most it can have.").
- **FR-004**: The policy's empty Documents section MUST suggest what belongs there in a policy's terms (for example the policy, declarations pages, riders, schedules and correspondence), where a firearm's suggests receipts and bills of sale.
- **FR-005**: Deleting a policy MUST delete all its documents in the same step, and MUST leave none of their content or file names readable in the database file, as deleting a firearm does for its own (001 FR-010; 004 SC-005; 007 research.md §19). Moving or unscheduling the records scheduled under it is unchanged (001 FR-034, 006 FR-009).
- **FR-006**: When the policy has documents, its delete dialog MUST say, before the user confirms, how many documents are deleted with it and that they can't be recovered, in a line below the dialog's description ("Its 5 documents are deleted with it, and can't be recovered."; "Its document is deleted with it, and can't be recovered." for one), whether or not records are scheduled under it. A policy without documents says nothing about documents.
- **FR-007**: A photo dropped on a policy's page MUST be refused with a message saying it wasn't attached and which document types a policy takes; a policy has no photos, and nothing is stored.
- **FR-008**: Opening a database made by an earlier release MUST upgrade it with a backup made first, in one step that keeps every existing document's owner, name, type, date, identifier and content, and that either completes or leaves the file unchanged (009 FR-013, FR-020, FR-023). The firearm and accessory searches MUST find the same records by document names after the upgrade as before.
- **FR-009**: A policy's document MUST NOT make any firearm or accessory appear in the collection or Accessories search results; those searches keep finding a record only by its own documents' names (007 FR-015). No search finds a policy's documents in this feature; a search on the Insurance page is #290..
  _Amended by [spec 024](../024-insurance-search/spec.md): the Insurance page's search finds a policy by its details and its documents' names (FR-001 to FR-005). The collection and Accessories searches are unchanged._
- **FR-010**: Export MUST NOT write a policy's documents yet, as it writes no firearm's or accessory's; exporting documents, a policy's with every other record's, is tracked by #291. Import MUST keep a policy's documents when it changes the policy's details.
  _Superseded by [spec 025](../025-export-documents/spec.md): the export writes every record's documents, a policy's included. Import still keeps a policy's documents._
- **FR-011**: Adding or removing a policy's document MUST be saved at once and MUST mark the database as having changes since its last backup, as a firearm's document does (003). A policy form's unsaved input kept at a lock (003 FR-039) is unchanged.
- **FR-012**: Nothing in a log line about a policy's document may name the document, the policy or its content (013 FR-016, unchanged).
- **FR-013**: The human-testing seed MUST include a policy with at least one document, and the screenshot walk MUST include a policy's page with its Documents section.
- **FR-014**: The Insurance page's policy cards MUST stay as they are: they show no documents and no count of them.

### Key Entities

- **Document**: a file stored inside the encrypted database, with its name, type, the date it was added, a stable identifier (009) and its content. Its owner is now exactly one of a firearm, an accessory or an insurance policy. A policy's documents are deleted with the policy.
- **Insurance policy**: unchanged in its own details; it now owns zero to 50 documents.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user can attach a document to a policy, preview it and open it in another app in the same number of steps as for a firearm's document.
- **SC-002**: 100% of the documents in each stored 0.1.x release database are present and unchanged after the upgrade, and a backup in the older layout exists before it.
- **SC-003**: After a policy with documents is deleted, none of its documents' content or names can be found in the database file.
- **SC-004**: A policy's Documents section lists up to 50 documents within the app's action budget (≤1s) on a collection of 10,000 items, and the collection search stays within its budget (≤500ms) with policies holding documents.
- **SC-005**: Every control in a policy's Documents section is reachable and usable by keyboard alone and has an accessible name that says which document it acts on.

## Assumptions

- A policy's page is where its documents live; the Insurance page's cards (FR-014), the policy's edit form and a firearm's coverage section stay as they are, apart from the link a firearm's page already has to its policy.
- The document types stay as 007 set them. A scan sent as a JPEG or PNG is not a document type and can't be attached to a policy, as it can't be attached to a firearm as a document; a policy has no photos.
- Spec 016 (policy import and export, #54) is expected to merge first; where it says policies have no documents, it gets a one-line amendment note pointing here.
- Restoring individual records (#30), a search on the Insurance page (#290) and exporting documents (#291) are not part of this feature.
