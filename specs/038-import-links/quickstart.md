# Quickstart: Import Links

Automated checks first; the manual one is best effort before a release.

## Automated

From the repository root (through `scripts/dev-container.sh` on a host with podman):

```bash
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^(accessory_spreadsheet_test|import_template_test|human_seed_coverage_test)::/) | test(/import_template::/)'
npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts
```

## Manual M1: link by label (Linux, macOS, Windows)

Setup: `scripts/human-testing.sh` seeds "Main collection" (passphrase in `docs/development/human-testing.md`).

1. Open Import, choose "Get a blank spreadsheet…", save the Excel one, and open it. Expect: each of the Firearms and Accessories sheets ends with `label`, with a note.
2. On Firearms fill make, model, serial number, caliber, firearm_type and `label` = `ruger`; on Accessories fill kind, make, model and `mounted_on` = `ruger`. Leave every `record_id` blank. Save and import the workbook.
3. Expect: two records imported, no warning. Open the accessory: it is mounted on the firearm. Export the collection: no `label` column.
4. Change `mounted_on` to `rifel` and import again with Skip for every conflict, or in a fresh database. Expect: "Mounted on rifel: it isn't a record ID, and no row of this import has this label. Imported unmounted."

The import samples `import-label-firearms.csv` and `import-label-accessories.csv` (pick them together) hold the same kind of rows with each warning.
