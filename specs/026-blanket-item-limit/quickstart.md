# Quickstart: Unscheduled Coverage Limits

Run in the dev container (docs/development/testing.md).

1. `cd src-tauri && cargo nextest run --features test-kdf -E 'binary(integration) | binary(release_upgrade_test) | binary(human_seed_coverage_test)'`
2. `npm test`
3. `npm run build && npm run test:e2e -- --spec e2e/specs/value-insurance.e2e.ts --spec e2e/specs/export-import.e2e.ts`
4. By hand (docs/development/human-testing.md): "Main collection" shows a limit per record with records over it, a group and an excluded accessory; "Older collection" (`--older`) shows "Limit not recorded" until its policy is edited.
