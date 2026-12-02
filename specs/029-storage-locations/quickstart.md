# Quickstart: Storage Locations

Commands are in `DEVELOPMENT.md`'s documents; run them through `scripts/dev-container.sh`.

## Automated

- Backend: `cargo test` covers `storage_location_test.rs`, the insurance, spreadsheet, upgrade, seed and performance tests.
- Frontend: `npm test`.
- E2E: `npm run build`, then `npm run test:e2e` (each story's `describe("029 US…")`).
- Screenshots: `npm run screenshots`.

## Manual (best effort before a release)

Setup: seed with `scripts/human-testing.sh` and open "Main collection" with the passphrase the script prints.

1. Open Locations. Check each seeded location's counts and covering policy.
2. Choose "Add firearms and accessories…" on one, move two records, and check their record pages.
3. On Collection, filter by that location, select both, move them to "No storage location", then Undo.
4. On Insurance, edit a policy, switch it to "Only chosen locations", choose two in the dropdown by keyboard (arrows, Enter, Escape), and save.
