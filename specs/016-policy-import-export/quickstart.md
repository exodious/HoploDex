# Quickstart: Validate Insurance Policies Through the Spreadsheet

This guide proves the feature works end to end. It maps each user story's independent test in [spec.md](spec.md) to the tests that cover it. Names refer to [data-model.md](data-model.md) and [contracts/](contracts). Nothing here opens the real databases: every test, E2E run and screenshot uses throwaway locations (`docs/development/test-isolation.md`).

## Prerequisites

- The development container (`scripts/dev-container.sh`; `DEVELOPMENT.md`).
- No migration: an existing development database works as it is.

## Automated test commands

Through the container wrapper (CLAUDE.md):

```bash
scripts/dev-container.sh cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf
scripts/dev-container.sh npm test
scripts/dev-container.sh bash -c 'cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings \
  && cargo fmt --manifest-path src-tauri/Cargo.toml --check && npm run lint && npm run format:check'
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts'
scripts/dev-container.sh bash -c 'npm run build && npm run screenshots'
```

One file at a time while working:

```bash
scripts/dev-container.sh cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^policy_spreadsheet_test::/)'
scripts/dev-container.sh npx vitest run src/features/import-export/
```

All of these pass before merge (constitution, Development Workflow).

## Scenario map: story → tests

| Story | Independent test | Where |
|---|---|---|
| US1 | Export with blanket and schedule-only policies (current, expired, future, one named by nothing) and scheduled firearms and accessories, import into an empty database in each format, and compare | `policy_spreadsheet_test.rs` (US1-1 to US1-6, SC-001, both formats); E2E `016 US1` in `export-import.e2e.ts` (CSV, three files) |
| US2 | Re-import into the source: by ID, by name, keep, replace, refused replace, renamed policy, "Add as new" refused | `policy_spreadsheet_test.rs` (US2-1 to US2-6, SC-002); `ImportDialog.test.tsx` (two choices, decide-all); E2E `016 US2` |
| US3 | The Export dialog's counts and note, whole and filtered | `policy_spreadsheet_test.rs` (`get_export_scope`, US3-2, US3-3); `ExportDialog.test.tsx` (US3-1, SC-004); E2E `016 US3` |
| US4 | Bad policy rows, overlapping blanket rows, record-ID errors, a firearm or accessory row whose policy row failed, a mixed header | `policy_spreadsheet_test.rs` (US4-1 to US4-6, SC-003); `ImportDialog.test.tsx` ("Policies, row N"); E2E `016 US4` |

## Manual checks (best effort before a release, not merge gates)

### Setup

1. Run `scripts/human-testing.sh`. It seeds the databases "Main collection" and "Shared collection" and writes the import samples to the `import-samples` folder it prints.
2. Open "Main collection" with the passphrase `human testing passphrase` (the script prints it too).

### M1. The round trip in a spreadsheet tool

1. Open **Export**, choose **Excel (.xlsx)** and a scratch folder, and choose **Export**.
2. Open the workbook in LibreOffice Calc, Excel or Numbers. Expected: three sheets, "Firearms", "Accessories" and "Policies". The Policies sheet holds the seeded policies (Homeowners Blanket 2025, Collector Schedule, Range Bag Rider, Vault Schedule, Homeowners Blanket 2026), and "Range Bag Rider" has a blank `blanket_coverage_limit`.
3. On the Policies sheet, change Collector Schedule's `agent_contact` and save the workbook in the same format.
4. In HoploDex, open **Import**, choose the workbook and choose **Import**. Expected: five policy rows listed as "Policies, row 1" to "row 5", each with "Keep existing" and "Replace existing" only.
5. Choose **Replace existing** for "Collector Schedule" and **Keep existing** for the rest, then apply. Expected: the Insurance page shows Collector Schedule's new agent contact.

### M2. The policy samples

1. Open **Import** and choose `import-policies.csv` and `import-policies-firearms.csv` from the import samples together.
2. Choose **Import**. Expected:
   - a "Policies" row error naming its column;
   - the firearm row naming that policy fails with "… wasn't imported (Policies, row N), so this firearm wasn't either.";
   - a policy row matching "Collector Schedule" offers two choices.

The passphrase above is `PASSPHRASE` in `src-tauri/examples/human_seed.rs`. If it changes there, change it here.
