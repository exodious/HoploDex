---

description: "Task list for feature 024, Search the Insurance Page"
---

# Tasks: Search the Insurance Page

**Input**: Design documents from `specs/024-insurance-search/`

**Tests**: required (constitution II); written first, each at the level plan.md's Test Levels gives it.

In this file, bare IDs (FR-001, US1, T001) mean this feature's. In code, comments and test names, cite them as `024 FR-001`, `024 US1-2`, `024 research.md §3`.

## Phase 1: Foundational (the index and the query)

- [X] T001 [P] Create `src-tauri/tests/policy_search_test.rs` (declared in `src-tauri/tests/integration.rs`), on real databases through `insurance_ops::list_policy_views` with a query: each of the seven fields matches (US1-1, FR-002, SC-001); case and accents, one and two characters, quotes, `%`, `_`, `\` and `*` as text, spaces only lists all (US1-2, FR-003); dates and the blanket limit don't match (FR-002); a scheduled firearm's words and its document's name don't match (US1-5, US2-5, FR-004); order by name (FR-007)
- [X] T002 [P] Add `0005_policy_search`'s entry to `declared_change` in `src-tauri/tests/release_upgrade_test.rs` (only the index's shadow tables are new), and after the upgrade check the index passes `integrity-check` and finds each stored policy by its name (FR-011)
- [X] T003 Create `src-tauri/src/db/migrations/0005_policy_search.sql` (data-model.md) and add it to `MIGRATIONS` in `src-tauri/src/db/mod.rs`; treat `insurance_policies_fts*` as the other indexes in `src-tauri/tests/backup_due_tracking_test.rs` and `human_seed_coverage_test.rs`
- [X] T004 Create `src-tauri/src/commands/search_terms.rs` (`SearchTerms`, research.md §3) and use it in `commands/firearms.rs` and `commands/accessories.rs`
- [X] T005 In `src-tauri/src/commands/insurance.rs`, give `list_policy_views` and the `list_insurance_policies` command an optional query (contracts/tauri-commands.md, research.md §2); update its callers in `src-tauri/tests`; add no log line, so neither the search text nor a match reaches the log (FR-013)

## Phase 2: US1 - Find a policy by its details (P1) 🎯 MVP

- [X] T006 [P] [US1] In `src/features/insurance/InsurancePage.test.tsx`: no box without policies; a search asks the backend with the typed text, lists only the matches, reads "1 of 2", says "1 policy matches" with "Clear search", leaves the totals and the other sections; no match shows the note; a failed fetch shows the banner (US1-3, US1-4, FR-001, FR-006, FR-007, SC-004)
- [X] T007 [US1] `listInsurancePolicies(scope, query?)` in `src/features/insurance/insuranceService.ts` (+ its test)
- [X] T008 [US1] The box, the fetch, the count, the results line and the note in `src/features/insurance/InsurancePage.tsx`, with the query held in `src/features/app/AppShell.tsx` (contracts/ui-insurance-search.md, research.md §5)

## Phase 3: US2 - Find a policy by a document's name (P1)

- [X] T009 [P] [US2] In `src-tauri/tests/policy_search_test.rs`: a document's name matches, also in other case and with two characters; added, renamed in place and deleted documents and edited and deleted policies are followed (US2-1 to US2-4, FR-005, FR-008, SC-003); a policy's document or details make no firearm or accessory match (US2-5, FR-004)
- [X] T010 [P] [US2] In `src-tauri/tests/deletion_wipe_test.rs`: after deleting a policy with no documents, none of its words or their trigram pieces are left in the file (FR-012); it fails until T011
- [X] T011 [US2] `delete_policy` always reclaims, and `reclaim_deleted_record` merges `insurance_policies_fts` too (research.md §4)
- [X] T012 [US2] In `InsurancePage.test.tsx`: a new collection `revision` fetches the matches again (US2-2, US2-3)

## Phase 4: US3 - The search behaves like the other two (P2)

- [X] T013 [US3] In `InsurancePage.test.tsx`: "/" focuses the box; Escape, the clear button and "Clear search" empty it; coming back with a search on never lists every card (US3-1, US3-2, US3-4, FR-009)
- [X] T014 [P] [US3] In `src/features/app/AppShell.test.tsx`: the search is kept across pages, and a new open starts empty (US3-3)

## Phase 5: Polish & cross-cutting

- [X] T015 [P] A release-only timing in `src-tauri/tests/performance_test.rs`: 100 policies of 50 documents each at 10,000 firearms and 10,000 accessories, a long and a short search, each within 500 ms (FR-010, SC-002)
- [X] T016 E2E journeys in `e2e/specs/value-insurance.e2e.ts`, one `describe` per story (plan.md Test Levels)
- [X] T017 Add the Insurance page with a search on to `e2e/screenshots/screens.e2e.ts`
- [X] T018 [P] `docs/architecture/database.md` and `docs/attack-surface.md` (the deleted-record question); `_Amended by spec 024_` notes beside 001's `list_insurance_policies` contract, 019 FR-009 and research.md §4
- [X] T019 On Linux, in the dev container: lint, tests, release timings, dependency and license audit, E2E, screenshots
- [X] T020 On macOS (the VM), run the tests and E2E
- [X] T021 On Windows (the VM), run the tests and E2E

## Dependencies

T001, T002 before T003 to T005; Phase 1 before the stories; US2 and US3 build on US1's page. Phase 5 last. MVP: Phases 1 and 2.
