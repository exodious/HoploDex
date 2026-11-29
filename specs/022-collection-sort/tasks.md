---

description: "Task list for feature 022, Sort the Collection"
---

# Tasks: Sort the Collection

**Input**: Design documents from `specs/022-collection-sort/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The project constitution's Testing Standards principle is NON-NEGOTIABLE — every user story includes its test tasks (written first, expected to fail, then implementation makes them pass), each at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to
- In this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them as `022 FR-001`, `022 US1-2`, `022 research.md §3`; `npm test` fails on a bare one
- Work that must be built, tested or run on a specific platform gets one task per platform

---

## Phase 1: Setup

- [X] T001 Create `src-tauri/tests/collection_sort_test.rs` (module doc: 022's ops tests on real databases) and declare `mod collection_sort_test;` in `src-tauri/tests/integration.rs` in alphabetical order

---

## Phase 2: Foundational

- [X] T002 Create `src-tauri/src/commands/list_sort.rs` and declare `pub mod list_sort;` in `src-tauri/src/commands/mod.rs`: `pub enum SortBy { MakeModel (default), EstimatedValue, AcquisitionPrice, AcquisitionDate, YearOfManufacture, CreatedAt, UpdatedAt }` and `pub enum SortDirection { Asc (default), Desc }` (`Deserialize`, `#[serde(rename_all = "snake_case")]`, `Copy`, `PartialEq`, `Debug`, `Default`); `pub struct ListSort { pub by: SortBy, pub direction: SortDirection }` (`Deserialize` with both fields required, `Default`, `Copy`); `#[derive(Serialize)] #[serde(untagged)] pub enum SortValue { Number(i64), Text(String) }` with a `from_sql(rusqlite::types::Value) -> Option<SortValue>` (Integer → Number, Text → Text, anything else → None); `impl ListSort { pub fn sorted_value(self, alias: &str) -> String }`, the column the statement selects as `sort_value`: `NULL` for `MakeModel` and `EstimatedValue`, the sorted value otherwise (research.md §3), and `pub fn order_by(self, alias, ties: &str) -> String` per research.md §2 (`v IS NULL, v ASC|DESC, <ties>`; `NULLIF(TRIM(acquisition_date), '')`; `MakeModel` → `make D, model D, <ties without make and model>`), every piece a fixed string chosen by the enum, with a one-line comment saying so. Unit-test `order_by` and `sorted_value` in the same file for one key in each direction and for `MakeModel`
- [X] T003 In `src-tauri/src/commands/firearms.rs`, `#[serde(default)] pub sort: ListSort` on `ListFirearmsInput` and `#[serde(skip_serializing_if = "Option::is_none")] pub sort_value: Option<SortValue>` on `FirearmSummary`; in `src-tauri/src/commands/accessories.rs`, the same on `ListAccessoriesInput` and `AccessorySummary`. Set `sort_value: None` in each summary literal for now. Fix every struct literal of either input or summary that the new fields break (`..Default::default()` where a literal lists fields), across `src-tauri/src` and `src-tauri/tests`
- [X] T004 [P] In `src/features/browse/types.ts`: `export type SortBy = "make_model" | "estimated_value" | "acquisition_price" | "acquisition_date" | "year_of_manufacture" | "created_at" | "updated_at"`, `export type SortDirection = "asc" | "desc"`, `export interface ListSort { by: SortBy; direction: SortDirection }`, `export const DEFAULT_SORT: ListSort = { by: "make_model", direction: "asc" }`; `sort?: ListSort` on `ListFirearmsInput`; `sortValue?: number | string` on `FirearmSummary`; `sort: ListSort` on `BrowseState`. In `src/features/accessories/types.ts`, `sort?: ListSort` on `ListAccessoriesInput` and `sortValue?: number | string` on `AccessorySummary`; in `src/features/accessories/AccessoriesPage.tsx`, `sort: ListSort` on `AccessoryBrowseState`; in `src/features/app/AppShell.tsx`, `sort: DEFAULT_SORT` in both initial browse states. Fix the test fixtures the new fields break

**Checkpoint**: both inputs take a sort and ignore it; everything still builds and passes.

---

## Phase 3: User Story 1 - See the Most Valuable Firearms First (Priority: P1) 🎯 MVP

**Goal**: Sort by › Est. value lists the most valuable firearm first, missing values last both ways.

**Independent Test**: spec.md US1's.

### Tests for User Story 1

- [X] T005 [P] [US1] In `src-tauri/tests/collection_sort_test.rs`, tests citing `022 US1-1`, `US1-2`, `US1-3`, `FR-003`, `FR-004`: five firearms valued 3200, 450, 1300, none, 350 list in that value order highest first with the unvalued last, and lowest first with the unvalued still last; two with the same value are in make, then model order in both directions; two with the same make and model and value are in the order added; the default input (no `sort`) is make, then model
- [X] T006 [P] [US1] Create `src/features/browse/SortMenu.test.tsx`: with `{ by: "estimated_value", direction: "desc" }` the button reads "Sort by" "Est. value" with the accessible name "Sort by, Est. value, highest first"; the menu has the groups "Sort by" (the options given, the current one checked) and "Order" ("Highest first" checked, "Lowest first"); choosing "Date acquired" calls back with `{ by: "acquisition_date", direction: "desc" }` (its usual order), choosing "Lowest first" with `{ by: "estimated_value", direction: "asc" }`; Make & model reads "A to Z" / "Z to A" and its name "Sort by, Make & model, a to z"; an item chosen by keyboard (ArrowDown, Enter) calls back (022 FR-002, FR-008, SC-004)
- [X] T007 [P] [US1] In `src/features/browse/CollectionPage.test.tsx`: the Sort by button follows "Group by"; choosing Est. value calls `list_firearms` with `sort: { by: "estimated_value", direction: "desc" }` and changes `BrowseState.sort`; list and tile views render the same groups in the same order (022 US1-1, US1-4)

### Implementation for User Story 1

- [X] T008 [US1] In `ops::list_firearms` (`src-tauri/src/commands/firearms.rs`), replace `ORDER BY f.make, f.model` with `input.sort.order_by("f", "f.make, f.model, f.id")`, select `input.sort.sorted_value("f")` as the last column, and set `summary.sort_value` from it with `SortValue::from_sql` (research.md §2, §3); the statement becomes a `format!` of the fixed text
- [X] T009 [P] [US1] In `src/components/Icon.tsx`, add `arrowDown: "M10 4v12M5.5 11.5 10 16l4.5-4.5"` and `arrowUp: "M10 16V4M5.5 8.5 10 4l4.5 4.5"` to the paths
- [X] T010 [US1] In `src/features/browse/types.ts`, `SORT_OPTIONS: SortOption[]` (`{ value: SortBy; label: string; usual: SortDirection; first: string; second: string }`, where `first` is the usual order's words) in the order of contracts/ui-sort.md §3, with `ORDER_WORDS` derivable from it; create `src/features/browse/SortMenu.tsx`: `SortMenu` (props: `value: ListSort`, `onChange(next: ListSort)`, `options: SortOption[]`), built from the shared `Menu`, `MenuRadioGroup` (with `label`), `MenuRadioItem` and `MenuSeparator` as `GroupByMenu` is, the trigger a `Button size="sm" className="hd-groupby"` with `hd-groupby__prompt` "Sort by", `hd-groupby__value` the label, `Icon` `arrowDown` or `arrowUp` (down for the order whose words are "Highest first", "Newest first" or "Z to A"), and the chevron; accessible name "Sort by, <label>, <order words in lower case>" (contracts/ui-sort.md §2, §3, research.md §4)
- [X] T011 [US1] In `src/features/browse/CollectionPage.tsx`, put `SortMenu` with `SORT_OPTIONS` right after `GroupByMenu`, pass `browse.sort` to `listFirearms`, add it to the effect's dependencies and to `useRenderLimit`'s key

**Checkpoint**: US1 works on its own.

---

## Phase 4: User Story 2 - Find What Was Bought, Added or Changed Most Recently (Priority: P1)

**Goal**: every other field sorts both ways, and the list and tiles show the sorted value.

**Independent Test**: spec.md US2's.

### Tests for User Story 2

- [X] T012 [P] [US2] In `src-tauri/tests/collection_sort_test.rs`, tests citing `022 US2-1` to `US2-6`, `FR-003`, `FR-005`: Date acquired both ways with a firearm without a date last, and `sortValue` the stored `YYYY-MM-DD` (absent for the one without); Price paid with 1100, 0 and 640 and one without, $0 before the missing one in both directions and `sortValue` a number; Date added newest first, Last changed moving an edited firearm (edited with `ops::update_firearm`) first while Date added keeps it last (set `created_at`/`updated_at` directly with distinct seconds, since tests run within one second); firearms sharing one `created_at` order by make, then model; Year of manufacture 1943, 1978, 2024 and none both ways; `sortValue` absent under Make & model and Est. value
- [X] T013 [P] [US2] Create `src/features/browse/sortLine.test.ts`: `sortLine("acquisition_price", 1100)` is "Paid $1,100", `("acquisition_date", "2024-11-15")` "Acquired Nov 15, 2024", `("year_of_manufacture", 1978)` "Made in 1978", `("created_at", "2026-11-16 12:00:51")` "Added Nov 16, 2026", `("updated_at", …)` "Changed …", and `null` for `make_model`, `estimated_value` and an absent value (contracts/ui-sort.md §4)
- [X] T014 [P] [US2] In `src/features/browse/BrowseList.test.tsx` and `src/features/browse/BrowseTiles.test.tsx`: with `sortBy="acquisition_date"` a firearm with `sortValue` shows "Acquired …" under its serial number (in the row) and under its caliber and serial (on the tile); one without shows no such line; with no `sortBy` or `estimated_value` neither does (022 FR-011, US2-7)

### Implementation for User Story 2

- [X] T015 [US2] Create `src/features/browse/sortLine.ts`: `sortLine(by: SortBy, value: number | string | undefined): string | null` (research.md §5), with `formatDollars` and `formatDate` (dates of `created_at`/`updated_at` from `value.slice(0, 10)`, as the record page does)
- [X] T016 [US2] In `src/features/browse/BrowseList.tsx` and `src/features/browse/BrowseTiles.tsx`, take `sortBy?: SortBy` and render `sortLine` as `<p className="hd-mountline">` after the serial line in the row's names (before `MountLines`), and as `<span className="hd-tile__meta">` after the tile's caliber and serial; include `sortBy` in `BrowseList`'s column memo; in `src/features/browse/CollectionPage.tsx`, keep the sort the groups were fetched with beside them (one state) and pass its `by` to both layouts (research.md §5)

**Checkpoint**: US1 and US2 work.

---

## Phase 5: User Story 3 - Sort Within Groups, Search Results and Disposed Firearms (Priority: P2)

**Goal**: the sort applies within groups, to search results, to disposed firearms shown, and to "Current results".

**Independent Test**: spec.md US3's.

### Tests for User Story 3

- [X] T017 [P] [US3] In `src-tauri/tests/collection_sort_test.rs`, tests citing `022 US3-1` to `US3-3`, `FR-006`: grouped by type and sorted by value, the groups are in their usual order and each holds its firearms highest value first; a search's results follow the sort; with `include_disposed` a disposed firearm sits among the active ones by its value
- [X] T018 [P] [US3] In `src-tauri/tests/export_test.rs`, a test citing `022 US3-5`, `FR-012`: `export_records` with `scope "filtered"` and a filter sorted by value lists the matched firearms highest value first, then a firearm mounted on one of them that the filter didn't match
- [X] T019 [P] [US3] In `src/features/browse/CollectionPage.test.tsx`: with a sort chosen, clearing the search, changing the grouping and switching the view leave `BrowseState.sort` unchanged (022 US3-4, FR-010)
- [X] T020 [P] [US3] In `src/features/import-export/ExportDialog.test.tsx`: with a search and a sort in `BrowseState`, `get_export_scope` and `export_collection` receive the filter with that `sort`; with only a sort, "Current results" is not offered (022 FR-012, contracts/ui-sort.md §6)

### Implementation for User Story 3

- [X] T021 [US3] In `src/features/import-export/ExportDialog.tsx`, `exportFilter` adds `sort: browse.sort` to the filter, leaving `filterActive` and the description as they are (research.md §6)

**Checkpoint**: grouping, search, disposed and export follow the sort (the backend needed no change beyond T008).

---

## Phase 6: User Story 4 - Return to the Usual Order (Priority: P2)

**Goal**: Make & model is one choice away and is what each open starts with.

**Independent Test**: spec.md US4's.

### Tests for User Story 4

- [X] T022 [P] [US4] In `src-tauri/tests/collection_sort_test.rs`, tests citing `022 US4-1`, `US4-2`: `make_model` `asc` is the default input's order; `desc` reverses make and model, firearms sharing both still in the order added
- [X] T023 [P] [US4] In `src/features/app/AppShell.test.tsx`: the collection page and the Accessories page start with Sort by "Make & model" (the button's accessible name "Sort by, Make & model, a to z") (022 US4-3, FR-009)

### Implementation for User Story 4

- [X] T024 [US4] Nothing beyond T002, T004 and T010 if T022 and T023 pass; fix what they show otherwise

---

## Phase 7: User Story 5 - Sort the Accessories Page the Same Way (Priority: P3)

**Goal**: the Accessories page has the same Sort by menu, less Year of manufacture.

**Independent Test**: spec.md US5's.

### Tests for User Story 5

- [X] T025 [P] [US5] In `src-tauri/tests/collection_sort_test.rs`, tests citing `022 US5-1`, `FR-013`: accessories valued 800, 1450 and none sort 1450, 800, none; each other field both ways with `sortValue`; two with the same make and model and value order by the kind's place in the kinds list, then the order added; `year_of_manufacture` is `VALIDATION_ERROR`; the default input is today's order
- [X] T026 [P] [US5] In `src/features/accessories/AccessoriesPage.test.tsx`: the Sort by button follows "Group by"; the menu offers Make & model, Value, Price paid, Date acquired, Date added and Last changed, and no Year of manufacture; choosing Value calls `list_accessories` with `sort: { by: "estimated_value", direction: "desc" }`; with Date acquired an accessory with `sortValue` shows "Acquired …" in the list and on its tile (022 US5-2, FR-013)

### Implementation for User Story 5

- [X] T027 [US5] In `ops::list_accessories` (`src-tauri/src/commands/accessories.rs`), refuse `SortBy::YearOfManufacture` with `CommandError::new("VALIDATION_ERROR", "Accessories have no year of manufacture.")`, then order with `input.sort.order_by("a", "a.make, a.model, k.sort_order, a.id")` and read `sort_value` as T008 does; update the function's doc comment (the order within a group is the sort's)
- [X] T028 [US5] In `src/features/browse/types.ts`, `ACCESSORY_SORT_OPTIONS`: `SORT_OPTIONS` less `year_of_manufacture`, with "Value" for `estimated_value`; in `src/features/accessories/AccessoriesPage.tsx`, `SortMenu` with them after its `GroupByMenu`, `browse.sort` sent to `listAccessories` and in the effect's dependencies and render-limit key, the fetched sort kept with the groups, and `sortLine` in its list rows (`<p className="hd-mountline">` under the serial, before the mount lines) and tiles (`<span className="hd-tile__meta">`)

---

## Phase 8: E2E journeys

- [X] T029 In `e2e/support/ui.ts`, add `sortBy(label: string)`, which opens the menu whose trigger's accessible name starts with "Sort by" and clicks the radio item whose text is `label` (in either group, so it also chooses an order), as `groupBy` does, then settles
- [X] T030 In `e2e/specs/browse-search.e2e.ts`, one `describe` per story sharing the records the first creates (plan.md Test Levels): `describe("022 US1 - See the Most Valuable Firearms First")`: three uniquely named firearms with values and one without, found by their shared name; focus the Sort by button by keyboard, open it with Enter, move to Est. value with the arrow keys and Enter: the order is highest first with the unvalued last and the button's name "Sort by, Est. value, highest first"; `sortBy("Lowest first")` turns it round; the Accessories tab and back keep it. `describe("022 US2 - Find What Was Bought, Added or Changed Most Recently")`: `sortBy("Date acquired")`, newest first with "Acquired …" under each serial, and the same lines in Tiles. `describe("022 US3 - Sort Within Groups, Search Results and Disposed Firearms")`: grouped by type, the order inside the group follows the sort. `describe("022 US4 - Return to the Usual Order")`: `sortBy("Make & model")` restores make and model order
- [X] T031 In `e2e/specs/browse-search.e2e.ts` (`accessories-browse.e2e.ts` runs only with real input, on Linux), `describe("022 US5 - Sort the Accessories Page the Same Way")`: three accessories made through the backend, then lock and reopen the database so the page loads them, the collection's sort back at Make & model; the menu has no Year of manufacture; `sortBy("Value")` lists the more valuable first; the collection page's Sort by still reads Make & model

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T032 [P] In `src-tauri/tests/performance_test.rs`, release-only rows (FR-014, SC-002): on the seeded 10,000 firearms, after giving two thirds of them an estimated value, a price, an acquisition date and a year (one `UPDATE`), `list_firearms` with each `SortBy` in both directions, alone, with a search and grouped by type, within 500 ms; at 10,000 accessories, `list_accessories` with each of its sorts; record the timings in research.md §7
- [X] T033 [P] In `e2e/screenshots/screens.e2e.ts`, after `03-collection-search`, shoot `110-collection-sort-menu-${suffix}` (the Sort by menu open) and `111-collection-sorted-by-date-acquired-${suffix}` (the "Acquired …" lines), and on the Accessories page `112-accessories-sort-menu-${suffix}`; put the sort back to Make & model after
- [X] T034 [P] `_Amended by_` notes (CLAUDE.md, one italic line each, linking to `specs/022-collection-sort/`): `specs/001-firearms-inventory/spec.md` FR-012 (the order inside each group follows the Sort by menu) and FR-013 (search results too); `specs/001-firearms-inventory/contracts/tauri-commands.md` `list_firearms` (`sort`, `sortValue`) and `export_collection` (the filter's `sort` orders "Current results"); `specs/006-accessory-links/spec.md` FR-016 (the Accessories page has the Sort by menu); `specs/006-accessory-links/contracts/tauri-commands.md` `list_accessories` (`sort`, `sortValue`)
- [X] T035 [P] In `docs/architecture/frontend.md`, name `SortMenu` and `sortLine` among `features/browse/`'s shared parts; in `docs/architecture/commands-and-session.md` (or wherever the commands' modules are listed), `commands/list_sort.rs`
- [X] T036 Confirm `docs/attack-surface.md` is unchanged (research.md §8); `npm test` runs its check and the citation check
- [X] T037 On Linux, in the dev container: `npm test`, lint, format check, `cargo nextest` (lib and integration), the dependency and license audit, `npm run build` then the E2E files of T030 and T031 and the screenshot walk; the release-only performance rows of T032
- [ ] T038 On macOS, on the macOS VM: the Rust tests and the E2E files of T030 and T031; screenshots of the Sort by menu and a sorted list capture the app window only
- [ ] T039 On Windows, on the Windows VM: the Rust tests and the E2E files of T030 and T031; screenshots of the Sort by menu and a sorted list capture the app window only
- [ ] T040 Run quickstart.md's automated checks; record that its manual checks M1 to M5 are for a release
- [ ] T041 Close-out at pull request time (plan.md "Close-out"): `Closes #45` in the description and checked in `closingIssuesReferences`

---

## Dependencies & Execution Order

- T001 to T004 before everything.
- US1 (T005 to T011) first: T008 is the backend sort every later story uses, T010 and T011 the menu every later UI task extends.
- US2 (T012 to T016) needs T008 and T011.
- US3 (T017 to T021) needs T008; T021 needs T004.
- US4 (T022 to T024) needs T008 and T011.
- US5 (T025 to T028) needs T002, T010 and T015.
- E2E (T029 to T031) after the stories; polish last, T037 to T039 before the pull request.

## Parallel Example: User Story 2

```bash
Task: "Rust tests in src-tauri/tests/collection_sort_test.rs"          # T012
Task: "Vitest in src/features/browse/sortLine.test.ts"                 # T013
Task: "Vitest in BrowseList.test.tsx and BrowseTiles.test.tsx"         # T014
```

## Implementation Strategy

1. US1 alone answers the issue's first question (the most valuable firearms) and is the MVP.
2. US2 adds the other requested fields and the line that shows them; US3 and US4 make the sort hold with grouping, search, disposed firearms and the export, and keep the usual order one choice away.
3. US5 carries the same menu to the Accessories page.
