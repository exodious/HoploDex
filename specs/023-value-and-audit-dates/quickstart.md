# Quickstart: Value and Verification Dates

How to check 023 works. The automated checks are merge gates; the manual checks are done best effort before a release.

Run every command from the repository root, inside the dev container (`scripts/dev-container.sh ...`), unless a step names the macOS VM or the Windows VM.

## Automated

| What | Command | Expect |
|---|---|---|
| The dates' rules on save, Still current, Mark verified with what is mounted, Undo, the periods and the cutoffs (023 US1, US3, US4, FR-001 to FR-010, FR-013) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^review_dates_test::/)'` | all pass |
| The list summaries' dates and flags, and, after 021 and 022, the filters and the sort (023 US2, US4, FR-014 to FR-016) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^(list_firearms_test\|list_accessories_test\|collection_sort_test)::/)'` | all pass |
| Import and export of the two columns (023 US6, FR-020, FR-021) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^(export_test\|import_export_test\|import_template_test)::/)'` | all pass |
| The upgrade of the stored 0.1.0 and 0.1.1 databases (023 FR-019, SC-005) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf --test release_upgrade_test` | all pass |
| The budgets at 10,000 records (023 FR-022, SC-003) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --release --features test-kdf -E 'test(/^performance_test::/)'` | all pass |
| The seed uses every new column and a non-default period (CLAUDE.md) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^human_seed_coverage_test::/)'` | all pass |
| The record page, the forms, the selection bar, the settings and the Insurance line | `npx vitest run src/features/firearms src/features/accessories src/features/browse src/features/databases src/features/insurance` | all pass |
| The journeys in the real app | `npm run build && npm run test:e2e -- --spec e2e/specs/value-insurance.e2e.ts --spec e2e/specs/browse-search.e2e.ts --spec e2e/specs/accessories-browse.e2e.ts --spec e2e/specs/export-import.e2e.ts` | all pass |
| The screens before and after ([contracts/ui-review-dates.md](contracts/ui-review-dates.md)) | `npm run build && npm run screenshots` on `main` and on this branch ([screenshots.md](../../docs/development/screenshots.md)), on Linux, the macOS VM and the Windows VM | the record page's title block shows "Updated …" under Replacement value and a Last verified cell, each lined up with its row; the collection shows the selection bar; Database settings shows Reviews; Insurance shows the new line |

## Manual

### Setup

1. Run `scripts/human-testing.sh --reset` on Linux or macOS. It reseeds "Main collection" and "Shared collection" in `.human-testing/` and launches the app on them.
2. In the chooser, open "Main collection" with the passphrase `human testing passphrase`.

### M1. A value's date

1. Open the "Benelli M4 Super 90" from the collection.
2. Expect under "Replacement value" a line "Updated <date>", and under it "Still current", in line with the title block's other values.
3. Choose "Still current". Expect a message, and the line to read today's date.
4. Choose Edit. Change "Estimated replacement value" to `2100`. Expect "Value updated" to change to today's date.
5. Change "Value updated" to `2026-03-01` and choose Save changes. Expect the record's line to read "Updated Mar 1, 2026".

### M2. Marking items verified

1. Choose Collection. Tick the checkboxes of the "Benelli M4 Super 90" and the "Aero Precision M4E1 carbine".
2. Expect a bar above the list reading "2 selected", with Mark verified, Select all and Clear selection.
3. Choose Mark verified, and confirm it in the dialog. Expect the bar to read "Marked 2 verified, with … records mounted on them." and to offer Undo.
4. Open the "Aero Precision M4E1 carbine". Expect its Last verified cell to read today's date, and each record in its Mounted list, opened in turn, to read today's date too.
5. Go back to Collection, tick the "Benelli M4 Super 90", choose Mark verified and confirm, then choose Undo. Open it. Expect Last verified to read what it read before step 5.

### M3. The periods and the Insurance line

1. Choose Insurance. Expect, under the "no estimated value" line, a muted line ending "have values not updated in over a year, so these totals may be out of date."
2. Choose Database → Database settings. Expect a Reviews section with both periods at "1 year".
3. Set "A value is out of date after" to "5 years" and choose Save.
4. Choose Insurance. Expect the line to read "… in over 5 years …" with a smaller count, or to be gone.
5. Lock the database, open "Main collection" again with `human testing passphrase`, and open Database settings. Expect "5 years" still chosen.
6. Open "Shared collection" with `human testing passphrase` and Database settings. Expect its own periods, not Main collection's.

_Amended 2026-12-14 (#423): the labels are now "Value out of date after" and "Check due after"._

### M4. The Filter and Sort entries (after 021 and 022)

1. Choose Collection, then Filter → Last verified: Over a year ago. Expect each listed firearm to show "Never verified" or "Verified <date over a year ago>" under its serial number.
2. Choose Sort by → Last verified. Expect "Never verified" firearms first, then the oldest dates.
3. Choose Reset all. Expect the full list and the Filter button reading "None".
