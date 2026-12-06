# Quickstart: Bulk Edit the Selected Records

Run through `scripts/dev-container.sh` (see `DEVELOPMENT.md`).

## Automated

```bash
scripts/dev-container.sh bash -c 'cargo test --manifest-path src-tauri/Cargo.toml --test integration bulk_edit && npx vitest run src/features/bulkEdit src/features/browse/SelectionBar.test.tsx'
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/browse-search.e2e.ts'
```

The Rust tests cover US1 to US3 and SC-001 to SC-004 ([contracts](contracts/tauri-commands.md)); the E2E journeys cover the dialog end to end.

## Manual (best effort before a release)

Setup: run `scripts/human-testing.sh`; unlock the database "Main collection" with the passphrase the script prints.

1. On the Collection page tick "Beretta 92FS", "Benelli M4 Super 90" and "Aero Precision M4E1 carbine". Expect the bar to show "3 selected" and **Edit…**.
2. Choose **Edit…**. Expect "Edit 3 firearms" with every field unticked and **Apply** unavailable.
3. Tick **Condition**, choose "Good". Expect "Apply to 3 firearms" and "3 of the 3 selected records change."
4. Choose **Apply to 3 firearms**. Expect the bar to say "Changed Condition on 3 records." with **Undo**.
5. Open "Beretta 92FS". Expect its Condition to read "Good". Go back to the Collection page.
6. Tick the same three, choose **Edit…**, tick **Type**, choose "Suppressor", tick **Barrel length** and enter 5. Expect the line to say 3 records are left out, because a Suppressor has no barrel length. Cancel.
