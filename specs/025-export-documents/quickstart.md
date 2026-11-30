# Quickstart: Export Attached Documents

Automated (in the dev container, `scripts/dev-container.sh`):

1. `cargo test --manifest-path src-tauri/Cargo.toml --test export_test --test policy_spreadsheet_test --test import_template_test`
2. `npm test`
3. `npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts`

The from-elsewhere mark is checked by the `export_test` cases built only on macOS and Windows, so run step 1 on both.
