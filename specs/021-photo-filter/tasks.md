---

description: "Task list for feature 021, Photo Filter"
---

# Tasks: Photo Filter

**Input**: Design documents from `specs/021-photo-filter/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The project constitution's Testing Standards principle is NON-NEGOTIABLE — every user story includes its test tasks (written first, expected to fail, then implementation makes them pass), each at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to
- In this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them as `021 FR-001`, `021 US1-2`, `021 research.md §3`; `npm test` fails on a bare one
- Work that must be built, tested or run on a specific platform gets one task per platform

---

## Phase 1: Setup

No setup: no new dependency, file layout or test program (the Rust tests join existing files declared in `src-tauri/tests/integration.rs`).

---

## Phase 2: Foundational

- [X] T001 In `src-tauri/src/commands/firearms.rs`, add `pub enum PhotoFilter { Any, With, Without }` (`Deserialize`, `#[serde(rename_all = "lowercase")]`, `Default` = `Any`, `Copy`, `PartialEq`), and `#[serde(default)] pub photos: PhotoFilter` on `ListFirearmsInput`; in `src-tauri/src/commands/accessories.rs`, the same field on `ListAccessoriesInput` (reusing the enum). Values: `"any" | "with" | "without"`, default `"any"` (data-model.md, contracts/tauri-commands.md). Fix every struct literal of either input that the new field breaks (`..Default::default()` where a literal lists fields)
- [X] T002 [P] In `src/features/browse/types.ts`, add `export type PhotoFilter = "any" | "with" | "without"`, `photos?: PhotoFilter` on `ListFirearmsInput`, `shownValue: number` on `ListFirearmsOutput`, and `photos: PhotoFilter` on `BrowseState`; in `src/features/accessories/types.ts`, `photos?: PhotoFilter` on its list input; in `src/features/accessories/AccessoriesPage.tsx`, `photos: PhotoFilter` on `AccessoryBrowseState`; in `src/features/app/AppShell.tsx`, `photos: "any"` in both initial browse states. Fix the test fixtures the new fields break

**Checkpoint**: both inputs take the choice and ignore it; everything still builds and passes.

---

## Phase 3: User Story 1 - See Which Firearms Still Need Photos (Priority: P1) 🎯 MVP

**Goal**: Filter › Photos: Without photos lists exactly the firearms with no photo of their own.

**Independent Test**: spec.md US1's.

### Tests for User Story 1

- [X] T003 [P] [US1] In `src-tauri/tests/list_firearms_test.rs`, tests citing `021 US1-1`, `US1-4`, `US1-5`, `FR-002`: with firearms with and without photos (added with `photo_ops::add_photo`), `photos: Without` lists exactly those without and `Any` lists all; deleting a firearm's only photo moves it from `With` to `Without`; a firearm whose only photo is on an accessory mounted on it is listed under `Without`, and that accessory's photo doesn't make it `With`; a firearm with only a document is `Without`
- [X] T004 [P] [US1] Create `src/features/browse/FilterMenu.test.tsx`: the button reads "Filter" "None" with the accessible name "Filter, None"; with Photos: Without photos it reads "1 on" ("Filter, 1 on"), with Disposed: Show as well "2 on"; the menu has the groups "Disposed firearms" (Hide, Show) and "Photos" (Any, With photos, Without photos) with the current choices checked; choosing an item by keyboard (ArrowDown, Enter) calls back with the new choice (021 FR-006, SC-004)
- [X] T005 [P] [US1] In `src/features/browse/CollectionPage.test.tsx`: the "Show disposed" checkbox is gone and the Filter button is beside "Group by"; choosing Without photos calls `list_firearms` with `photos: "without"` and changes `BrowseState.photos`; list and tile views render the same groups (021 US1-1, US1-2)

### Implementation for User Story 1

- [X] T006 [US1] In `ops::list_firearms` (`src-tauri/src/commands/firearms.rs`), add to the WHERE clause `AND (:photos = 'any' OR (:photos = 'with') = EXISTS (SELECT 1 FROM photos p WHERE p.firearm_id = f.id))`, bound from `input.photos` as `"any" | "with" | "without"` (research.md §1); comment why it reads `photos`, not `thumbnail_photo_id`
- [X] T007 [US1] Create `src/features/browse/FilterMenu.tsx`: `FilterMenu` (props: `noun: "firearms" | "accessories"`, `includeDisposed`, `photos`, `onChange(patch)`), built from the shared `Menu`, `MenuRadioGroup` (with `label`), `MenuRadioItem` and `MenuSeparator` as `GroupByMenu` is, the trigger a `Button size="sm" className="hd-groupby"` with `hd-groupby__prompt` "Filter" and `hd-groupby__value` "None" / "N on", accessible name "Filter, None" / "Filter, N on" (contracts/ui-filters.md §2, research.md §4)
- [X] T008 [US1] In `src/features/browse/CollectionPage.tsx`, replace the "Show disposed" checkbox with `FilterMenu` right after `GroupByMenu`, pass `photos` to `listFirearms`, add `browse.photos` to the effect's dependencies and to `useRenderLimit`'s key

**Checkpoint**: US1 works on its own.

---

## Phase 4: User Story 2 - Find Firearms That Have Photos (Priority: P2)

**Goal**: Photos: With photos lists exactly the firearms with at least one photo of their own, once each.

### Tests for User Story 2

- [X] T009 [P] [US2] In `src-tauri/tests/list_firearms_test.rs`, citing `021 US2-1`, `US2-2`: `photos: With` lists exactly the firearms with photos, and a firearm with three photos once

### Implementation for User Story 2

- [X] T010 [US2] Nothing beyond T006 and T008 is expected; make T009 pass

---

## Phase 5: User Story 3 - Combine Filters and Search, and Reset Them in One Click (Priority: P2)

**Goal**: the filters combine with the search and grouping; Reset all clears the search and filters; the export's "Current results" follows the photo filter.

### Tests for User Story 3

- [X] T011 [P] [US3] In `src-tauri/tests/list_firearms_test.rs`, citing `021 US3-1` to `US3-4`: `Without` with a three-character search and with a two-character one (the `LIKE` path) lists only the matching firearms without photos; `With` grouped by type leaves out a type with no firearm with photos; a disposed firearm with photos is listed under `With` only with `include_disposed`, and a disposed one without photos under `Without` with it
- [X] T012 [P] [US3] In `src-tauri/tests/export_test.rs`, citing `021 US3-9`, `FR-012`: `get_export_scope` and `export_collection` with `scope: "filtered"` and `photos: Without` count and export exactly the firearms without photos and what is mounted on them
- [X] T013 [P] [US3] In `src/features/browse/CollectionPage.test.tsx`, citing `021 US3-5` to `US3-8`: Reset all is absent with no search and default filters, present with a search alone, with a filter alone, and with both; choosing it sets `query: ""`, `includeDisposed: false`, `photos: "any"` and keeps `groupBy` and `view`; the search's clear button and "Clear search" change only `query`; with no search and no match, the empty state reads "No firearms match the filters." with "Reset filters" (filters only) and, while disposed are hidden, "Include N disposed firearms" setting `includeDisposed: true`; with a search and no match and a filter on, "Reset filters" is under the existing text
- [X] T014 [P] [US3] In `src/features/import-export/ExportDialog.test.tsx`, citing `021 FR-012`: "Current results" is offered with Photos not Any and no search; the filter sent has `photos`; the descriptions are contracts/ui-filters.md §6's five, and with disposed shown "Active firearms" reads "Firearms" and ", not counting disposed ones" is left out

### Implementation for User Story 3

- [X] T015 [US3] In `src/features/browse/FilterMenu.tsx`, add `ResetAllButton` (props: `visible`, `onReset`): a ghost `Button size="sm" icon="revert"` reading "Reset all" with the title "Clear the search and reset the filters", rendered only when `visible` (contracts/ui-filters.md §3, research.md §5); in `CollectionPage.tsx`, render it right after `FilterMenu`, visible while `browse.query.trim()` is non-empty or a filter is on, resetting `query`, `includeDisposed` and `photos` in one `onBrowseChange`
- [X] T016 [US3] In `src/features/browse/CollectionPage.tsx`, the empty state of contracts/ui-filters.md §5: "No firearms match the filters." with no search, a "Reset filters" link while a filter is on, the existing "Include N disposed firearms" link
- [X] T017 [US3] In `src/features/import-export/ExportDialog.tsx`, `exportFilter` passes `photos` and counts `photos !== "any"` as narrowing; the "Current results" description follows contracts/ui-filters.md §6; add `browse.photos` to the filtered-scope effect's dependencies

---

## Phase 6: User Story 4 - See the Count and Value of What Is Shown (Priority: P2)

**Goal**: while the list is narrowed, the heading reads "N of M firearms · $X of $Y estimated replacement value".

### Tests for User Story 4

- [X] T018 [P] [US4] In `src-tauri/tests/list_firearms_test.rs`, citing `021 US4-1`, `US4-4`, `US4-6`, `FR-010`: `shown_value` is the shown active firearms' values plus the active records mounted on them at any depth (an accessory on an accessory on a shown firearm); a mounted accessory is counted once; a firearm mounted on another shown firearm is counted once; a disposed firearm shown with `include_disposed` and a disposed accessory mounted on a shown firearm add nothing; a record with no value adds nothing; an empty list is 0
- [X] T019 [P] [US4] In `src/features/browse/CollectionPage.test.tsx`, citing `021 US4-1` to `US4-5`: with Photos not Any or a search, the heading reads "**N** of M firearms · **$X** of $Y estimated replacement value" (N the active firearms in the response, X its `shownValue`, Y the summary's `collectionTotal`), "1 of 9 firearms" for one; with no search and Any (Disposed Hide or Show) it reads as today; a disposed firearm shown is not counted in N; "· D disposed" is unchanged; the attention banner still names a firearm the filter hides

### Implementation for User Story 4

- [X] T020 [US4] In `src-tauri/src/commands/firearms.rs`, add `shown_value: i64` to `ListFirearmsOutput` (`shownValue` over IPC) and a `shown_value` function called by `ops::list_firearms`: from the active firearms in the rows read, collect them and every record `MountGraph::below` each of them into one `HashSet<RecordRef>`; sum the estimated values of the active firearms in the set (from the rows, and for firearms below that aren't listed, one query of active firearms' values) and of the active accessories in it (one query `SELECT id, estimated_value FROM accessories WHERE status = 'active'`), with `saturating_add` as `services::valuation` does (research.md §3)
- [X] T021 [US4] In `src/features/browse/CollectionPage.tsx`, `PageHeader` takes the shown figures: while the fetched list's query was non-empty or its photos weren't `any`, render contracts/ui-filters.md §4's "N of M" heading from that response (keep the query and photos the response was fetched for beside `groups`, so a newer filter never pairs with an older list)

---

## Phase 7: User Story 5 - Filter the Accessories Page the Same Way (Priority: P3)

**Goal**: the Accessories page has the same Filter menu, Reset all, empty state and a heading count that follows its list.

### Tests for User Story 5

- [X] T022 [P] [US5] In `src-tauri/tests/list_accessories_test.rs`, citing `021 US5-1`, `US5-2`, `FR-013`: `photos: Without` and `With` over accessories' own photos; an accessory without a photo mounted on a firearm with photos is `Without`; combined with a search and `include_disposed`
- [X] T023 [P] [US5] In `src/features/accessories/AccessoriesPage.test.tsx`, citing `021 US5-1`, `US5-3`, `FR-013`: the checkbox is gone and the Filter menu reads "Disposed accessories"; choosing Without photos sends `photos: "without"`; the heading reads "**N** of M accessories" while narrowed and as today otherwise; Reset all and the empty state as on the collection page; the existing tests that tick "Show disposed" choose Disposed accessories: Show instead

### Implementation for User Story 5

- [X] T024 [US5] In `ops::list_accessories` (`src-tauri/src/commands/accessories.rs`), the photo term over `p.accessory_id = a.id`, as T006
- [X] T025 [US5] In `src/features/accessories/AccessoriesPage.tsx`, the toolbar, empty state and heading of contracts/ui-filters.md §1 to §5 with `noun="accessories"`, `photos` sent to `listAccessories` and in the effect's dependencies and render-limit key

---

## Phase 8: E2E journeys

- [X] T026 In `e2e/support/ui.ts`, add `filter(choice: string)`, which opens the menu whose trigger's accessible name starts with "Filter" and clicks the radio item whose text is `choice`, as `groupBy` does, then settles
- [X] T027 In `e2e/specs/record-firearm.e2e.ts` and `e2e/specs/accessories-dispose.e2e.ts`, replace each `toggle("Show disposed")` with `filter("Show")` and the toggle back with `filter("Hide")`
- [ ] T028 In `e2e/specs/photos-documents.e2e.ts`, one `describe` per story sharing the records the first creates (plan.md Test Levels): `describe("021 US1 - See Which Firearms Still Need Photos")`: two uniquely named firearms, one given a photo; search their shared name, Filter › Without photos lists only the other; open it, add a photo, go back: it is gone; go to the Accessories tab and back: the filter is still on (FR-008). `describe("021 US2 - Find Firearms That Have Photos")`: With photos lists both. `describe("021 US3 - Combine Filters and Search, and Reset Them in One Click")`: Reset all empties the search and the button reads "Filter, None". `describe("021 US4 - See the Count and Value of What Is Shown")`: with the search and a filter on, the heading reads "N of M firearms · $X of $Y …" and after Reset all it has no "of"
- [ ] T029 In `e2e/specs/photos-documents.e2e.ts`, `describe("021 US5 - Filter the Accessories Page the Same Way")`: two uniquely named accessories, one given a photo; on the Accessories page, Filter › Without photos and a search for their shared name list only the other, the heading reads "1 of … accessories"; Reset all

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T030 [P] In `src-tauri/tests/performance_test.rs`, release-only rows (FR-014, SC-002): at 10,000 firearms with 5,000 given one small photo row each, `list_firearms` with `With` and `Without`, alone, with a search and grouped by type, within 500 ms; at 10,000 accessories likewise for `list_accessories`; record the timings in research.md §8
- [ ] T031 [P] In `e2e/screenshots/screens.e2e.ts`, after `03-collection-search`, shoot `107-collection-filter-menu-${suffix}` (the Filter menu open) and `108-collection-filtered-${suffix}` (Without photos, the heading "N of M", Reset all), and on the Accessories page `109-accessories-filtered-${suffix}`; reset after
- [X] T032 [P] `_Amended by_` notes (CLAUDE.md, one italic line each, linking to `specs/021-photo-filter/`): `specs/001-firearms-inventory/spec.md` FR-015 (the heading shows the shown part "of" the total while narrowed) and FR-025 (the toggle is the Filter menu's Disposed firearms); `specs/001-firearms-inventory/contracts/tauri-commands.md` `list_firearms` (`photos`, `shownValue`) and `export_collection` (the filter carries `photos`); `specs/006-accessory-links/spec.md` FR-016 (the disposed toggle is the Filter menu's); `specs/006-accessory-links/contracts/tauri-commands.md` `list_accessories` (`photos`)
- [X] T033 [P] In `docs/architecture/frontend.md`, name `FilterMenu` (with `ResetAllButton`) among `features/browse/`'s shared parts
- [X] T034 Confirm `docs/attack-surface.md` is unchanged (research.md §9); `npm test` runs its check and the citation check
- [ ] T035 On Linux, in the dev container: `npm test`, lint, format check, `cargo nextest` (lib and integration), the dependency and license audit, `npm run build` then the E2E files of T027 to T029 and the screenshot walk; the release-only performance rows of T030
- [ ] T036 On macOS, on the macOS VM: the Rust tests and the E2E files of T027 to T029; screenshots of the Filter menu and a filtered list capture the app window only
- [ ] T037 On Windows, on the Windows VM: the Rust tests and the E2E files of T027 to T029; screenshots of the Filter menu and a filtered list capture the app window only
- [ ] T038 Run quickstart.md's automated checks; record that its manual checks M1 to M5 are for a release
- [ ] T039 Close-out at pull request time (plan.md "Close-out"): `Closes #14` in the description and checked in `closingIssuesReferences`; the #15 and #45 comments if they are still open

---

## Dependencies & Execution Order

- T001 and T002 before everything.
- US1 (T003 to T008) first: T007 and T008 are the menu every later UI task extends.
- US2 (T009, T010) needs only T006.
- US3 (T011 to T017) needs US1's UI; T012 and T017 need T001.
- US4 (T018 to T021) needs T001; T021 needs T008.
- US5 (T022 to T025) needs T007.
- E2E (T026 to T029) after the stories; polish last, T035 to T037 before the pull request.

## Parallel Example: User Story 3

```bash
Task: "Rust tests in src-tauri/tests/list_firearms_test.rs"              # T011
Task: "Rust tests in src-tauri/tests/export_test.rs"                     # T012
Task: "Vitest in src/features/browse/CollectionPage.test.tsx"            # T013
Task: "Vitest in src/features/import-export/ExportDialog.test.tsx"       # T014
```

## Implementation Strategy

1. US1 alone answers the issue's main need (which firearms still need photos) and is the MVP.
2. US2 and US3 complete the filter and its reset; US4 adds the shown totals the owner asked for.
3. US5 carries the same menu to the Accessories page.
