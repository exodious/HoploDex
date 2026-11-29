# Quickstart: Unvalued Items

How to check 020 works. The automated checks are merge gates. The manual checks are done best effort before a release.

Run every command from the repository root, inside the dev container (`scripts/dev-container.sh ...`) unless a step names the macOS VM or the Windows VM.

## Automated

| What | Command | Expect |
|---|---|---|
| The backend leaves unset and $0 values out of the warnings and totals, and keeps them apart (020 US2-4, US3-1 to US3-3, FR-004) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^valuation_test::/)'` | all pass |
| The seed still uses every column (CLAUDE.md) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^human_seed_coverage_test::/)'` | all pass |
| The line, the section, $0 and the unchanged bar (020 US1, US2-1 to US2-3, US3-4, FR-001 to FR-003, FR-005, FR-007, FR-009) | `npx vitest run src/features/insurance/InsurancePage.test.tsx src/features/insurance/coverage.test.ts src/features/insurance/PolicyCard.test.tsx src/features/browse/BrowseList.test.tsx` | all pass |
| The journeys in the real app (020 US1, US2), and 001 US3's journey unchanged (020 SC-003) | `npm run build && npm run test:e2e -- --spec e2e/specs/value-insurance.e2e.ts` | all pass |
| The Insurance page and the Accessories page before and after ([contracts/ui-insurance-overview.md](contracts/ui-insurance-overview.md) §4) | `npm run build && npm run screenshots` on `main` and on this branch ([screenshots.md](../../docs/development/screenshots.md)) | after: `09-insurance-*` shows the line under the legend and the "No estimated value" section; `50-accessories-grouped-by-mounted-on-*` shows "Valued at $0" on the Aero Precision Factory sling |

## Manual

### Setup

1. Run `scripts/human-testing.sh --reset` on Linux or macOS. It reseeds "Main collection" and "Shared collection" in `.human-testing/` and launches the app on them.
2. In the chooser, open "Main collection" with the passphrase `human testing passphrase`.

### M1. The line and the section

1. Choose Insurance in the sidebar.
2. Expect, under the coverage bar's legend, a muted line ending "have no estimated value, so these totals leave them out.", naming a count of firearms and of accessories. It has no warning color.
3. Scroll down. Expect a "No estimated value" section after "Not covered", with the same total in its heading as the line's two counts added together, listing the "Walther PPK/S" among others. "Not covered" lists only "Uninsured".
4. Activate the "Walther PPK/S" link. Expect its record to open.
5. Choose Edit, enter `400` in "Estimated replacement value" and save.
6. Choose Insurance. Expect the line's firearm count, and the section's count, to be one lower, and the PPK/S gone from the section.

### M2. $0

1. Choose Accessories, and group by "Mounted on".
2. Expect the "Aero Precision Factory sling" under the "Range carbine" to say "Valued at $0" where others say "No value set".
3. Open it. Expect its Coverage panel to say "Valued at $0, so there's nothing to check coverage against."
4. Choose Insurance. Expect the sling not to be listed under "No estimated value".
