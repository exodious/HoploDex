# Implementation Plan: Niter Colors

**Branch**: `fm/hoplodex-niter-colors` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/039-niter-colors/spec.md`

## Summary

The desktop app takes the Niter palette on whole surfaces (a blue top bar with a bronze line, a blue-tinted page, blue headings, table header and primary button, in light and dark), a coverage summary replaces the Collection page's attention banner, and a date line past its period is highlighted while a list is sorted or filtered by that date.

- **Tokens and CSS.** `tokens.css` gets the Niter values in its three blocks and ten new tokens (research.md §1); the top bar, titles, table header, primary button and the record's plate use them in `AppShell.css`, `components.css`, `collection.css` and `record.css`; `slideshow.css` repeats the dark values. The flatpak metainfo's branding colors follow `--vellum` (`metainfo.test.ts`).
- **Summary.** `CoverageSummary.tsx` replaces `AttentionBanner` in `CollectionPage.tsx` (research.md §3).
- **Highlight.** `verification_due` joins `value_overdue` in both list summaries (`review_dates.rs`, `commands/firearms.rs`, `commands/accessories.rs`); `ReviewLines.tsx` marks a line, `Icon` gains `clock` (research.md §4).
- **Docs.** `_Amended by_` notes on 020, 021, 022, 023, 026 and 034's contract; `docs/architecture` and `docs/attack-surface.md` checked.

## Technical Context

**Language/Version**: TypeScript/React 18 and CSS; a Rust field in the backend

**Primary Dependencies**: none new

**Storage**: none; no migration (data-model.md)

**Testing**: Vitest (`tokens.test.ts`, `CoverageSummary.test.tsx`, `CollectionPage.test.tsx`), `cargo nextest` (`review_dates_test.rs`, the unit test in `review_dates.rs`), the screenshot walk

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: no change: `verification_due` is a string comparison per summary row; the summary is one pass over summaries already in memory (research.md §3; 023 FR-022's budget holds, SC-004).

**Constraints**: WCAG AA measured (spec FR-012 to FR-014); color never the only signal (FR-008); no new limit, setting or threshold.

## Constitution Check

- **I. Code Quality**: tokens stay the one source; the new component and field sit beside what they extend. PASS.
- **II. Testing**: each scenario is placed below; the contrast claims are tests. PASS.
- **III. UX Consistency**: the palette is applied to the shared components, not to one screen; the primary button, table header and bar are the same everywhere. Forms, dialogs and fields stay neutral. PASS.
- **IV. Performance**: no query added; one comparison per summary. PASS.
- **V. User Privacy**: no data leaves the app and nothing new is logged. PASS.
- **Security gates**: the attack surface is unchanged (a boolean in two existing outputs); the per-PR AI review runs before the PR.

**Attack surface** (`docs/attack-surface.md`): unchanged.

## Test Levels

| Story | E2E journey | Tested lower |
|-------|-------------|--------------|
| US1 | the screenshot walk, every screen in light and dark (FR-015) | `tokens.test.ts` (FR-001, FR-012 to FR-014: the pairs, the identical blocks); `metainfo.test.ts` (branding follows `--vellum`) |
| US2 | the walk's collection shots and Insurance shot | `CoverageSummary.test.tsx` (US2-1 to US2-3, US2-5: accessories counted, shapes and words, notices, nothing without value); `CollectionPage.test.tsx` (US2-4: unchanged by a filter; policy notices from 001 FR-028) |
| US3 | the walk's sorted-by-Last-verified shot | `review_dates_test.rs` and the unit test (FR-006); `CollectionPage.test.tsx` (US3-1 to US3-3: rows and tiles, by sort and by filter, no mark otherwise) |

_Amended 2026-12-19: US2 and US3 each have an E2E journey of their own now (`value-insurance.e2e.ts`, `browse-search.e2e.ts`). US1 is a look, checked by the screenshot walk and the token tests, so it has no journey: an exception to the journey per story, approved by the maintainer._

No screen is added. The walk gains the list sorted by Last verified (shot 140).

## Project Structure

```text
specs/039-niter-colors/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  tasks.md
├── checklists/requirements.md
└── contracts/tauri-commands.md
src/styles/tokens.css, tokens.test.ts
src/features/app/AppShell.css, src/components/components.css, Icon.tsx
src/features/browse/{CoverageSummary.tsx,ReviewLines.tsx,CollectionPage.tsx,collection.css,types.ts}
src/features/accessories/types.ts, src/features/firearms/record.css, src/features/slideshow/slideshow.css
src-tauri/core/src/{services/review_dates.rs,commands/firearms.rs,commands/accessories.rs}
src-tauri/tests/review_dates_test.rs
flatpak/io.github.exodious.HoploDex.metainfo.xml
e2e/screenshots/screens.e2e.ts
```

**Structure Decision**: the existing layout.

## Close-out (at pull request time)

No GitHub issue is open for this work. Nothing to post.

## Complexity Tracking

None.
