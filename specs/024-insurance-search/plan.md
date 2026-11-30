# Implementation Plan: Search the Insurance Page

**Branch**: `fm/hoplodex-290-insurance-search` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/024-insurance-search/spec.md`

## Summary

The Insurance page gets the shared search box under its "Policies" heading. A search filters the policy cards, the heading reads "2 of 5", and a results line says how many match. Everything else on the page stays.

- **Backend.** A new upgrade step adds `insurance_policies_fts`, a trigram index over the seven text fields, built as the firearm and accessory indexes are, and fills it from the policies already there (research.md §1). `list_insurance_policies` takes an optional `query` and returns the policies that match by a field or by one of their documents' names, which `document_names_fts` already holds (research.md §2). The quoting and `LIKE` escaping, now used three times, move to one `SearchTerms` helper (research.md §3). A policy delete now always merges the indexes and vacuums, so no word of it stays (research.md §4).
- **Frontend.** `InsurancePage` uses `SearchBar`, `useDebounced` and `useSearchShortcut` as the other two pages do; the query lives in `AppShell` beside their browse states (research.md §5).

## Technical Context

**Language/Version**: Rust (stable, edition per `src-tauri/Cargo.toml`), TypeScript with React 18

**Primary Dependencies**: Tauri 2, rusqlite with SQLCipher (FTS5, trigram). No new dependency.

**Storage**: one new upgrade step, `0005_policy_search`: a full-text index and its three triggers, and the policy documents' index widened to hold their names. No table or column changes (data-model.md).

**Testing**: `cargo nextest` integration tests on real SQLCipher databases (a new `policy_search_test.rs`; `release_upgrade_test.rs`, `deletion_wipe_test.rs`; a release-only timing in `performance_test.rs`); Vitest for the page and the shell; WebdriverIO E2E

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: results within 500 ms with 100 policies of 50 documents each at 10,000 firearms and 10,000 accessories (spec FR-010, SC-002)

**Constraints**: no new UI component; the search text is only ever a bound parameter; nothing searched for or found is logged (013 FR-016)

**Scale/Scope**: one migration, one command input, one page

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: the term quoting and escaping is factored out on its third use (`commands/search_terms.rs`). No new layer or crate. PASS.
- **II. Testing**: every scenario is placed below; Rust tests run on real databases; the upgrade step is covered by `release_upgrade_test.rs`. PASS.
- **III. UX Consistency**: the same search box, shortcuts, debounce, results line and empty note as the other two pages. The box sits under the section heading it filters, as the owner chose from mockups. PASS.
- **IV. Performance**: research.md §6. PASS once the release timing is in.
- **V. User Privacy**: the index is inside the encrypted database; a deleted policy's words leave the file (spec FR-012); nothing is logged. PASS.
- **Security and data handling (persistence)**: the index holds only text already in the same encrypted file, is kept in step by triggers in the same transaction as each write, and is merged on delete. The upgrade runs under 009's rules (backup first, all or nothing).

**Attack surface** (`docs/attack-surface.md`): no new surface. One optional string on an existing session-scoped read command, bound as a parameter and quoted as one FTS5 phrase, as the two list searches' queries are. The deleted-record question there is brought up to date: it names the new index, and a policy delete now always reclaims.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `value-insurance.e2e.ts` (its setup makes policies), `describe("024 US1 - Find a policy by its details")`: press "/", type part of a policy number, see one card, "1 of N" and the coverage totals unchanged; search nonsense and see the note; clear with Escape | — | US1-1, US1-2, US1-5 → Rust `policy_search_test.rs` (each of the seven fields, case and accents, one and two characters, special characters, dates and limit not matched, a scheduled firearm's words not matched); US1-3, US1-4 → Vitest `InsurancePage.test.tsx` |
| US2 | Same file, `describe("024 US2 - Find a policy by a document's name")`: attach a document on a policy's page through the app, search its name and see the policy; delete it and see it gone | — | US2-1 to US2-5 → Rust (a document added, renamed in place, deleted; a policy edited, deleted; a firearm's document not matching; the collection and accessory searches not finding a policy's document); US2-2, US2-3 → Vitest (the page refetches when the collection's revision changes) |
| US3 | Same file, `describe("024 US3 - The search behaves like the other two")`: with a search on, open the policy and go back, and the search is still on | — | US3-1, US3-2, US3-4 → Vitest `InsurancePage.test.tsx`; US3-3's reset at a new open → Vitest `AppShell.test.tsx` |

FR-011 → `release_upgrade_test.rs` (the step's declared change, the index's integrity check, a stored release's policy found by name after upgrading). FR-012 → `deletion_wipe_test.rs`. FR-010 → `performance_test.rs`. The screenshot walk adds the Insurance page with a search on (`e2e/screenshots/screens.e2e.ts`).

## Project Structure

### Documentation (this feature)

```text
specs/024-insurance-search/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md
│   └── ui-insurance-search.md
└── tasks.md
```

### Source Code (repository root)

```text
src-tauri/
├── src/db/migrations/0005_policy_search.sql   # new step
├── src/db/mod.rs                              # MIGRATIONS; reclaim_deleted_record's indexes
├── src/commands/search_terms.rs               # SearchTerms (new)
├── src/commands/firearms.rs, accessories.rs   # use SearchTerms
├── src/commands/insurance.rs                  # list_policy_views takes a query; delete always reclaims
└── tests/                                     # policy_search_test.rs (new), release_upgrade_test.rs,
                                               # deletion_wipe_test.rs, performance_test.rs,
                                               # backup_due_tracking_test.rs, human_seed_coverage_test.rs
src/features/insurance/InsurancePage.tsx (+ test), insuranceService.ts (+ test)
src/features/app/AppShell.tsx (+ test)
e2e/specs/value-insurance.e2e.ts, e2e/screenshots/screens.e2e.ts
docs/architecture/database.md, docs/attack-surface.md
```

**Structure Decision**: the existing Tauri layout.

## Spec 023 and the step's number

Spec 023 (#243, #244) is on an open branch and may add its own step. If it lands first with a `0005`, this branch is rebased and its step renumbered: the file, `MIGRATIONS` and `release_upgrade_test.rs`'s entry.

## Close-out (at pull request time)

- #290 is closed by the pull request's `Closes #290` line; check `closingIssuesReferences` lists it.
- No other issue is settled in part. #291 (export documents) is unaffected; nothing to post.

## Complexity Tracking

None.
