# Feature Specification: Calmer Document Opening

**Feature Branch**: `fm/hoplodex-119-calmer-document-opening`

**Created**: 2026-11-28

**Status**: Draft

**Input**: GitHub issue #119, "Document opening: fewer controls per document, and a shorter, calmer "Open in another app" confirmation". A refinement of spec 007 (document preview): each document row offers fewer ways to open the same document, and the operating system's confirmation before a document is opened in another app is shorter and less alarming, without changing when it is asked or who can answer it.

## Clarifications

### Session 2026-11-28

- Q: Amend 007 in place, or write a new spec? → A: A new spec, this one. CLAUDE.md sends a `needs spec` issue through `/speckit-specify`, and a merged spec gets only one-line `_Amended by_` notes beside what changed (007 FR-008, FR-009, FR-012, FR-013, the scenarios quoting them, and 007 contracts/ui-document-preview.md §1 and §4).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Open a document from its row without a crowd of controls (Priority: P1)

A collector looks over a record's documents in the narrow Documents column. Today each row has the document's name, which previews it or opens it in another app depending on this computer's setting, a "Preview" button, an "Open in another app…" button and a delete button, so most rows wrap onto two lines and three of the four controls open the same document. After this feature the name is still the main way to open a document, and the other way of opening it is still on the row, with fewer controls.

**Why this priority**: The owner's first complaint: three clickable elements that open one document take up the column and may confuse.

**Independent Test**: With each setting, look at a record with a previewable PDF, a TIFF, a text document, a Word document, a PDF while PDF preview is off on this computer, and a pre-007 file that isn't a document type; count each row's controls, and open each document both ways from its row.

**Acceptance Scenarios**:

1. **Given** the setting is "Preview in HoploDex" and a previewable document, **When** the user activates its name, **Then** it is previewed (as 007 FR-013).
2. **Given** the setting is "Preview in HoploDex" and any document that can be opened, **When** the user chooses "Open in another app…" from its row, **Then** the native confirmation is asked exactly as before (007 FR-008, FR-012), and the document opens only if the user confirms.
3. **Given** the setting is "Open in another app", **When** the user activates a document's name, **Then** it is opened in another app as 007 FR-012 says, asking only for the session's first.
4. **Given** the setting is "Open in another app" and a previewable document, **When** the user chooses "Preview" from its row, **Then** it is previewed, and nothing is asked.
5. **Given** a document that can't be previewed on this computer (a Word document, a spreadsheet, or a PDF while PDF preview is off), **When** the user looks at its row under either setting, **Then** the row says it can't be previewed, and "Open in another app…" is reachable from the row.
6. **Given** a document stored before 007 that isn't a document type, **When** the user looks at its row, **Then** nothing on the row opens it, the row says why, and it can still be deleted.
7. **Given** any row, **When** the user works by keyboard alone, **Then** every action on the row can be reached and used, and each control's accessible name names the document.

---

### User Story 2 - A short, calm confirmation before opening in another app (Priority: P1)

The collector wants to print an appraisal, so they choose "Open in another app…". The operating system's own dialog names the document and says, in a couple of short sentences, what happens: a copy is put on this computer where other apps can read it, and HoploDex deletes its copy when the database is closed or locked, so changes made in the other app aren't kept. It reads as information, not as an alarm, so they neither skip it nor cancel out of fear that their documents are locked inside HoploDex.

**Why this priority**: The owner's second complaint: today's text runs to about 150 words, so it isn't read, and it alarms, so it gets cancelled. The document came from a computer in the first place, and a database can be carried to another computer and previewed there, so the dialog guards one route out of several.

**Independent Test**: Choose "Open in another app…" on a PDF with each setting; check the dialog's title names the document and its text is the agreed short wording; cancel and check nothing was written or started; confirm and check the document opens.

**Acceptance Scenarios**:

1. **Given** any document that can be opened, **When** the user chooses "Open in another app…", **Then** the operating system's dialog names the document and says only what FR-005 lists, before any copy is written.
2. **Given** that dialog, **When** the user cancels, **Then** no copy is written and no other app is started (unchanged, 007 US2-2).
3. **Given** the setting is "Open in another app" and this is the session's first open in another app, **When** the dialog is shown, **Then** it also says it won't ask again until the database is closed or locked (unchanged).
4. **Given** the dialog, **When** it is shown, **Then** it is of the kind FR-007 names.

---

### User Story 3 - Choosing the setting asks with the same short wording (Priority: P2)

The collector sets this computer to open documents in another app. The same dialog asks, in the same short wording, adding only that the setting applies to every database on this computer and that they'll be asked once each time a database is opened or unlocked.

**Why this priority**: The setting's confirmation has the same problem as the per-document one, and sharing one wording keeps the two consistent.

**Independent Test**: In Database settings, change "Open documents" to "Open in another app"; check the dialog's text; cancel and check the setting stays; repeat and confirm.

**Acceptance Scenarios**:

1. **Given** the setting is "Preview in HoploDex", **When** the user changes it to "Open in another app", **Then** the operating system's dialog says what FR-005 lists, that the setting applies to every database on this computer, and that they'll be asked once each time a database is opened or unlocked; the setting changes only if the user confirms (unchanged, 007 FR-012).
2. **Given** that dialog, **When** the user cancels, **Then** the setting stays "Preview in HoploDex".
3. **Given** the setting is "Open in another app", **When** the user changes it back, **Then** nothing is asked (unchanged).

---

### User Story 4 - The full explanation is there for whoever wants it (Priority: P3)

A collector who wants to know more about what opening in another app means (the other app's own recent-files lists, autosaves and cloud sync, or a document that loads a picture from the internet) finds it explained in HoploDex's guide, "About databases and security", which Database settings links to beside the "Open documents" setting.

**Why this priority**: The short dialog leaves out consequences 007 FR-009 required in full; they stay true, so they belong somewhere a user can find them, but they are not needed to decide.

**Independent Test**: Open Database settings, follow the guide link beside "Open documents", and check the guide's section says each of 007 FR-009's four consequences.

**Acceptance Scenarios**:

1. **Given** Database settings is open, **When** the user follows the link beside "Open documents", **Then** the guide opens, and its section on opening documents in another app explains each of 007 FR-009's (a) to (d).

---

### Edge Cases

- **A long or crafted file name**: the dialog's title shows the stored name cleaned of control and text-reordering characters and cut to 120 characters, as today (007 contracts/ui-document-preview.md §4).
- **PDF preview turned off while a record is shown** (a copy caught on macOS, or the viewer missing): the record's lists reload and the PDFs' rows show that they can't be previewed, with "Open in another app…" still reachable (007 FR-003a).
- **A record whose only documents can't be opened**: each row still has its name (plain text), the reason and delete.
- **The session's confirmation**: with the setting "Open in another app", the second open in a session asks nothing, and a lock, close or switch makes the next one ask again (unchanged, 007 FR-012).
- **A compromised interface**: it still can't answer either dialog or put another name in it (unchanged, 007 FR-008).
- **The viewer**: its footer still offers "Open in another app…" (007 FR-007), and it asks the same short dialog.
- **Insurance policy documents (#118)**, once built, reuse the document list and the dialog, so this applies to them too.

## Requirements *(mandatory)*

### Functional Requirements

**The document row**

- **FR-001**: Each document row MUST have the document's name as the control that opens it the way this computer's setting says (unchanged from 007 FR-013's first sentence), a delete control (unchanged), and [NEEDS CLARIFICATION: what else the row holds for the other way of opening it: (A) one button for the other way, labelled "Open in another app…" when the name previews and "Preview" when the name opens in another app; (B) the name always previews, and "Open in another app…" is the only other button, so the setting no longer changes the row; or (C) a "More actions" menu beside delete holding "Preview" and "Open in another app…"].
- **FR-002**: Whatever the setting, each previewable document MUST offer "Preview", and each document that can be opened "Open in another app…", from its row; the one the name doesn't do MUST be reachable from the row in at most two steps. This restates 007 FR-013's "so either is one choice away".
- **FR-003**: A document that can't be previewed on this computer (its type isn't previewed, or it is a PDF while PDF preview is off) MUST still reach "Open in another app…" from its row under either setting, and a document that isn't a document type MUST offer nothing that opens it, with the reason shown, as today.
- **FR-004**: The row MUST still show which documents can be previewed and why one can't be opened (007 FR-013's last sentence, and the meta line of 007 contracts/ui-document-preview.md §1).
- **FR-005**: Every control on the row MUST be reachable and usable by keyboard, with an accessible name that names the document, and an unavailable action MUST give its reason (007 contracts/ui-document-preview.md §1 and §8).

**The confirmation**

- **FR-006**: The confirmation before a document is opened in another app MUST say, in plain, calm words and no more than three short sentences: [NEEDS CLARIFICATION: which of 007 FR-009's consequences the dialog keeps. Proposed: (a) a copy is put on this computer, where other apps can read it, and (d) HoploDex deletes its copy when the database is closed or locked or HoploDex quits, so changes made in the other app aren't kept; (b) the other app's own copies and records and (c) its internet access move to the guide (FR-011)].
- **FR-007**: The confirmation MUST be shown as [NEEDS CLARIFICATION: the operating system's warning dialog, as today, or its informational dialog].
- **FR-008**: The confirmation for choosing "Open in another app" as this computer's setting MUST use the same wording as FR-006, adding only that the setting applies to every database on this computer and that the user will be asked once each time a database is opened or unlocked. The per-document confirmation keeps its one added line for the session's first open with that setting.
- **FR-009**: Everything else about the confirmation MUST stay as 007 FR-008 and FR-012 define it: it is the operating system's dialog, shown from HoploDex's trusted side, naming the stored file name (cleaned and cut as today); only the user's answer in it lets a copy be written; cancelling writes nothing and starts nothing; its buttons are "Open in another app" and "Cancel"; and it is asked exactly when it is asked today, every time with "Preview in HoploDex", and once per session with "Open in another app".
- **FR-010**: The confirmation for exporting to a folder that may be on another computer, which shares the same dialog code, MUST NOT change.

**The full explanation**

- **FR-011**: HoploDex's guide, "About databases and security", MUST have a section on opening documents in another app that explains each of 007 FR-009's four consequences, and Database settings MUST link to the guide beside the "Open documents" setting.

### What this leaves out

- No change to when the confirmation is asked, to the setting's values or where it is kept, to how and where the copy is written and deleted, or to which documents can be opened (007 FR-010 to FR-012, FR-016, FR-017).
- No new control in the native dialog: it keeps two buttons, so it has no "Learn more" (the guide is linked from Database settings instead, FR-011).
- No change to the viewer beyond the dialog it asks.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A document row has at most three controls (the name, one other, delete), against four today, for every row type under either setting.
- **SC-002**: The per-document confirmation's text is at most 50 words (the session's added line included), and the setting's at most 75, against about 150 each today.
- **SC-003**: For every document row type (previewable, not previewable, PDF while PDF preview is off, not a document type) under both settings, both ways of opening a document that can be opened in that way are reachable from its row by mouse and by keyboard alone.
- **SC-004**: The confirmation is asked in exactly the cases it is asked today: every "Open in another app…" with "Preview in HoploDex", and only the session's first with "Open in another app", asked again after a lock, close or switch; and no copy is written before the user confirms.

## Assumptions

- No change to stored data, the database schema, commands or their shapes: the row's controls are the interface's, and the dialog's text and kind are built in Rust as today. No new dependency.
- The text is in English only, as all of HoploDex's text is.
- The native dialog isn't part of the screenshot walk (the web view doesn't draw it), so it is captured by hand on each operating system for the pull request.
- 007 FR-009's consequences are all still true; the change is which of them the dialog says and which the guide says.

## Relationship to Earlier Features

This feature amends `specs/007-document-preview/`:

- **FR-008**: "Open in another app…" stays available from the record's document list (now from the row as FR-001 says) and from the preview; its confirmation states the consequences FR-006 lists, not FR-009's.
- **FR-009**: the confirmation says what FR-006 lists, and the guide explains all four consequences (FR-011).
- **FR-012**: changing the setting shows FR-008's wording; when the confirmation is asked is unchanged.
- **FR-013**: "Whatever the setting, each previewable document MUST also offer 'Preview', and each document 'Open in another app…', so either is one choice away" is restated by FR-001 to FR-003.
- **User Story 2** (its narrative and scenarios 1 and 4) and **User Story 3** (scenarios 2, 3 and 5) quote FR-009 or the row's buttons.
- **contracts/ui-document-preview.md** §1 (the row's controls) and §4 (the native confirmation's text and kind).

## Source Request

GitHub issue #119, "Document opening: fewer controls per document, and a shorter, calmer "Open in another app" confirmation" (labels `enhancement`, `needs spec`; milestone 0.2.0). No decisions were recorded on the issue. It is reproduced verbatim below.

> ## Request
>
> A refinement of spec 007 (document preview), raised 2026-10-16, in the owner's words:
>
> > From a record page, the document can be opened from 3 different clickable elements: the name of the doc (which previews or opens in an external app depending on the setting), a preview button, and an open in another app button. This takes up screen real estate and may be confusing to the user. The other thing is the system dialog to confirm opening in another app (whether for the setting or the per session message) is far too wordy, and far too scary for the user. Being too wordy, the user is unlikely to read it all. And being too scary means they may just cancel and think their documents are locked up in the database. The documents had to be on the user's computer in the first place in order to get them into the database, so the content was already exposed outside the app at some point or another. The database portability means they can open it on another computer and maybe just leverage the preview feature, and maybe that other computer isn't encrypted etc. The dialog needs to convey the relevant information more succinctly and without potentially freaking the user out.
>
> ## Today
>
> **Three ways to open one document.** Each row of `DocumentList` (`src/features/media/DocumentList.tsx`) has:
> - the document's name, which previews it or opens it in another app depending on this computer's "Open documents" setting;
> - a **Preview** button (for previewable types);
> - an **Open in another app…** button;
> - plus the delete button.
>
> That's what 007 FR-013 asks for: "Whatever the setting, each previewable document MUST also offer 'Preview', and each document 'Open in another app…', so either is one choice away." FR-008 also requires "Open in another app…" from the record's document list, and FR-007 puts it in the preview as well.
>
> **The native confirmation.** `services::consent` builds the text, and it's shown as a `Warning` dialog. Both versions run to about 150 words:
> - **Opening one document:** "HoploDex will put an unprotected copy of this document on this computer…", then four bullets, then the once-per-session line.
> - **Choosing the setting:** "Each document you open will be copied, unprotected, …", the same four bullets, then "You'll be asked once each time a database is opened or unlocked."
>
> The four bullets are FR-009's (a) to (d), which the spec requires to be stated in full:
> - other apps and the account can read the copy;
> - the other app may keep its own copies and records;
> - the other app may connect to the internet;
> - HoploDex deletes its copy at close, lock or quit, and edits aren't kept.
>
> ## Why it should change
>
> - The document came from this computer, or another one, in the first place, so its content was already outside the app before it was attached.
> - A database can be carried to another computer, possibly one with no disk encryption, and previewed there. The dialog guards one route out of several and can't make the document safer than that.
> - Long text doesn't get read. Alarming text gets cancelled, and a user who cancels may conclude their documents are locked inside HoploDex.
>
> ## Questions for the spec
>
> - **Row controls:** how many controls should a row have? Options:
>   - The name opens the document by the setting, with one secondary action for the other way (its label follows the setting: "Open in another app…" when the name previews, "Preview" when the name opens externally).
>   - The name always previews, and "Open in another app…" is the only button.
>   - The other actions move into a row menu (`Menu.tsx`) beside delete.
>
>   Whichever is chosen, FR-013's "one choice away" needs restating. An unpreviewable document (Word, spreadsheets, or a PDF while PDF preview is off on this computer) still needs a way to reach "Open in another app…".
> - **The dialog's content:** which of FR-009's four consequences have to be said, and which can be dropped or folded together?
>   - Candidates to keep, in one short sentence each: an unprotected copy is put on this computer, and HoploDex deletes its copy when the database is closed or locked.
>   - The other two (the other app's own copies, and its internet access) are true of any file the user opens in any app. Do they need saying at all?
>   - Is a "Learn more" (for example a section in the guide) the place for the full explanation?
> - **Tone:** should the dialog stay a `Warning`, or become an informational dialog? Should it say plainly that the documents aren't locked in, and that Preview still works?
> - **Two dialogs or one wording:** the per-document dialog (with and without the once-per-session line) and the setting's dialog should probably share one short form. The setting's dialog must still say that the setting applies to every database on this computer.
> - **What stays (security):**
>   - The confirmation is still the OS's native dialog, from Rust, naming the stored file name (`display_name`'s control-character and bidi cleaning, its 120-character cut). The web view still can't answer it.
>   - The rules for when it's asked stay as they are (FR-012, `needs_consent`): once per session with the setting, every time without it.
>   - Only the text and the dialog's kind change. Is that the whole scope?
> - **Spec record:** amend 007's FR-008, FR-009 and FR-013, its user stories' scenarios that quote them, and `contracts/ui-document-preview.md` §4, with dated notes (CLAUDE.md's rule for merged specs), or write a small new spec?
> - **Tests and screenshots:**
>   - `services::consent`'s unit tests pin the text, and E2E specs check the row's buttons. Both need updating.
>   - The screenshot walk shows the row, so the PR needs before/after screenshots of it.
>   - The native dialog itself isn't in screenshots; attach one per OS to the PR by hand.
>
> Related: spec 007 (document preview), #118 (policy documents reuse 007's consent and document list unchanged, so this applies there too).

The decisions recorded for it are in Clarifications above.
