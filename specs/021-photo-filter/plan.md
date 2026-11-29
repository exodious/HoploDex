# Implementation Plan: Photo Filter

**Branch**: `fm/hoplodex-014-photo-filter` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/021-photo-filter/spec.md`

## Summary

Both list pages get one **Filter** menu, which takes in the "Show disposed" checkbox ("Disposed firearms: Hide / Show") and adds "Photos: Any / With photos / Without photos". A **Reset all** button beside it clears the search and the filters. On the collection page the heading follows a narrowed list ("4 of 9 firearms · $6,700 of $16,735 estimated replacement value"); on the Accessories page only its count does.

- **Backend.** `list_firearms` and `list_accessories` take `photos` and test it with an indexed `EXISTS` over the record's own photos, in the statement they already run (research.md §1, §2). `list_firearms` also returns `shownValue`: the shown active firearms plus the active records mounted on them, each counted once (research.md §3). The export's "Current results" follows through the `ListFirearmsInput` it already passes.
- **Frontend.** A shared `FilterMenu` and `ResetAllButton` in `features/browse/`, built from the shared `Menu` parts as `GroupByMenu` is (research.md §4, §5); `photos` joins both pages' browse state; the headings and the export's description read the new state (research.md §6, §7).

## Technical Context

**Language/Version**: Rust (stable, edition per `src-tauri/Cargo.toml`), TypeScript with React 18

**Primary Dependencies**: Tauri 2, rusqlite with SQLCipher, Radix's dropdown menu behind the shared `Menu`. No new dependency.

**Storage**: none new; no schema change, no migration, no seed or import change (data-model.md).

**Testing**: `cargo nextest` integration tests on real SQLCipher databases (`list_firearms_test.rs`, `list_accessories_test.rs`, `export_test.rs`), release-only timings in `performance_test.rs`; Vitest for the pages, the menu and the export dialog; WebdriverIO E2E

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: each list within 500 ms at 10,000 records for every photo choice, with and without a search, grouped and not (spec SC-002); timings in research.md §8

**Constraints**: no new shared UI primitive; the Enter rule (#44) and the menu's keyboard behaviour as `GroupByMenu`'s; nothing a record holds logged (013 FR-016)

**Scale/Scope**: two list commands, one shared menu component, two pages, the export dialog's filter

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: no new crate, module or layer. The photo term joins each list statement; `shown_value` sits beside `list_firearms` in `commands/firearms.rs`; the menu joins `GroupByMenu` in `features/browse/`. PASS.
- **II. Testing**: every scenario is placed below; Rust tests run on real databases with real photos added through `photo_ops::add_photo`. PASS.
- **III. UX Consistency**: one Filter menu on both list pages, built from the shared `Menu`, `MenuRadioGroup` and `MenuRadioItem`; the button uses `GroupByMenu`'s prompt and value styles; Reset all is the shared `Button`. No form or dialog in CLAUDE.md's list changes except the Export dialog's description text. The open menu and a filtered list join the screenshot walk. PASS.
- **IV. Performance**: research.md §8. The new term is one index probe per row; `shownValue` reuses the mount graph `list_firearms` loads and adds one query of accessory values. PASS once the release timings are in.
- **V. User Privacy**: nothing new is stored or logged; the filter is not remembered (spec FR-008). PASS.
- **Security gates**: attack surface below; the per-PR AI review runs before the PR. Persistence: read-only change to two queries; nothing written.

**Attack surface** (`docs/attack-surface.md`): unchanged. An enum field on two existing session-scoped read commands' input and a number on one's output; no command, path, capability or **Accepted** risk changes (research.md §9).

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `photos-documents.e2e.ts` (its database already adds real photos), one `describe` per story sharing its records: add two firearms, one with a photo; choose Filter › Without photos and see only the one without; open it, add a photo, go back and see it gone; the filter survives a trip to the Accessories tab | — | US1-1, US1-4, US1-5 → Rust `list_firearms_test.rs` (each choice, a photo deleted, a photo only on a mounted accessory); US1-2 → Vitest `CollectionPage.test.tsx` (tiles get the same groups); US1-3 → covered by the journey |
| US2 | Same journey (With photos) | — | US2-1, US2-2 → Rust (several photos, listed once) |
| US3 | Same journey: search with the filter on, then Reset all brings back the full list with the search empty | `record-firearm.e2e.ts`'s disposed check moves to Filter › Disposed firearms: Show (its existing journey) | US3-1 to US3-4 → Rust (search, grouping, disposed); US3-5 to US3-8 → Vitest (`CollectionPage.test.tsx`, `FilterMenu.test.tsx`: Reset all, the search's own clear, the empty state, the state kept in `BrowseState`); US3-9 → Rust `export_test.rs` (the filtered scope follows `photos`) and Vitest `ExportDialog.test.tsx` (offered, description) |
| US4 | Same journey: the heading reads "1 of 2 firearms · …" with the filter on and as before after Reset all | — | US4-1 to US4-6 → Rust (`shownValue`: mounted accessories once, a firearm on a shown firearm once, disposed records add nothing) and Vitest (`CollectionPage.test.tsx`: the heading's text in each state, the banner unchanged) |
| US5 | `photos-documents.e2e.ts`: add an accessory with a photo and one without; on the Accessories page choose Without photos and see only the one without, the heading "1 of 2 accessories"; Reset all | `accessories-dispose.e2e.ts`'s disposed check moves to the Filter menu | US5-1, US5-2 → Rust `list_accessories_test.rs`; US5-3 → Vitest (each page's state is its own) |

The keyboard path of the menu (FR-006, SC-004) is the shared `Menu`'s, already covered by `Menu.test.tsx`; `FilterMenu.test.tsx` checks the button's accessible name and that the menu's radio items choose by keyboard. The screenshot walk adds the open Filter menu and a filtered list on both pages (`e2e/screenshots/screens.e2e.ts`).

## Project Structure

### Documentation (this feature)

```text
specs/021-photo-filter/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md   # photos on both list inputs; shownValue
│   └── ui-filters.md       # the toolbar, Filter menu, Reset all, headings, export text
└── tasks.md
```

### Source Code (repository root)

```text
src-tauri/
├── src/commands/firearms.rs      # PhotoFilter; ListFirearmsInput.photos; the photo term; shown_value; ListFirearmsOutput.shown_value
├── src/commands/accessories.rs   # ListAccessoriesInput.photos; the photo term
└── tests/
    ├── list_firearms_test.rs     # 021 US1 to US4
    ├── list_accessories_test.rs  # 021 US5
    ├── export_test.rs            # 021 US3-9
    └── performance_test.rs       # the photo rows at 10,000
src/features/browse/
├── FilterMenu.tsx                # FilterMenu, ResetAllButton (new)
├── FilterMenu.test.tsx           # new
├── CollectionPage.tsx            # toolbar, heading, empty state
├── CollectionPage.test.tsx
├── collection.css                # nothing new expected; the menu reuses hd-groupby
└── types.ts                      # PhotoFilter, BrowseState.photos, ListFirearmsInput.photos, ListFirearmsOutput.shownValue
src/features/accessories/
├── AccessoriesPage.tsx           # toolbar, heading, empty state, AccessoryBrowseState.photos
├── AccessoriesPage.test.tsx
└── types.ts                      # ListAccessoriesInput.photos
src/features/app/AppShell.tsx     # initial browse states
src/features/import-export/
├── ExportDialog.tsx              # exportFilter's photos and description
└── ExportDialog.test.tsx
e2e/support/ui.ts                 # filter(choice)
e2e/specs/photos-documents.e2e.ts # 021 US1 to US5 journeys
e2e/specs/record-firearm.e2e.ts, e2e/specs/accessories-dispose.e2e.ts   # Show disposed → the Filter menu
e2e/screenshots/screens.e2e.ts    # the Filter menu and a filtered list
docs/architecture/frontend.md     # FilterMenu in features/browse
specs/001-firearms-inventory/spec.md (FR-015, FR-025), specs/001-firearms-inventory/contracts/tauri-commands.md (list_firearms, export),
specs/006-accessory-links/spec.md (FR-016), specs/006-accessory-links/contracts/tauri-commands.md (list_accessories)   # _Amended by_ notes
```

**Structure Decision**: the existing Tauri layout. The filter is a term in each list's one statement; the menu is a sibling of `GroupByMenu`, shared by both list pages.

## Close-out (at pull request time)

- #14 is closed by the pull request's `Closes #14` line; check `closingIssuesReferences` lists it.
- #15 (photo gallery): if still open, comment that the photo filter exists ("Filter › Photos: With photos" on both list pages, and the record's own photos only), answering its open question on how the gallery relates to it: a gallery can start from "With photos". Check its state first.
- #45 (sort the collection): if still open, comment that the toolbar now reads search, Group by, Filter, Reset all, then List/Tiles, that a Sort control can sit beside Group by, and that whether Reset all resets a sort is for its spec to settle. Check its state first.

## Complexity Tracking

None.
