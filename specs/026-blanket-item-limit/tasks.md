# Tasks: Unscheduled Coverage Limits

## Phase 1: Storage and rules (blocks every story)

- [ ] T001 Add step `0006_unscheduled_limits.sql` and list it in `db/mod.rs`; declare its row change in `tests/release_upgrade_test.rs` (FR-017)
- [ ] T002 The three fields in `models/insurance_policy.rs` with their validation, and in create/update (`commands/insurance.rs`); tests in `tests/insurance_policy_test.rs` (FR-001, FR-002)

## Phase 2: US1 and US2, coverage (P1, P2)

- [ ] T003 [US1] [US2] Failing tests in `tests/insurance_status_test.rs`: US1-1 to US1-7 and US1-9, US2-1 to US2-6, the edge cases, not recorded
- [ ] T004 [US1] [US2] Coverage in `services/insurance_status.rs` and `services/valuation.rs`; `limit_not_recorded` (FR-003 to FR-008, FR-018)
- [ ] T005 [US1] [US2] Budget at 10,000 firearms and 10,000 accessories with Together and exclusion (SC-003)
- [ ] T006 [US2] The policy form's section, with Vitest (FR-013, FR-014)
- [ ] T007 [US1] The policy card, with the disclosure, and its Vitest (FR-010, FR-011)
- [ ] T008 [US1] [US2] Record coverage text, coverage dialog, badges, Insurance overview and "Not covered", collection banner, with Vitest (FR-009, FR-012, FR-015, FR-018)

## Phase 3: US3, spreadsheet (P3)

- [ ] T009 [US3] Failing tests in `tests/policy_spreadsheet_test.rs` and the template's
- [ ] T010 [US3] Columns in `services/spreadsheet.rs`, parsing and export in `commands/import_export.rs`, notes in `services/import_template.rs` (FR-016)

## Phase 4: Wording and the rest

- [ ] T011 Say "unscheduled" wherever text is shown, backend messages included; list each changed string for the PR (FR-019)
- [ ] T012 Seed and import samples use the new columns; showcase collection (`examples/`)
- [ ] T013 E2E journeys (plan.md "Test Levels"), and the screenshot walk for the form, the open disclosure
- [ ] T014 `docs/architecture/`; amendment notes in specs 001, 006, 016, 024

## Phase 5: Verification and close-out

- [ ] T015 Lint, tests, dependency audit and E2E in the Linux dev container; the macOS and Windows VMs
- [ ] T016 Before/after screenshots on an evidence branch
- [ ] T017 Close-out per plan.md (nothing to comment on)
