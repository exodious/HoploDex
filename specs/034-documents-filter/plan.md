# Implementation Plan: Documents Filter

**Branch**: `fm/hoplodex-361-docs-filter` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/034-documents-filter/spec.md`

## Summary

The Filter menu on the collection and Accessories pages gets a **Documents** group under Photos (Any / With documents / Without documents), and the Insurance page gets a **Filter** button, with the same group, beside its search box, plus a **Reset all**. Everything 021 hangs on the photo filter follows: the button's count, Reset all, the heading's "N of M" and shown value, the empty-list offer, and Export's "Current results".

- **Backend.** `list_firearms`, `list_accessories` and `list_insurance_policies` take `documents` and test it with an indexed `EXISTS` over the record's own `document_attachments` rows, in the statement each already runs (research.md §1, §2, §5). No new command, column or migration.
- **Frontend.** `documents` joins `Filters`, `NO_FILTERS`, `filtersOn` and `narrows` in `browse/types.ts`, so both list pages and the export follow from the definitions they already use (research.md §4). `FilterMenu` gains the group; `PolicyFilterMenu` (same file) is the Insurance page's one-group menu; `usePolicySearch` takes the choice and asks the server for the matching ids as it does for a search (research.md §5, §6).

## Technical Context

**Language/Version**: Rust (stable, edition per `src-tauri/Cargo.toml`), TypeScript with React 18

**Primary Dependencies**: Tauri 2, rusqlite with SQLCipher, Radix's dropdown menu behind the shared `Menu`. No new dependency.

**Storage**: none new; no schema change, no migration, no import or export column (data-model.md).

**Testing**: `cargo nextest` integration tests on real SQLCipher databases (`list_firearms_test.rs`, `list_accessories_test.rs`, `policy_search_test.rs`, `export_test.rs`, `query_plan_test.rs`), release-only timings in `performance_test.rs`; Vitest for the pages, the menu and the export dialog; WebdriverIO E2E

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: each list within 500 ms at 10,000 records for every documents choice, with and without a search, grouped and not (spec FR-013, SC-002); research.md §7

**Constraints**: no new shared UI primitive; the Enter rule (#44) and the menu's keyboard behavior as 021's; nothing a record holds logged (013 FR-016); no new limit.

**Scale/Scope**: three list commands' inputs, `FilterMenu` and one sibling, three pages, the export dialog's filter

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: no new crate, module, layer or file in production code. The term joins each statement; `DocumentFilter` is an alias of the existing enum; the Insurance menu joins `FilterMenu.tsx`. PASS.
- **II. Testing**: every scenario is placed below; Rust tests run on real databases with real documents added through `document_ops::add_document`. PASS.
- **III. UX Consistency**: the same menu, group, button, Reset all and wording on the three pages; the new Insurance toolbar uses the shared `Button`, `SearchBar` and `Menu`. No form or dialog in CLAUDE.md's list changes except the Export dialog's description text. The open menu, a filtered list on each page and the Insurance toolbar join the screenshot walk. PASS.
- **IV. Performance**: research.md §7: one index probe per row. PASS once the release timings are in.
- **V. User Privacy**: nothing new is stored or logged; the choice is not remembered (spec FR-011). PASS.
- **Security gates**: attack surface below; the per-PR AI review runs before the PR. Persistence: read-only change to three queries; nothing written.

**Attack surface** (`docs/attack-surface.md`): unchanged (research.md §9). An enum field on three existing session-scoped read commands' input.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `photos-documents.e2e.ts` (its database already adds real photos and documents): choose Filter › Documents › Without documents and see only the firearm with none; attach one, go back, see it gone; the filter survives a trip to the Accessories tab | — | US1-1, US1-4 to US1-6 → Rust `list_firearms_test.rs` (each choice, a document deleted, a document only on a mounted accessory, photos and documents together); US1-2 → Vitest `CollectionPage.test.tsx`; US1-3 → the journey |
| US2 | same journey (With documents) | — | US2-1, US2-2 → Rust (several documents, listed once) |
| US3 | same journey: search with the filter on; Reset all returns the full list | — | US3-1 to US3-4 → Rust (search, grouping, disposed); US3-5 to US3-7 → Vitest (`CollectionPage.test.tsx`, `FilterMenu.test.tsx`: Reset all, the search's own clear, the empty state, the state kept in `BrowseState`); US3-8 → Rust `export_test.rs` (the filtered scope follows `documents`) and Vitest `ExportDialog.test.tsx` (offered, description) |
| US4 | same journey: the heading reads "1 of 2 firearms · …" with the filter on | — | US4-1 to US4-3 → Rust (`shownValue` follows the filtered list) and Vitest (`CollectionPage.test.tsx`: heading text, banner unchanged) |
| US5 | `photos-documents.e2e.ts`: an accessory with a document and one without; on the Accessories page choose With documents, "1 of 2 accessories", Reset all | — | US5-1, US5-2 → Rust `list_accessories_test.rs`; US5-3 → Vitest (each page's state is its own) |
| US6 | `photos-documents.e2e.ts`: a policy with a document and one without (the journey's database holds policies); on the Insurance page choose Without documents, "Policies 1 of 2", Reset all | — | US6-1, US6-2 → Rust `policy_search_test.rs` (filter alone, with a query) and Vitest `InsurancePage.test.tsx`; US6-3 to US6-5, US6-7 → Vitest (empty state, Reset all, overview unchanged, state in `AppShell`); US6-6 → Rust (a deleted last document) |

The menus' keyboard path (spec FR-006, FR-014, SC-004) is the shared `Menu`'s, covered by `Menu.test.tsx`; `FilterMenu.test.tsx` checks both buttons' accessible names and that the Documents items choose by keyboard. `query_plan_test.rs` gains the three document-index rows (research.md §8). The screenshot walk adds the open Filter menu with Documents, a documents-filtered list on each of the three pages (`e2e/screenshots/screens.e2e.ts`).

## Project Structure

### Documentation (this feature)

```text
specs/034-documents-filter/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── checklists/requirements.md
├── contracts/
│   ├── tauri-commands.md   # documents on three inputs
│   └── ui-filters.md       # the Documents group, Insurance toolbar, headings, export text
└── tasks.md
```

### Source Code (repository root)

```text
src-tauri/
├── src/commands/firearms.rs      # DocumentFilter alias; ListFirearmsInput.documents; the term
├── src/commands/accessories.rs   # ListAccessoriesInput.documents; the term
├── src/commands/insurance.rs     # list_insurance_policies.documents; ops::list_policy_views_with
└── tests/
    ├── list_firearms_test.rs     # 034 US1 to US4
    ├── list_accessories_test.rs  # 034 US5
    ├── policy_search_test.rs     # 034 US6
    ├── export_test.rs            # 034 US3-8
    ├── query_plan_test.rs        # the document index rows
    └── performance_test.rs       # the documents rows at 10,000
src/features/browse/
├── types.ts                      # DocumentFilter, Filters.documents, NO_FILTERS, filtersOn, narrows, ListFirearmsInput, BrowseState
├── FilterMenu.tsx                # the Documents group; PolicyFilterMenu
├── FilterMenu.test.tsx
├── CollectionPage.tsx            # documents into the request, deps and filters
└── CollectionPage.test.tsx
src/features/accessories/
├── AccessoriesPage.tsx           # as the collection page
├── AccessoriesPage.test.tsx
└── types.ts                      # ListAccessoriesInput.documents
src/features/insurance/
├── InsurancePage.tsx             # toolbar, usePolicySearch, heading, empty states
├── InsurancePage.test.tsx
└── insuranceService.ts           # listInsurancePolicies(scope, query, documents)
src/features/app/AppShell.tsx     # initial browse states; policyDocuments
src/features/import-export/       # ExportDialog.tsx (+ test): the filter and its description
e2e/support/ui.ts                 # filter(choice) already takes any item's label
e2e/specs/photos-documents.e2e.ts # 034 US1 to US6 journeys
e2e/screenshots/screens.e2e.ts    # the Documents group and filtered lists
docs/architecture/frontend.md     # PolicyFilterMenu beside FilterMenu
specs/021-photo-filter/spec.md (FR-001)   # _Amended by_ note
```

**Structure Decision**: the existing Tauri layout. The filter is a term in each list's statement; the menu is 021's, with one group added and a one-group sibling for the Insurance page.

## Close-out (at pull request time)

- #361 is closed by the pull request's `Closes #361` line; check `closingIssuesReferences` lists it. Swap its `needs spec` label for `has spec` when the spec is final.
- No other issue needs a comment: #14 is the closed photo filter, and #118 (policy documents) is not changed by this. Check each state before commenting if that changes.

## Complexity Tracking

None.
