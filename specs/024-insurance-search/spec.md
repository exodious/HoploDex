# Feature Specification: Search the Insurance Page

**Feature Branch**: `fm/hoplodex-290-insurance-search`

**Created**: 2026-11-29

**Status**: Clarified

**Input**: GitHub issue #290, "Search the Insurance page, including policy documents' names": a search box on the Insurance page that finds policies by their recorded details and by the names of their attached documents, working like the Collection and Accessories searches.

## Source Request

From issue #290, verbatim:

> ## Problem
>
> The Collection and Accessories pages each have a search, and each also finds a record by the names of its attached documents (spec 007 FR-015). The Insurance page has no search. Once a policy can have documents (#118), nothing finds a policy by its details or by its documents' names.
>
> Found while specifying policy documents (#118).
>
> ## Wanted
>
> - A search box on the Insurance page that finds policies by their recorded details, such as name, insurer and policy number, and by the names of their attached documents.
> - It works like the Collection and Accessories searches: the same matching, results shown like any other match without saying which field or document matched, and updated as soon as a policy or one of its documents changes.
> - Which policy fields it matches, and its time budget, are for the spec to settle.
>
> ## Out of scope
>
> - Finding firearms in the Collection search through the documents of the policy they're scheduled under. A firearm would then show up for a search its own details don't match.
> - Searching inside documents. Only their names are matched, as on the other pages.
>
> ## Done when
>
> - The Insurance page search finds a policy by each agreed field and by a document's name.
> - Tests cover a match on a policy field, a match on a document name, a document added or deleted, and no match.

## Clarifications

### Session 2026-11-29

Settled by the issue or by the code, not choices:

- Q: What is "the same matching" as the other two searches? → A: The search text is matched as typed, as one piece of text, anywhere inside a value. From three characters on, letter case and accents are ignored. One or two characters also match, as they do on the other pages (FR-003).
- Q: Does a policy match through the firearms or accessories scheduled on it? → A: No. A policy matches only its own recorded details and its own documents' names, as the issue says; this mirrors its out-of-scope rule for the Collection search (FR-004).

The owner's answers, to the options and recommendations put to them with mockups ("All recommended"):

- Q: Which policy fields does the search match? → A: All seven text fields: name, policy number, insurance company, company contact, agent name, agent contact and notes. Not the effective dates or the blanket limit (FR-002).
- Q: What does a search change on the page? → A: Only the list of policy cards is filtered, and the Policies heading's count reads "2 of 5". The value totals, the coverage bar, "Not covered" and "No estimated value" describe the whole collection and don't change (FR-006).
- Q: Where is the search box? → A: Under the "Policies" heading, directly above the list it filters (FR-001).
- Q: What is the time budget? → A: Results within 500 ms with 100 policies of 50 documents each, in a collection of 10,000 firearms and 10,000 accessories (FR-010).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find a policy by its details (Priority: P1)

A collector has several policies: a blanket policy and its predecessors, and a few schedules and riders. An agent calls and quotes a policy number. The collector opens the Insurance page, types part of the number in the search box above the policies, and sees just that policy's card. The same works with the insurer's name, the agent's name or phone number, or a word from the policy's notes.

**Why this priority**: It is the heart of the request. A search that finds policies by their details is useful on its own.

**Independent Test**: With policies that differ in each of the seven fields, search for a part of each field's value and check only the policy holding it is listed; search for text no policy has and check none is.

**Acceptance Scenarios**:

1. **Given** the Insurance page with policies, **When** the user types a part of one policy's name, policy number, insurance company, company contact, agent name, agent contact or notes, **Then** only the policies holding that text in one of those fields are listed, each as its usual card, in the usual order, with nothing saying which field matched (FR-002, FR-007).
2. **Given** a policy with the insurer "Société Générale", **When** the user searches "societe" or "SOCIÉTÉ", **Then** it is found; **and** a search of one or two characters that appear in a value also finds it (FR-003).
3. **Given** a search with matches, **When** the user looks at the page, **Then** a line under the box says how many match ("2 policies match “heritage”.") with "Clear search", the Policies heading's count reads "2 of 5", and the value totals, the coverage bar, "Not covered" and "No estimated value" are as they were (FR-006).
4. **Given** text that no policy matches, **When** the user searches for it, **Then** the line says no policies match, no cards are listed, a short note says what the search looks through, and the rest of the page is unchanged (FR-006).
5. **Given** a firearm scheduled on a policy, **When** the user searches for a word only that firearm's details hold, **Then** the policy is not listed (FR-004).

---

### User Story 2 - Find a policy by a document's name (Priority: P1)

The collector remembers attaching the insurer's appraisal letter but not to which policy. They search for "appraisal" and the policy holding that document is listed. When they add, or delete, a document on a policy's page and come back, the search already reflects it.

**Why this priority**: The issue asks for it by name: once a policy can have documents, this is the only way to find one by them.

**Independent Test**: Attach a document with a word no policy field holds, search the word and see the policy; delete the document and see it gone from the same search.

**Acceptance Scenarios**:

1. **Given** a policy with a document whose name holds a word no policy field has, **When** the user searches for that word, **Then** the policy is listed like any other match, without saying which document matched (FR-005, FR-007).
2. **Given** a search with no match, **When** a document whose name matches is attached to a policy, **Then** the policy is listed the next time the results show, with no further step (FR-008).
3. **Given** a policy listed only because of a document's name, **When** that document is deleted, **Then** the policy is no longer listed for that search (FR-008).
4. **Given** a policy whose name, number, company, contacts or notes are edited (or whose document's name changes), **When** the results show again, **Then** they follow the new text and no longer the old (FR-008).
5. **Given** a firearm's or accessory's document whose name matches, **When** the user searches the Insurance page, **Then** no policy is listed for it; **and** a policy's document still makes nothing match in the Collection or Accessories search (FR-004, 019 FR-009).

---

### User Story 3 - The search behaves like the other two (Priority: P2)

The collector uses the box as they use the others: "/" or Ctrl/⌘+F jumps to it, Escape or the clear button empties it, and what they typed is still there when they come back to the Insurance page from a policy's page.

**Why this priority**: Consistency matters (constitution III), but the search is already useful without the shortcuts.

**Independent Test**: Use each shortcut and clear control on the Insurance page; leave the page and return.

**Acceptance Scenarios**:

1. **Given** the Insurance page with policies, **When** the user presses "/" outside a text field, or Ctrl/⌘+F, with no dialog open, **Then** the search box is focused and its text selected (FR-009).
2. **Given** a search, **When** the user presses Escape in the box, activates the box's clear button or the results line's "Clear search", **Then** the search is emptied and every policy is listed again with the plain count (FR-009).
3. **Given** a search, **When** the user opens a listed policy and returns to the Insurance page, or visits another page and comes back, **Then** the same search is on; **and** after the database is closed or locked and opened again, the box is empty, as on the other pages (FR-009).
4. **Given** a database with no policies, **When** the user opens the Insurance page, **Then** there is no search box, and the page's empty state is as before (FR-001).

### Edge Cases

- **Only spaces typed**: no search; every policy is listed, as on the other pages.
- **Characters with a special meaning** (quotes, `%`, `_`, `\`, `*`): matched as ordinary text.
- **A policy deleted while a search is on** (from its card): it leaves the results at once and the counts follow.
- **A policy added or edited while a search is on**: it is listed only if it matches the search; the Policies heading still counts it in the total.
- **The last policy deleted while a search is on**: the page shows its no-policies empty state, with no box.
- **A word split across two fields or two document names**: no match; each value is matched on its own.
- **An upgraded database**: policies and documents recorded before this feature are found without being edited (FR-011).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The Insurance page MUST have a search box under the "Policies" heading, above the policy cards, whenever the database has at least one policy, and none when it has none. It is the same search box the Collection and Accessories pages use, with an accessible name and placeholder that say it searches policies.
- **FR-002**: A policy MUST match when the search text is found in its name, policy number, insurance company, company contact, agent name, agent contact or notes. Its effective dates, its blanket limit and what is derived from them (such as "Expired") are not searched.
  _Amended by [spec 026](../026-blanket-item-limit/spec.md): the blanket limit is now called the unscheduled coverage limit, and the limit per firearm or accessory and the two choices beside it aren't searched either; the policy card also shows them, with a line for what is over the limit per firearm or accessory (026 FR-010, FR-011, FR-019)._
- **FR-003**: Matching MUST be that of the Collection and Accessories searches (001 FR-013; 006 FR-018): the text, trimmed of surrounding spaces, is found as one piece anywhere inside a single value; from three characters on, letter case and accents are ignored; a search of one or two characters finds the values that contain it, ignoring the case of unaccented letters.
- **FR-004**: A policy MUST NOT match through the details or documents of any firearm or accessory scheduled on it or covered by it. The Collection and Accessories searches MUST NOT change: a policy's details and documents make no firearm or accessory match (019 FR-009).
- **FR-005**: A policy MUST also match when the search text is found, as FR-003 says, in the file name of one of its own documents. The content of documents is not searched.
- **FR-006**: A search MUST filter only the list of policy cards. While a search is on: the Policies heading's count MUST read the number listed of the number of policies ("2 of 5"); a line under the box MUST say how many match, quoting the search, with "Clear search", and be announced to screen readers; and when none match, a short note MUST say that the search looks through every policy detail and its documents' names. The value totals, the coverage bar, "Not covered" and "No estimated value" MUST NOT change. The count and the results line MUST describe the cards shown.
  _Amended by [spec 034](../034-documents-filter/spec.md): the page also has a Filter menu with a Documents group and a Reset all; the heading's "N of M", the empty text and the cards follow it as they follow the search (034 FR-014 to FR-017)._
- **FR-007**: A matching policy MUST be shown by its usual card, unchanged, in the page's usual order, with nothing saying which field or document matched.
- **FR-008**: The results MUST follow every change to a policy or its documents (a policy added, edited, deleted or imported; a document added or deleted, or its name changed) without the user doing anything but looking at the results again.
- **FR-009**: The box MUST behave as the other two: "/" (outside a text field) and Ctrl/⌘+F focus it and select its text unless a dialog is open; Escape in it and its clear button empty it; results follow typing after the same short pause; and the search is kept while the user moves between pages until the database is closed or locked. It has no "Reset all", as the page has no filters.
- **FR-010**: Search results MUST show within 500 ms with 100 policies of 50 documents each, in a collection of 10,000 firearms and 10,000 accessories (constitution IV).
- **FR-011**: Policies and documents already recorded MUST be found after the database is upgraded, without being edited. The upgrade follows the app's usual rules: a backup first, and it either completes or leaves the file unchanged (009 FR-013, FR-020).
- **FR-012**: After a policy is deleted, nothing the search keeps may leave its details or its documents' names readable in the database file (019 FR-005; Constitution V).
- **FR-013**: No log line may hold the search text, or any policy's or document's details (013 FR-016, unchanged).

### Key Entities

- **Insurance policy**: unchanged. Its seven text fields become searchable.
- **Document**: unchanged. A policy's documents' file names become searchable, from the Insurance page only.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A policy is found by a part of each of the seven fields and by a part of one of its documents' names: 8 of 8.
- **SC-002**: Search results show within 500 ms with 100 policies of 50 documents each, in a collection of 10,000 firearms and 10,000 accessories.
- **SC-003**: After a policy or one of its documents is added, changed or deleted, the next results shown for the same search reflect it, 100% of the time.
- **SC-004**: The search can be used and cleared by keyboard alone, and a screen reader hears how many policies match.

## Assumptions

- A collection has far fewer policies than records; the budget's 100 policies is the scale spec 016's performance test uses.
- Out of scope, as the issue says: finding firearms in the Collection search through their policy's documents, and searching inside documents. Exporting documents (#291) is separate.
- The policy's own page, the policy cards and the policy form are unchanged.
