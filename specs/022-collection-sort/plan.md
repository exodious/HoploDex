# Implementation Plan: Sort the Collection

**Branch**: `fm/hoplodex-045-collection-sort` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/022-collection-sort/spec.md`

## Summary

Both list pages get a **Sort by** menu button beside "Group by". It holds what to sort by and an "Order" part worded for that choice; the button names the choice and shows an arrow for the order. Sorting by a field the list doesn't show puts a quiet line under each record's serial number and on its tile ("Acquired Nov 15, 2024"). The sort is kept while moving between pages, starts at Make & model each time a database is opened, and "Current results" exports in the page's order.

- **Backend.** `list_firearms` and `list_accessories` take `sort: { by, direction }` and order their one statement by it: the sorted value with missing values last, then make, model (and kind for accessories), then id (research.md §1, §2). The `ORDER BY` is built from the closed enum only. Each summary gains `sortValue`, the value sorted by when the list doesn't show it (research.md §3). The export's "Current results" follows through the `ListFirearmsInput` it already passes (research.md §6).
- **Frontend.** A shared `SortMenu` in `features/browse/`, built from the shared `Menu` parts as `GroupByMenu` is, and one `sortLine` formatter for the line (research.md §4, §5). `sort` joins both pages' browse state.

## Technical Context

**Language/Version**: Rust (stable, edition per `src-tauri/Cargo.toml`), TypeScript with React 18

**Primary Dependencies**: Tauri 2, rusqlite with SQLCipher, Radix's dropdown menu behind the shared `Menu`. No new dependency.

**Storage**: none new; no schema change, no migration, no seed or import change (data-model.md).

**Testing**: `cargo nextest` integration tests on real SQLCipher databases (a new `collection_sort_test.rs`, and `export_test.rs`), release-only timings in `performance_test.rs`; Vitest for the menu, the pages, the list and tiles and the export dialog; WebdriverIO E2E

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: each list within 500 ms at 10,000 records for every sort and direction, with and without a search and a grouping (spec FR-014, SC-002); timings in research.md §7

**Constraints**: no new shared UI primitive beyond two icon paths; the Enter rule (#44) and the menu's keyboard behaviour as `GroupByMenu`'s; nothing a record holds logged (013 FR-016); no text from the web view reaches the SQL

**Scale/Scope**: two list commands, one shared menu component, two pages with their list and tile layouts, the export dialog's filter

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: one small new module, `commands/list_sort.rs`, holding the sort's wire types and its `ORDER BY` terms, because two commands use them (research.md §1). The menu joins `GroupByMenu` in `features/browse/`. No new crate or layer. PASS.
- **II. Testing**: every scenario is placed below; Rust tests run on real databases. PASS.
- **III. UX Consistency**: one Sort by menu on both list pages, built from the shared `Menu`, `MenuRadioGroup` and `MenuRadioItem`, the button in `GroupByMenu`'s prompt and value styles; the line uses the existing `hd-mountline` style of "1 accessory mounted". The arrows join the shared `Icon` set. The open menu and a sorted list join the screenshot walk. PASS.
- **IV. Performance**: research.md §7. The sort is in the statement that already reads every row; SQLite sorts the rows the filter leaves, at most 10,000, in memory. PASS once the release timings are in.
- **V. User Privacy**: nothing new is stored or logged; the sort is not remembered (spec FR-009). PASS.
- **Security gates**: attack surface below; the per-PR AI review runs before the PR. Persistence: read-only change to two queries; nothing written.

**Attack surface** (`docs/attack-surface.md`): unchanged. Two enum fields on the input of two existing session-scoped read commands, deserialized by serde into closed sets, and one value on each summary; the `ORDER BY` text comes only from fixed strings chosen by the enum, never from the input's text. No command, path, capability or **Accepted** risk changes (research.md §8).

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `browse-search.e2e.ts` (its collection already holds firearms of different values): open Sort by from the keyboard, choose Est. value, see the most valuable first and the button named "Sort by, Est. value, highest first"; choose Lowest first and see the order turn round; go to the Accessories tab and back, and the sort is still on | — | US1-1, US1-2, US1-3 → Rust `collection_sort_test.rs` (each direction, missing values last, ties); US1-4 → Vitest `CollectionPage.test.tsx` (tiles get the same groups); US1-5 → covered by the journey |
| US2 | Same file: choose Date acquired, see the newest first with "Acquired …" under each serial, and the same line on the tiles | — | US2-1 to US2-6 → Rust (each field both ways, $0, edits move a firearm under Last changed and not under Date added, one import's records tie on Date added, year of manufacture); US2-7 and the line's text → Vitest (`sortLine.test.ts`, `BrowseList.test.tsx`, `BrowseTiles.test.tsx`) |
| US3 | Same file: with a sort on, group by type and search, and the order inside each group and the results follows the sort | — | US3-1 to US3-3 → Rust (groups, search, disposed); US3-4 → Vitest (`CollectionPage.test.tsx`: clearing the search and changing the grouping or view keep the sort); US3-5 → Rust `export_test.rs` (the filtered export lists the firearms in the sort's order) and Vitest `ExportDialog.test.tsx` (the filter carries the sort) |
| US4 | Same file: choose Make & model, and the list is back in make and model order | — | US4-1, US4-2 → Rust; US4-3 → Vitest `AppShell.test.tsx` (each open starts with Make & model, A to Z) |
| US5 | `browse-search.e2e.ts` (`accessories-browse.e2e.ts` runs only with real input, on Linux): lock and reopen the database, and the collection's sort is back to Make & model (US4-3); on the Accessories page choose Value and see the most valuable first, with no Year of manufacture offered; the collection page's sort is unchanged | — | US5-1 → Rust `collection_sort_test.rs` (accessories, each field, ties by kind, Year of manufacture refused); US5-2 → Vitest `AccessoriesPage.test.tsx`; US5-3 → covered by the journey |

The keyboard path of the menu (FR-008, SC-004) is the shared `Menu`'s, already covered by `Menu.test.tsx`; `SortMenu.test.tsx` checks the button's text and accessible name, that choosing a field applies its usual order, the Order part's words, and that the radio items choose by keyboard. A malformed sort (a field outside the set, Year of manufacture on accessories) is a Rust test: serde refuses it with `VALIDATION_ERROR`, as any malformed input. The screenshot walk adds the open Sort by menu and a list sorted by Date acquired on the collection page, and the open menu on the Accessories page (`e2e/screenshots/screens.e2e.ts`).

## Project Structure

### Documentation (this feature)

```text
specs/022-collection-sort/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md   # sort on both list inputs; sortValue on both summaries
│   └── ui-sort.md          # the toolbar, the Sort by menu, the line, the export
└── tasks.md
```

### Source Code (repository root)

```text
src-tauri/
├── src/commands/list_sort.rs     # SortBy, SortDirection, ListSort, SortValue; the ORDER BY terms (new)
├── src/commands/mod.rs           # pub mod list_sort
├── src/commands/firearms.rs      # ListFirearmsInput.sort; the ORDER BY and sort_value column; FirearmSummary.sort_value
├── src/commands/accessories.rs   # ListAccessoriesInput.sort (Year of manufacture refused); AccessorySummary.sort_value
└── tests/
    ├── collection_sort_test.rs   # 022 US1 to US5 (new)
    ├── integration.rs            # mod collection_sort_test
    ├── export_test.rs            # 022 US3-5
    └── performance_test.rs       # the sort rows at 10,000
src/components/Icon.tsx           # arrowDown, arrowUp
src/features/browse/
├── SortMenu.tsx                  # the shared menu (new)
├── SortMenu.test.tsx             # new
├── sortLine.ts                   # the line's text (new)
├── sortLine.test.ts              # new
├── types.ts                      # SortBy, SortDirection, ListSort, SORT_OPTIONS; BrowseState.sort; ListFirearmsInput.sort; FirearmSummary.sortValue
├── CollectionPage.tsx            # the toolbar, the fetch, the render limit's key
├── CollectionPage.test.tsx
├── BrowseList.tsx, BrowseTiles.tsx (+ tests)   # the line
└── collection.css                # the arrow's spacing, if the button needs it
src/features/accessories/
├── AccessoriesPage.tsx           # toolbar, fetch, list and tile line, AccessoryBrowseState.sort
├── AccessoriesPage.test.tsx
└── types.ts                      # ListAccessoriesInput.sort; AccessorySummary.sortValue
src/features/app/AppShell.tsx     # initial browse states (+ AppShell.test.tsx)
src/features/import-export/
├── ExportDialog.tsx              # exportFilter's sort
└── ExportDialog.test.tsx
e2e/support/ui.ts                 # sortBy(field), sortOrder(order)
e2e/specs/browse-search.e2e.ts    # 022 US1 to US5 journeys
e2e/screenshots/screens.e2e.ts    # the Sort by menu and a sorted list
docs/architecture/frontend.md     # SortMenu and sortLine in features/browse
specs/001-firearms-inventory/spec.md (FR-012, FR-013), specs/001-firearms-inventory/contracts/tauri-commands.md (list_firearms, export_collection),
specs/006-accessory-links/spec.md (FR-016), specs/006-accessory-links/contracts/tauri-commands.md (list_accessories)   # _Amended by_ notes
```

**Structure Decision**: the existing Tauri layout. The sort is the `ORDER BY` of each list's one statement; the menu is a sibling of `GroupByMenu`, shared by both list pages.

## Rebase onto spec 021

Spec 021 (#14, photo filter) changes the same toolbar and both list commands' inputs. It landed first (#294), and this branch is rebased onto it: the toolbar reads search, Group by, Sort by, Filter, Reset all, then List/Tiles (spec Assumptions); `ListFirearmsInput` and `ListAccessoriesInput` carry both `photos` and `sort`, and both pages' browse states both fields; the export's filter carries the search, the disposed choice, the photo choice, the grouping and the sort. Reset all leaves the sort alone (spec FR-010; `CollectionPage.test.tsx`). Nothing in either spec depends on the other.

## Close-out (at pull request time)

- #45 is closed by the pull request's `Closes #45` line; check `closingIssuesReferences` lists it.
- No other issue is settled in part. #243 and #244 (dates that may later be sortable) are queued and unbuilt; nothing to post.

## Complexity Tracking

None.
