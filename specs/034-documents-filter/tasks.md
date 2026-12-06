---

description: "Task list for feature 034, Documents Filter"
---

# Tasks: Documents Filter

**Input**: Design documents from `specs/034-documents-filter/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The project constitution's Testing Standards principle is NON-NEGOTIABLE: every user story includes its test tasks (written first, expected to fail, then implementation makes them pass), each at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to
- In this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them as `034 FR-001`, `034 US1-2`, `034 research.md §3`; `npm test` fails on a bare one
- Work that must be built, tested or run on a specific platform gets one task per platform

---

## Phase 1: Setup

No setup: no new dependency, file layout or test program (the Rust tests join existing files declared in `src-tauri/tests/integration.rs`).

---

## Phase 2: Foundational (Blocking Prerequisites)

- [ ] T001 In `src-tauri/src/commands/firearms.rs`, beside `PhotoFilter`, add `pub type DocumentFilter = PhotoFilter;` with a doc comment ("Which records a list keeps by whether a document is attached to their own record, 034 FR-002; the same three choices as the photo filter", research.md §2), and add `#[serde(default)] pub documents: DocumentFilter` to `ListFirearmsInput` (doc comment `034 FR-001`, `Any` when left out)
- [ ] T002 In `src-tauri/src/commands/accessories.rs`, add `#[serde(default)] pub documents: DocumentFilter` to `ListAccessoriesInput` (import `DocumentFilter` beside `PhotoFilter`)
- [ ] T003 [P] In `src/features/browse/types.ts`, add `export type DocumentFilter = PhotoFilter` (doc comment, 034 FR-001); add `documents: DocumentFilter` to `Filters` (after `photos`), `documents: "any"` to `NO_FILTERS`, `documents !== "any"` to `filtersOn` and `narrows` (destructure it in `filtersOn`), `documents?: DocumentFilter` to `ListFirearmsInput` and `documents: DocumentFilter` to `BrowseState`; in `src/features/accessories/types.ts` add `documents?: DocumentFilter` to `ListAccessoriesInput`
- [ ] T004 In `src/features/app/AppShell.tsx`, add `documents: "any"` to `initialBrowseState` and `initialAccessoryBrowseState`; update `AccessoryBrowseState` in `src/features/accessories/AccessoriesPage.tsx` with `documents: DocumentFilter`. Run `npm run build` (type check) and fix every object literal of `Filters` / `BrowseState` it flags, including tests' fixtures

---

## Phase 3: User Story 1 - See Which Firearms Still Need Their Papers (Priority: P1) MVP

**Goal**: Filter › Documents › Without documents narrows the collection to firearms with no documents of their own.

**Independent Test**: spec US1 Independent Test.

- [ ] T005 [P] [US1] In `src-tauri/tests/list_firearms_test.rs`, tests citing `034 US1-1`, `034 US1-4`, `034 US1-5`, `034 US1-6`: five active firearms, two given a document through `document_ops::add_document`; `With`, `Without` and `Any` list the right sets; deleting the one document of a firearm moves it from `With` to `Without`; a firearm with no documents of its own that has an accessory with a document mounted on it is in `Without`; photos and documents combine (a firearm with a photo and no documents is in `Photos: With` + `Documents: Without`)
- [ ] T006 [P] [US1] In `src/features/browse/FilterMenu.test.tsx`, test (034 FR-001, FR-006) that the menu has a "Documents" group with "Any", "With documents", "Without documents" after "Photos"; choosing one calls `onChange({ documents })`; the button's accessible name reads "Filter, 1 on" with `documents: "with"` and "Filter, 2 on" with photos also set
- [ ] T007 [P] [US1] In `src/features/browse/CollectionPage.test.tsx`, test (034 US1-2) that the request to `list_firearms` carries `documents` from the browse state, and list and tile views render the same groups
- [ ] T008 [US1] In `src-tauri/src/commands/firearms.rs`'s `list_firearms` statement, after the photo term add `AND (:documents = 'any' OR (:documents = 'with') = EXISTS (SELECT 1 FROM document_attachments d WHERE d.firearm_id = f.id))` with a comment (034 research.md §1: the documents themselves, through `idx_document_attachments_firearm`, never a mounted record's) and bind `":documents": input.documents.as_sql()`
- [ ] T009 [US1] In `src/features/browse/FilterMenu.tsx`, add `documents` to `FilterMenuProps`' destructuring and to the `filtersOn` call, and after the Photos group a `MenuSeparator` and `MenuRadioGroup` labelled "Documents" with items Any / With documents / Without documents, `onValueChange={(value) => onChange({ documents: value as DocumentFilter })}`
- [ ] T010 [US1] In `src/features/browse/CollectionPage.tsx`, add `documents: browse.documents` to the list request (both places `photos` is passed), to the `useEffect` dependency list and to the `filters` object; confirm Reset all (`NO_FILTERS`) and the empty state follow without further change

**Checkpoint**: T005 to T007 pass.

---

## Phase 4: User Story 2 - Find Firearms That Have Documents (Priority: P2)

**Goal**: With documents lists each firearm that has one, once.

- [ ] T011 [US2] In `src-tauri/tests/list_firearms_test.rs`, tests citing `034 US2-1`, `034 US2-2`: `With` lists exactly the firearms with documents; a firearm with three documents is listed once (no further production code: T008 covers it)

---

## Phase 5: User Story 3 - Combine It with the Other Filters and Reset in One Click (Priority: P2)

**Goal**: The filter combines with search, grouping, disposed and the other filters, resets with them, is kept per page, and narrows Export's "Current results".

- [ ] T012 [P] [US3] In `src-tauri/tests/list_firearms_test.rs`, tests citing `034 US3-1` to `034 US3-4`: the documents choice with a one-character, a long search, grouping (no empty group) and disposed Hide/Show (a disposed firearm with documents is listed only with Show)
- [ ] T013 [P] [US3] In `src-tauri/tests/export_test.rs`, a test citing `034 US3-8`: an export scope and an export with `ListFirearmsInput { documents: With, .. }` as `filter` cover exactly the firearms with documents and what is mounted on them
- [ ] T014 [P] [US3] In `src/features/browse/CollectionPage.test.tsx`, tests citing `034 US3-4` to `034 US3-7`: Reset all puts Documents back to Any with the other filters, empties the search and leaves grouping, sort and view; the search's own clear leaves Documents on; an unmatched filter shows "No firearms match the filters." with "Reset filters"; the state is kept in `BrowseState` across a remount
- [ ] T015 [P] [US3] In `src/features/import-export/ExportDialog.test.tsx`, tests citing `034 US3-8`: "Current results" is offered with only Documents on, its description reads "Active firearms with documents." / "…without documents.", with a search "Firearms matching “colt” with documents, not counting disposed ones.", with photos too "…with photos without documents."; the scope request carries `documents`
- [ ] T016 [US3] In `src/features/import-export/ExportDialog.tsx`, add `documents: browse.documents` to `exportFilter`'s `filter`, `browse.documents` to the scope effect's dependency list, a `documents` parameter and prop to `currentResults` and its caller, and put `" with documents"` / `" without documents"` after the photos words and before the date words (contracts/ui-filters.md §2)

---

## Phase 6: User Story 4 - See the Count and Value of What Is Shown (Priority: P2)

- [ ] T017 [P] [US4] In `src-tauri/tests/list_firearms_test.rs`, tests citing `034 US4-1`: with `Without`, `shown_value` is the value of the listed active firearms and the active records mounted on them, once each; with every choice `Any` and no search, it is the whole collection's
- [ ] T018 [P] [US4] In `src/features/browse/CollectionPage.test.tsx`, tests citing `034 US4-1` to `034 US4-3`: the heading reads "4 of 9 firearms · $X of $Y estimated replacement value" while only Documents is on, and as today with every choice on its default; the insurance banner is unchanged
- [ ] T019 [US4] In `src/features/browse/CollectionPage.tsx`, add `documents: browse.documents` to the object `narrows(query, {...})` is given for `narrowed` (next to the `photos` entry, near the request), so the heading's "N of M" and shown value follow the documents choice; the heading code itself is unchanged

---

## Phase 7: User Story 5 - Filter the Accessories Page the Same Way (Priority: P2)

- [ ] T020 [P] [US5] In `src-tauri/tests/list_accessories_test.rs`, tests citing `034 US5-1`, `034 US5-2`: seven active accessories, two with documents: `With` lists the two, `Without` the five; an accessory with no documents mounted on a firearm that has documents is in `Without`
- [ ] T021 [P] [US5] In `src/features/accessories/AccessoriesPage.test.tsx`, tests citing `034 US5-1`, `034 US5-3`: Documents › With documents requests `documents: "with"`, the heading reads "2 of 7 accessories", Reset all returns the list, and the collection page's state is its own
- [ ] T022 [US5] In `src-tauri/src/commands/accessories.rs`'s `list_accessories` statement, after the photo term add the same `EXISTS` over `d.accessory_id = a.id`, and bind `":documents"`
- [ ] T023 [US5] In `src/features/accessories/AccessoriesPage.tsx`, pass `documents: browse.documents` where `photos` is passed (request, `narrows` call, dependency list, `filters`), so the menu, Reset all, heading and empty state follow

---

## Phase 8: User Story 6 - Find the Policies Missing Their Documents (Priority: P2)

- [ ] T024 [P] [US6] In `src-tauri/tests/policy_search_test.rs`, tests citing `034 US6-1`, `034 US6-2`, `034 US6-6`: seven policies, three given a document through `add_document` with `DocumentOwner::Policy`; `list_policy_views_with(conn, None, With)` returns those three in the usual order and `Without` the four; with a query that matches two of the three, only those two; deleting a policy's last document moves it from `With` to `Without`; `list_policy_views(conn, None)` still returns all seven
- [ ] T025 [P] [US6] In `src/features/insurance/InsurancePage.test.tsx`, tests citing `034 US6-1`, `034 US6-3` to `034 US6-5`: the toolbar shows a Filter button ("Filter, None") beside the search while there are policies and not otherwise; choosing With documents requests `list_insurance_policies` with `documents: "with"`, narrows the cards, reads the heading "3 of 7", shows Reset all and "Filter, 1 on"; no match shows "No policies match the filter." with "Reset filters"; Reset all empties the search and sets Any; the coverage overview's text is identical with and without the filter
- [ ] T026 [P] [US6] In `src/features/insurance/insuranceService.test.ts`, a test that `listInsurancePolicies(scope, query, documents)` sends `{ query, documents }`, and no argument when both are left out (as today)
- [ ] T027 [US6] In `src-tauri/src/commands/insurance.rs`, add `ops::list_policy_views_with(conn, query, documents)` (keeps the policies that meet the search and `EXISTS (SELECT 1 FROM document_attachments d WHERE d.policy_id = :id)` for `With` / `NOT EXISTS` for `Without`; one query of the ids of policies with documents, not one per policy), make `list_policy_views(conn, query)` call it with `Any`, and give the `list_insurance_policies` command `documents: Option<DocumentFilter>` (`None` = `Any`); update `commands_list.rs` only if it lists parameters (it lists names)
- [ ] T028 [US6] In `src/features/insurance/insuranceService.ts`, give `listInsurancePolicies` a third parameter `documents?: DocumentFilter` and send it only when set
- [ ] T029 [US6] In `src/features/browse/FilterMenu.tsx`, export `PolicyFilterMenu({ documents, onChange })`: the same trigger button as `FilterMenu`'s (extract it into a small shared function in the file rather than copy it) with "None" / "1 on", and one "Documents" group (extract the group as well, so both menus render the same one)
- [ ] T030 [US6] In `src/features/app/AppShell.tsx`, add `const [policyDocuments, setPolicyDocuments] = useState<DocumentFilter>("any")` beside `policySearch` and pass `documents` / `onDocumentsChange` to `InsurancePage`
- [ ] T031 [US6] In `src/features/insurance/InsurancePage.tsx`: take `documents` and `onDocumentsChange` props; `usePolicySearch(search, documents, revision)` asks the server when the query is non-blank or `documents !== "any"` (the early return, `match` and `pending` use that condition; the request passes `documents`); in the toolbar add `PolicyFilterMenu` and a `ResetAllButton` (visible while the search is non-blank or `documents !== "any"`, resetting both) after `SearchBar`; the heading count reads "N of M" while `match`; keep the results line for a search only; for the filter alone with no card, show an empty block "No policies match the filter." with a "Reset filters" link, and with a search and no card add "Reset filters" under today's text while the filter is on. Check the toolbar CSS (`insurance.css`, `hd-toolbar`) so the search box keeps its width and the buttons sit right of it at 900 to 1200 px

---

## Phase 9: End-to-End Journeys

- [ ] T032 In `e2e/specs/photos-documents.e2e.ts`, one `describe` per story sharing the records the first creates (plan.md Test Levels); first read the file and `e2e/support/ui.ts` for how it adds documents and photos and how `filter(choice)` finds a menu item, and reuse them: `describe("034 US1 - See Which Firearms Still Need Their Papers")`: two uniquely named firearms, one given a document; search their shared name; Filter › Without documents lists only the one without and the button reads "Filter 1 on"; open it, attach a document, go back, and it is gone; the filter survives a trip to the Accessories tab; Reset all brings both back and the search is empty; the heading reads "1 of 2 firearms · …" while it is on
- [ ] T033 In the same file, `describe("034 US5 - Filter the Accessories Page the Same Way")` (an accessory with a document and one without: With documents lists one, "1 of 2 accessories", Reset all) and `describe("034 US6 - Find the Policies Missing Their Documents")` (reuse the policy and document steps of `019 US1` above to make two policies, one given a document; on the Insurance page Without documents leaves one card, the heading "Policies 1 of 2", Reset all returns both)

---

## Phase 10: Polish & Cross-Cutting Concerns

- [ ] T034 [P] In `src-tauri/tests/query_plan_test.rs`, beside the photos rows, assert the three document lookups use `idx_document_attachments_firearm`, `_accessory`, `_policy` and scan no table (034 research.md §8)
- [ ] T035 [P] In `src-tauri/tests/performance_test.rs`, release-only rows (034 FR-013, SC-002): at 10,000 firearms and accessories, half with a small document row, `list_firearms` and `list_accessories` with `With` and `Without`, alone, with a search and grouped, within 500 ms; and `list_policy_views_with` on the policy count the file already seeds
- [ ] T036 [P] In `e2e/screenshots/screens.e2e.ts`, next to `107-collection-filter-menu`, shoot the open Filter menu showing the Documents group, a documents-filtered collection, a documents-filtered Accessories page, and the Insurance page with the filter on and its menu open; use names the walk's numbering allows
- [ ] T037 [P] `_Amended by_ notes (CLAUDE.md, one italic line each, linking to `specs/034-documents-filter/`): `specs/021-photo-filter/spec.md` FR-001 (the menu also has a Documents group); `specs/024-policy-search/spec.md` FR-006 (the Insurance page also has a documents filter, and its heading counts it); and the `list_firearms`, `list_accessories` and `list_insurance_policies` entries of the contracts that describe their inputs
- [ ] T045 [P] In `src-tauri/examples/support/main_collection.rs` (and `showcase_collection.rs` if the screenshots read it), check the seed has at least one accessory with a document and one without; if not, add a document to an accessory with `document_ops::add_document`, so the Accessories page's Documents filter has both to show (research.md §10). `tests/human_seed_coverage_test.rs` is unaffected (no new column)
- [ ] T038 [P] In `docs/architecture/frontend.md`, name `PolicyFilterMenu` beside `FilterMenu` among `features/browse/`'s shared parts
- [ ] T039 Confirm `docs/attack-surface.md` is unchanged (research.md §9); `npm test` runs its check and the citation check
- [ ] T040 On Linux, in the dev container: `npm test`, lint, format check, `cargo nextest` (lib and integration), the dependency and license audit, `npm run build` then the E2E file of T032 and T033 and the screenshot walk; the release-only performance rows of T035
- [ ] T041 On macOS, on the macOS VM: the Rust tests and the E2E file of T032 and T033; screenshots of the filter menus and a filtered list capture the app window only
- [ ] T042 On Windows, on the Windows VM: the Rust tests and the E2E file of T032 and T033; screenshots as T041
- [ ] T043 Run quickstart.md's automated checks; record that its manual checks M1 and M2 are for a release
- [ ] T044 Close-out at pull request time (plan.md "Close-out"): `Closes #361` in the description, checked in `closingIssuesReferences`; the issue's `needs spec` label swapped for `has spec` once the spec is final

---

## Dependencies & Execution Order

- T001 to T004 first (they make the types compile); T003 and T004 touch the files the later UI tasks extend.
- US1 (T005 to T010) is the MVP; T009 is the menu every later UI task extends.
- US2 (T011) needs only T008.
- US3 (T012 to T016) needs US1; T016 needs T003.
- US4 (T017 to T019) needs T008; T018 needs T010.
- US5 (T020 to T023) needs T002 and T009.
- US6 (T024 to T031) needs T003 and T009 (the shared group); T027 and T028 before T031.
- E2E (T032, T033) after the stories; polish last, T040 to T042 before the pull request.

## Parallel Example: User Story 6

```bash
Task: "Rust tests in src-tauri/tests/policy_search_test.rs"               # T024
Task: "Vitest in src/features/insurance/InsurancePage.test.tsx"           # T025
Task: "Vitest in src/features/insurance/insuranceService.test.ts"         # T026
```

## Implementation Strategy

1. US1 alone answers the issue's main need (which firearms still need their papers) and is the MVP.
2. US2 to US4 complete the collection page: both choices, the resets and export, the shown totals.
3. US5 carries the menu to the Accessories page; US6 adds the filter to the Insurance page, the only new toolbar.
