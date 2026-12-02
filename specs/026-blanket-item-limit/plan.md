# Implementation Plan: Unscheduled Coverage Limits

**Branch**: `fm/hoplodex-261-blanket-item-limit` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

A policy with unscheduled coverage records a limit per firearm or accessory, how a firearm and its mounted accessories count toward it, and whether unattached accessories are covered. `services::insurance_status` works coverage out from those and the mounts; a new warning, "Limit not recorded", covers a policy from before the upgrade. The form, policy card, record pages, Insurance page and spreadsheet follow, and the app says "unscheduled" wherever it said "blanket".

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18
**Primary Dependencies**: none added
**Storage**: SQLCipher; one new step, `0008_unscheduled_limits` ([data-model.md](data-model.md)), after specs 023's and 027's `0006_review_dates` and `0007_acquisition_type`, which merged first.
**Testing**: Rust integration tests on a real database, Vitest, WebdriverIO E2E
**Target Platform**: Linux, macOS, Windows
**Performance Goals**: constitution IV at 10,000 firearms and 10,000 accessories: search ≤500 ms, actions ≤1 s
**Constraints**: offline

## Constitution Check

- **I. Code quality**: coverage stays in the one service every screen reads; the mount walk reuses `MountGraph`. Pass.
- **II. Testing**: real persistence; placed below. Pass.
- **III. UI consistency**: the existing checkbox, money field, choice cards, disclosure and warning badge. Pass.
- **IV. Performance**: one more scan of `mounts`, only when the coverage needs it ([research.md §1](research.md)); a budget test at 10,000 + 10,000 records. Pass.
- **V. Privacy**: no new data leaves the device; the three values go in the policy table the export dialog already discloses. Pass.
- **Security & data handling**: stored in the encrypted database; validated at the one write path, form and import alike; no log line names a value. Pass.

**Attack surface** (`docs/attack-surface.md`): unchanged ([research.md §5](research.md)).

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `value-insurance.e2e.ts`: add a policy with a limit per record through the form, see a record over it flagged, open the card's line, follow its link | the existing field-error journey covers the form's mechanism | US1-1 to US1-7 → Rust (`insurance_status_test.rs`); US1-9 → Rust and `release_upgrade_test.rs`, Vitest for the screens; US1-8 → Vitest (`PolicyCard.test.tsx`) |
| US2 | the same file: a spare accessory is uninsured, then covered once mounted | none | US2-1 to US2-6 → Rust; US2-7 → Rust and Vitest (`InsurancePolicyForm.test.tsx`) |
| US3 | `export-import.e2e.ts`: the existing policy round trip carries the new columns | none | US3-1 to US3-4 → Rust (`policy_spreadsheet_test.rs`); US3-5 → Rust (`import_template` tests) |

## Project Structure

- `src-tauri/src/db/migrations/0008_unscheduled_limits.sql`, `db/mod.rs`
- `src-tauri/src/models/insurance_policy.rs`, `services/{insurance_status,valuation,spreadsheet,import_template}.rs`, `commands/{insurance,import_export,firearms,accessories}.rs`
- `src/features/insurance/`, `src/features/{firearms,accessories}/*RecordPage.tsx`, `features/browse/`, `components/{Disclosure,InsuranceWarningBadge}.tsx`
- `src-tauri/examples/` (seed and import samples), tests beside each, E2E, `e2e/screenshots/screens.e2e.ts`
- `docs/architecture/`, one-line amendment notes in specs 001, 006, 016 and 024

## Close-out (at pull request time)

- **#261**: closed by the PR (`Closes #261`). No comment.
- No other open issue is settled in part. #16 (storage locations with insurance per location) is not touched.

## Complexity Tracking

No constitution violations.
