# Feature Specification: Audit Mode, and Undo for Mark Verified and Still Current

**Feature Branch**: `fm/hoplodex-364-audit-mode`

**Created**: 2026-12-06

**Status**: Final, with the owner's decisions of 2026-12-06 in

**Input**: GitHub issue #364, "An audit mode for verifying every item in turn, and undo for Mark verified and Still current".

## Source Request

From issue #364 (opened 2026-12-04), the owner's request verbatim:

> it would be helpful if there was some kind of mode for facilitating audits (I think we called it verification in the app), like I'm going to audit the whole inventory and I just want to navigate through every item and click the mark verified text. Also those one click things like mark verified need an undo - so long as the same page is visible where whichever thing was clicked (not in edit mode), the same kind of revert option should show up as when on the edit screen. I think this is just the mark verified and still current texts. Maybe those would just move off of that screen and into whatever this other audit mode turns into?

The issue's context and asks: spec 023 (#243, #244) added review dates, so a record page's **Mark verified** (Last verified becomes today) and **Still current** (Value updated becomes today) act in one click, and the selection bar can Mark verified many records at once, with Undo. A one-click action on a record page has no undo, unlike a field changed in the edit form, which shows a revert. Asked for: (1) an audit (verification) mode that goes through every item one after another and marks each verified without returning to the list; (2) undo for the record page's one-click actions while the same page is showing and not in edit mode; (3) possibly moving those actions off the record page into the audit mode, if the mode makes them redundant. Open questions: what the mode walks through (whole collection, the current list, or only items out of date; firearms and accessories together or apart; disposed items left out as bulk Mark verified does); what each step shows, how the user moves on, and whether progress is kept; whether Still current belongs in the mode; whether the record page keeps its one-click actions.

Issue #314 (the unused `verificationDue` flag on list summaries) is related and is **not** settled here: nothing in this feature reads the flag (FR-002).

## What is true today

Checked in the code on 2026-12-06.

- A record page shows **Last verified** with **Mark verified** under it (active records only), and the replacement value with its date and **Still current** under it (active records with a value). Each acts at once. The only feedback is a toast that goes after about 4 seconds, and nothing puts the old date back (023 FR-003, FR-006).
- Marking a record verified also marks every active record mounted on it, at any depth, and the message says how many (023 FR-008). A disposed record is never marked.
- The selection bar's Mark verified has **Undo**, offered until the next selection or until the page is left (023 FR-007).
- The edit form marks a field that differs from what is saved with a **Changed** tag and a revert arrow, named "Revert <field> to “<saved value>”" (014 FR-006, FR-010).
- The Collection page has a **Slideshow** button. The shell keeps the slideshow's place until the database closes, and going back from a record resumes it (030 FR-001, 030 research.md §7). No other page has one.
- The Filter has *Last verified: Over <period> ago*, with the period from the database's "an item is due for a check after" setting (023 FR-013), and a storage location filter (029). Sort has *Last verified*, oldest first. The Collection list hides disposed firearms unless its filter shows them.

## Clarifications

### Session 2026-12-06

The owner was given thirteen numbered choices, each with its options and a recommendation, and answered: **"audit mode all recommended"**. So the option recommended in each was chosen. Each, as it was put to them:

1. **What the walk covers: A.** "The list as it is on screen. The walk goes through the records the list shows now, in its order. To audit everything, clear the search and filters. To audit only what is out of date, set Filter to *Last verified: Over a year ago*. To audit one safe or shelf, filter by storage location." The `verificationDue` flag (#314) is not used (FR-002).
2. **Disposed items: A.** "Always left out. Nothing can be verified on a disposed record, so a step for one would have no action. This holds even if the Filter shows disposed items."
3. **Firearms and accessories: A.** "Each page audits its own list. **Audit** on Collection walks firearms. **Audit** on Accessories walks accessories, with that page's filters. When the firearm run finishes, its summary offers *Audit accessories*."
4. **Records mounted on the one being verified: A.** "Keep that [marking them with it], and don't show those records again in this run. The step says what else will be verified. An accessory verified that way is passed over when the walk reaches it, and the summary counts it."
5. **How it starts: A.** "An Audit button in the toolbar, beside Slideshow, on the Collection and Accessories pages. It starts from the first item of the list. If a run is still held the button reads **Resume audit** and offers *Start over*."
6. **What each step shows: A.** "The record's own page under an audit bar", holding the position, a progress bar, **Previous**, **Next**, **Mark verified & next** and **Close**.
7. **Marking and moving on: A.** "Mark verified marks and moves to the next item at once. **Next** moves on without marking, which counts as skipped. **Previous** goes back. Keys: ← and → move, Esc closes, and Enter on the focused primary button marks. Single-record actions need no confirmation dialog."
8. **Progress when leaving part way: A.** "Kept until the database closes or locks. The audit remembers its position and which items were marked or skipped, like the Slideshow. Items verified today are also passed over when a run starts. Nothing is saved to the database except the verified dates themselves."
9. **Undo inside the audit: A.** "One Undo for the last mark, in the bar", restoring that record's previous date and those of the mounted records marked with it, then showing the item again, until the next mark.
10. **The end of the run: A.** "A summary": "44 verified · 3 skipped · 2 already verified today", a note when mounted records were verified with their firearms, the skipped items as links, and the buttons **Audit the skipped**, **Audit accessories** (after a firearm run) and **Back to Collection**. An item that isn't where it should be gets no mark of its own: it is skipped.
11. **Still current in the audit: A.** "Not in the bar. The record page's Still current is on screen anyway, under the value, and keeps its own undo."
12. **The record page keeps its one-click actions: A.** "Keep both." The issue's third ask (moving them into the mode) is declined.
13. **The undo on the record page: A.** "A Changed tag and revert arrow beside the date's label", as the edit form has, while the same page is showing and the record hasn't been edited. "Mark verified and Still current hide while their tag shows, so a second click can't overwrite the date the revert would restore."

The mockups and the other options are kept with the decisions' record in the task's data folder, not in the repository.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Audit the inventory one item at a time (Priority: P1)

A collector is going through the safe with the app open. They open the Collection page, press **Audit**, and the first firearm's page appears under a bar saying "1 of 49". They look at the gun, check its serial and location against the page, and press **Mark verified & next**. The next firearm appears. One they can't find yet, they skip with **Next**. At the end a summary says how many were verified and lists the one they skipped.

**Why this priority**: It is the issue's first ask and the whole point of the feature.

**Independent Test**: With a collection of firearms with and without verification dates, start an audit, mark some, skip some, and check each record's Last verified, the bar's position and the summary.

**Acceptance Scenarios**:

1. **Given** the Collection page with some firearms, **When** the user presses **Audit**, **Then** the first active firearm's record page appears under the audit bar showing its position, and nothing has changed in the database.
2. **Given** a step, **When** the user presses **Mark verified & next**, **Then** that record's Last verified (and its mounted records') becomes today and the next record's page appears at once.
3. **Given** a step, **When** the user presses **Next**, **Then** the next record appears, the record is unchanged and it counts as skipped.
4. **Given** a step after the first, **When** the user presses **Previous**, **Then** the record before it appears, with its normal Mark verified; marking it again is allowed.
5. **Given** the last step, **When** the user marks it or presses **Next** (which reads **Finish** there), **Then** the summary appears (User Story 5).
6. **Given** a record that is mounted on, or has mounted on it, other records, **When** the user reaches its step, **Then** the bar says which records will be verified with it.

---

### User Story 2 - Choose what is audited with the list's own filters (Priority: P1)

The collector only wants the firearms not verified in over a year, in the basement safe. They filter the Collection list by storage location and *Last verified: Over a year ago*, press **Audit**, and the walk holds only those, in the list's sort order. On the Accessories page they do the same for accessories.

**Why this priority**: Without it every audit would be of everything; it costs nothing new because the filters exist.

**Independent Test**: Set a search, filters and a sort; start an audit; check the steps are exactly the list's active records in its order. Repeat with disposed shown.

**Acceptance Scenarios**:

1. **Given** a list narrowed by search or filters and sorted, **When** the audit starts, **Then** its steps are the list's active records in the list's order, and no others.
2. **Given** a list that shows disposed records, **When** the audit starts, **Then** the disposed ones are not steps.
3. **Given** the Accessories page, **When** the user presses **Audit** there, **Then** the steps are that page's accessories under that page's filters, and the Collection page's are not touched.
4. **Given** a list where every active record was verified today, **When** the user presses **Audit**, **Then** the summary appears at once, saying all of them were already verified today.
5. **Given** a list with no active records, **When** the user looks at **Audit**, **Then** it is unavailable and says why.

---

### User Story 3 - Leave part way and come back (Priority: P2)

A collector is 20 items in when the phone rings. They open a record to read its notes, then go back; the audit is where they left it. Later they go to another page and come back, and the button says **Resume audit**. After a lock, the same day, they start again and the 20 they marked are passed over.

**Why this priority**: An audit of hundreds of items is rarely done in one go, but the verified dates already carry most of the progress.

**Independent Test**: Mark some, leave to another page, return, and check Resume continues. Lock the database, unlock, start again, and check the marked records are passed over.

**Acceptance Scenarios**:

1. **Given** a run part way, **When** the user closes it or goes to another page, **Then** the list's **Audit** button reads **Resume audit** and offers **Start over**.
2. **Given** that, **When** the user chooses **Resume audit**, **Then** the walk continues at the step where it stopped, with the same marked and skipped records.
3. **Given** that, **When** the user chooses **Start over**, **Then** a new run starts from the list as it is now.
4. **Given** a held run, **When** the database is locked or closed, **Then** the run is forgotten and the button reads **Audit** again.
5. **Given** records verified today, **When** a run starts, **Then** they are passed over and counted in the summary as already verified today.
6. **Given** the user opens a record from a step (a link on its page) and goes back, **Then** the audit shows the same step.

---

### User Story 4 - Take back a mistaken mark (Priority: P1)

A collector pressed **Mark verified** on the wrong record. On its page, the Last verified cell shows today's date with a **Changed** tag and a revert arrow. They press the arrow and the old date is back. The same goes for **Still current**. In an audit, the bar after a mark says "Marked Beretta 92FS verified." with **Undo**.

**Why this priority**: It is the issue's second ask, and it makes a one-click action safe.

**Independent Test**: On a record page mark verified and revert; confirm the value too; check dates, the mounted records, and when the marker goes away. In an audit mark and press Undo.

**Acceptance Scenarios**:

1. **Given** a record page, **When** the user presses **Mark verified**, **Then** Last verified shows today's date with a **Changed** tag and a revert arrow named "Revert Last verified to “Oct 14, 2026”", and **Mark verified** is hidden.
2. **Given** a record that had never been verified, **When** it is marked, **Then** the arrow is named "Revert Last verified to “Never”", and reverting leaves it never verified.
3. **Given** that marker, **When** the user presses the arrow, **Then** the record's previous date and the previous dates of the records marked with it come back, the tag goes, **Mark verified** returns, and a message says so.
4. **Given** a record with a value, **When** the user presses **Still current**, **Then** Value updated shows today with the same tag and revert; reverting puts back the previous date, or none.
5. **Given** the marker showing, **When** the user presses **Edit**, or leaves the page, **Then** the marker is gone and the new date stands.
6. **Given** an audit step, **When** the user marks with **Mark verified & next**, **Then** the bar reads "Marked <name> verified." with **Undo**, which restores the dates as in 3, shows that record's step again, and is gone once the next mark is made.
7. **Given** a disposed record, **When** its page is shown, **Then** no marker or action appears, as today.

---

### User Story 5 - See what the audit found (Priority: P2)

At the end of a run, the collector sees how many records were verified, skipped, and already done, and can open the skipped ones, run through only those, or go on to the accessories.

**Why this priority**: Without it, an item that couldn't be found is lost in a list of marks.

**Independent Test**: Finish a firearm run with marks, skips and mounted accessories; check the numbers, the links and each button.

**Acceptance Scenarios**:

1. **Given** a finished run, **When** the summary appears, **Then** it says "<n> verified · <n> skipped · <n> already verified today", and, when mounted records were verified with the records marked, how many.
2. **Given** skipped records, **When** the summary appears, **Then** each is a link that opens its page, and going back returns to the summary.
3. **Given** the summary, **When** the user chooses **Audit the skipped**, **Then** a new run starts over exactly those records.
4. **Given** a firearm run, **When** the summary appears, **Then** **Audit accessories** is offered and starts the Accessories page's audit, or resumes its unfinished one; it is not offered after an accessory run.
5. **Given** the summary, **When** the user chooses **Back to Collection** (or **Back to Accessories**), **Then** the list returns where it was and its button reads **Audit** again.

---

### Edge Cases

- A record in the run is **deleted** while it is the step: the next step is shown. One deleted or **disposed** before its turn is passed over; if the current step's record is disposed, **Mark verified & next** is unavailable and says why, and **Next** goes on.
- A record's **edit** from a step (the form opens over it) leaves the step in place; saving updates the page.
- A record **verified through a mounted host** during the run is passed over when reached; **Previous** passes over it too.
- A run with **one record**: **Previous** is unavailable, and **Next** reads **Finish**.
- **Mark verified & next** fails (the database refuses): the step stays, an error is shown, and nothing moves.
- **Undo** fails: the error is shown and the state is as it was. Once the date the mark set has changed since, on the record or on one marked with it (an edit, a restore from a backup, a deletion), **Undo** is no longer offered, so the later date stands.
- **Locking, idle lock, sleep, switching or closing the database** ends every held run and its Undo, and the page's markers.
- The **record page's own Mark verified or Still current** pressed in a step acts as on the page (the marker appears and the audit does not move), and the record counts as verified in the run.
- **Search or filter changes** after a run starts do not change the held run; **Start over** takes them.
- A record page reached **outside** an audit looks and behaves as it does today, apart from the marker.
- A record verified **outside the audit** while a run is held (from its page elsewhere, or the selection bar) is shown when reached with its new date and its normal actions; only the records of FR-002 and FR-009 are passed over.
- **Narrow windows** (900 px): the bar wraps rather than clipping, and every control stays reachable.
- **Reduced motion** and screen readers: nothing in the audit relies on animation or colour alone.

## Requirements *(mandatory)*

### Functional Requirements

**Starting and holding a run**

- **FR-001**: The Collection page and the Accessories page MUST each have an **Audit** button in the toolbar beside the view controls (the Collection's next to **Slideshow**). It starts a run over the records of that page's list. No other page has one.
- **FR-002**: A run's steps MUST be the active records the list holds when it starts (every one, including rows not yet drawn and records in collapsed groups), in the list's order, after its search, filters, grouping and sort. Disposed records are never steps, whether or not the list shows them. A record whose Last verified is today is passed over, and a record that is a step but verified with another during the run is passed over when reached (FR-009). The run MUST NOT read `verificationDue` or any other flag: *Last verified: Over <period> ago* in the Filter is how the user limits it to what is out of date.
- **FR-003**: The button MUST be unavailable, with its reason ("No active records to audit") shown as its title and description, when the list holds no active record; **Start over** is unavailable in the same way, and the held run stays. When every step would be passed over, starting the run shows the summary (FR-016) at once.
- **FR-004**: A run MUST be kept by the shell, one for each of the two pages, until the database closes or locks (030 research.md §7), holding its steps, its position, and which records were marked, skipped and passed over. Leaving the audit (Close, Esc, another page, opening a record from a step) keeps it. While one is held for a page, its button MUST read **Resume audit**, continuing at the step where it stopped, with **Start over** offered beside it, which replaces it with a new run from the list as it is. A finished run is not held.
- **FR-005**: A run MUST not change the list's search, filters, grouping, sort, view or selection, and MUST NOT write to the database except through Mark verified and its undo (FR-010, FR-012).

**A step**

- **FR-006**: A step MUST show the record's own page (the firearm page or the accessory page, as when opened from the list) under an **audit bar** that stays in view while the page scrolls. The bar holds, in this order: the run's name ("Audit · Collection" or "Audit · Accessories"); the position ("12 of 49", counting every step including those passed over); a progress bar named "Audit progress", whose value is that position; **Previous**; **Next**; **Mark verified & next** (the primary button); **Close**. The page's own buttons (Edit, Mark disposed, the links to mounted records, photos, documents) work as they do outside an audit.
- **FR-007**: **Previous** MUST be unavailable on the first step. On the last step **Next** MUST read **Finish** and show the summary. **Previous** and **Next** show the neighbouring step at once, passing over records that are disposed, deleted or verified with another (FR-009).
- **FR-008**: **Close**, Esc and the record page's own back link MUST end the audit view and return to the list page it started from, with the list as it was (scroll position included), keeping the run (FR-004). Going back from a record opened from a step MUST return to that step.
- **FR-009**: **Mark verified & next** MUST set Last verified to today for the record, and for the active records mounted on it at any depth (023 FR-008), then show the next step. The bar MUST say, for a record with mounted records, how many will be verified with it, before the press. A record verified that way, and not yet reached, MUST be passed over when the walk reaches it, and counted as "already verified today" in the summary. **Next** changes nothing and records the step as skipped unless it was already marked. No confirmation is asked, as for a single-record action on a record page (023 FR-006).

  _Amended 2026-12-06: the note saying how many mounted records will also be verified shows only until the step's record has been marked in the run, by the bar or by its page's own **Mark verified**, and again once an Undo or revert takes that mark back ([contracts/ui-audit.md](contracts/ui-audit.md))._
- **FR-010**: After **Mark verified & next**, the bar MUST show "Marked <record name> verified." (with ", with 2 records mounted on it" where it applies, as 023 contracts/ui-review-dates.md §2) and **Undo**, in a polite live region, until the next mark or the audit's end. The audit's end is the run being closed or replaced, not its summary showing: the summary offers the same text and **Undo**. **Undo** MUST restore the dates of that record and of those marked with it, as the selection bar's Undo does (023 FR-007), show that record's step again, count it as not marked, and say "Undone.". The bar offers one Undo at a time.
- **FR-011**: Keys: ← and → MUST move as **Previous** and **Next**, and Esc MUST close, except while a dialog, a menu, the photo viewer or a text field has the keyboard, or with Ctrl, ⌘ or Alt held (030 FR-014). Enter on the focused **Mark verified & next** marks, as on any primary button (#44); Enter acts on no other control by this feature.
- **FR-012**: The page's own **Mark verified** and **Still current**, pressed in a step, MUST act as on a record page (FR-013, FR-014): they do not move the audit, and a record marked by the page's **Mark verified** counts as marked in the run.

**Undo on a record page**

- **FR-013**: After **Mark verified** on a record page, the **Last verified** cell MUST show the new date with the form's **Changed** tag and a revert arrow beside the label (014 FR-006, FR-010), the arrow named "Revert Last verified to “<previous date>”" (or “Never”). **Mark verified** MUST be hidden while the tag shows. Pressing the arrow MUST restore the record's previous date and those of the records marked with it, remove the tag, show **Mark verified** again, and confirm with a message ("Put back Last verified for <record name>.", 023 FR-007's wording style). The same MUST hold for **Still current** in the replacement value's cell: "Revert Value updated to “<previous date>”" (or “Date not recorded”), restoring the previous date or none.
- **FR-014**: A marker MUST stay while the same record page is showing, including when it reloads for other reasons (a photo added), and MUST go when the page is left, when **Edit** is pressed, or when the record is changed in any other way that sets its dates. It is kept per record page: marking Last verified and Value updated gives two independent markers. A marker never appears for a disposed record.
- **FR-015**: The revert and the audit's **Undo** MUST put back the same previous dates, so what each restores is the same (023 FR-007's restore for the verification dates, and the same kind of restore for the value date). A failed restore MUST say so and leave the record as it was.

**End of a run**

- **FR-016**: When the last step is passed, or every step is passed over, a **summary** MUST replace the step under a heading "Audit finished" and say "<n> verified · <n> skipped · <n> already verified today". "Verified" counts records marked by the user (the audit's or the page's Mark verified, not undone); "already verified today" counts records passed over; when records were verified with those marked, it adds "Verifying <n> of the firearms also verified the <n> accessories mounted on them." (worded from what was mounted, as the lists' counts are: "the 6 accessories", "the 2 firearms and 4 accessories"). Skipped records are listed as links that open their pages, and going back returns to the summary. It offers **Audit the skipped** (a new run over exactly those, held like any), **Audit accessories** (a firearm run only: it starts the Accessories page's run as FR-001 does, or, while that page holds an unfinished run, resumes it where it was left, FR-004), and **Back to Collection** or **Back to Accessories**, which returns to the list. A finished run is not held; there is no "Not found" mark, no audit history and no stored audit (nothing is written but the dates).

**Consistency, accessibility, performance**

- **FR-017**: The bar, the summary and the markers MUST use the shared components, terms and layout classes, and the same pattern in the firearm and the accessory pages (constitution III). The bar and the summary are in the screenshot walk (`e2e/screenshots/screens.e2e.ts`).
- **FR-018**: Every control MUST be reachable and operable by keyboard with a visible focus, have an accessible name (the audit's buttons name the record where they act on it), and the bar's position and result texts MUST be announced politely. Moving to a step MUST put focus at the top of the record page, not on the page's previous focus. Nothing depends on colour alone, and the bar MUST wrap at 900 px.
- **FR-019**: Starting a run over 10,000 records and moving between steps MUST each take under 1 second (constitution IV). A step shows the record as soon as it is loaded.
- **FR-020**: A log line MUST hold no record's value or name, no count of the user's records, and no list names (013 FR-016, `logging.rs`). Nothing in this feature adds a limit, a file, a network call or a place where data is written, apart from the dates (FR-005).

### Key Entities

- **Audit run**: the held walk for one list page: its ordered steps (record references), its position, and which records were marked, skipped and passed over, with the one Undo. It lives in the shell until the database closes or locks, and is never saved.
- **Step**: one record in a run, shown as its own page under the audit bar.
- **Marker**: the Changed tag and revert arrow on a record page's Last verified or Value updated cell after a one-click action, with the dates it puts back. It lives while the page is shown.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A collector can verify 50 active records, one press each, with no return to the list, and each record's Last verified is today afterwards.
- **SC-002**: Every step of a run is a record the list held, in its order, none disposed, and a run over a narrowed list never shows a record outside it, in every test.
- **SC-003**: After any one-click action on a record page, one press of the revert arrow puts back every date it changed, mounted records included, in every test; after the page is left or **Edit** is pressed no marker remains.
- **SC-004**: Closing an audit part way and choosing **Resume audit** continues at the same step with the same marks, and after a lock the held run is gone.
- **SC-005**: Starting an audit, and moving between steps, take under 1 second with 10,000 records.
- **SC-006**: The only database writes of the feature are the verification and value dates of records the user marked or put back.

## Assumptions

- "Records" are firearms and accessories. Insurance policies have no review dates and no audit.
- "Today" is the day the existing Mark verified uses (023); a run that spans midnight is not specially handled.
- Passing over "verified today" applies when a run starts and as records are verified within it; a record verified on an earlier day is a step however recently.
- The record page's one-click actions stay as the issue's third ask is declined (clarification 12).
- A held run is not saved to the database or restored after a lock, as the Slideshow's is not.
- #314 stays open; whether `verificationDue` is used or removed is decided there.
  _Amended 2026-12-06: #314 removed `verificationDue` ([023 contracts](../023-value-and-audit-dates/contracts/tauri-commands.md))._
- Bulk edit from the selection bar (#362, spec 035) is built at the same time by another change; the audit does not use the selection or its bar.
