# Quickstart: checking audit mode

Run everything through the dev container (`DEVELOPMENT.md`). Nothing here touches the developer's own databases: tests use throwaway folders, and the manual checks use the human-testing seed (`docs/development/human-testing.md`).

## Automated

```bash
scripts/dev-container.sh bash -c 'cd src-tauri && cargo nextest run --features test-kdf,mock-keyring -E "test(/review_dates/)"'
scripts/dev-container.sh npm test                       # Vitest, citations, attack surface
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/browse-search.e2e.ts'
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/locking.e2e.ts'
scripts/dev-container.sh bash -c 'npm run build && npm run screenshots'
```

The budget line for `restore_value_date` is release-gated like the rest of `performance_test.rs` (docs/development/testing.md).

## Manual (best effort before a release, not a merge gate)

**Setup** (the checks cite it). Run `scripts/human-testing.sh` and open "Main collection" with the passphrase the script prints.

**M1. Audit the collection.**
1. On the Collection page press **Audit**.
2. Expect the first firearm's page under a bar reading "1 of <n>".
3. Press **Mark verified & next**. Expect the next firearm, and "Marked <name> verified." with **Undo**.
4. Press **Next** on one. Expect the next firearm, the skipped one unchanged.
5. Press **Finish** on the last. Expect "Audit finished" with the counts and the skipped one as a link.

**M2. Only what is out of date.**
1. On the Collection page set Filter to *Last verified: Over a year ago* and Sort to *Last verified*, oldest first.
2. Press **Audit**. Expect exactly the rows the list shows, in its order, none disposed.

**M3. Leave and resume.**
1. Start an audit, mark two, open a mounted accessory from a step's page, then press its back link. Expect the same step.
2. Press **Close**. Expect the Collection with **Resume audit** and **Start over**.
3. Press **Resume audit**. Expect the same step. Lock the database and unlock it. Expect **Audit** again, and the two marked records passed over on a new run.

**M4. Undo on a record page.**
1. Open a firearm with a value and an accessory mounted on it, from the Collection.
2. Press **Mark verified**. Expect the new date with "Changed" and a revert arrow, and no **Mark verified**.
3. Press the arrow. Expect the old date, **Mark verified** back, and the accessory's date back too (open it to see).
4. Press **Still current**, then **Edit**. Expect the marker gone and the date kept.
