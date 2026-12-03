# Quickstart: checking restore from a backup

Run everything through the dev container (`DEVELOPMENT.md`). Nothing here touches the developer's own databases: tests use throwaway folders, and the manual checks use the human-testing seed (`docs/development/human-testing.md`), which refuses the real data directory.

## Automated

```bash
scripts/dev-container.sh bash -c 'cd src-tauri && cargo nextest run --features test-kdf,mock-keyring -E "test(/^restore_/)" && cargo test --features test-kdf --test restore_upgrade_test'
scripts/dev-container.sh npm test                       # Vitest, citations, attack surface
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/backups.e2e.ts'
```

The budget test is release-gated: `cargo test --release --features test-kdf --test integration restore_budget_test:: -- --ignored --nocapture --test-threads=1` (as `performance_test.rs`).

_Amended 2026-12-02: the budget runs with `CARGO_PROFILE_RELEASE_PANIC=unwind` and `--features upgrade-test-steps`, not `test-kdf` (`db::cipher` refuses it without debug assertions); see [testing.md](../../docs/development/testing.md) and [032's quickstart](../032-import-databases/quickstart.md)._

## Manual (best effort before a release, not a merge gate)

**Setup** (the checks cite it). Run `scripts/human-testing.sh` and open "Main collection" with the passphrase the script prints. In Settings, back up now, twice, an hour apart or by changing the clock the script offers, so there are two backups.

**M1. Put a changed record back.**
1. Open a firearm's page, change its Notes to "wrong", and delete one photo.
2. Press "Restore from backup…".
3. Choose the newest backup in the list. The saved passphrase opens it, or the system dialog asks for "Main collection"'s passphrase.
4. Expect a table with Notes (now "wrong", in the backup its old text) and the photo marked "only in the backup". Nothing is ticked.
5. Tick both, press Restore, confirm. Expect the page to show the old Notes and the photo back.

**M2. Bring back a deleted record.**
1. Delete a firearm that has photos.
2. In the Database menu choose "Restore records from a backup…", then a backup made before the deletion.
3. Expect the firearm listed as deleted. Open it, leave everything ticked, press Restore.
4. Expect it back in the Collection with its photos.

**M3. The insurance question.**
1. Delete a policy that has not ended, then delete a firearm scheduled on it.
2. Restore the firearm from a backup made before both. Expect the question, with neither answer chosen and Restore unavailable.
3. Choose "Also restore the policy", then Restore. Expect the policy back and the firearm scheduled on it.

**M4. Locking.** With a backup open in the window, press "Lock now". Unlock. Expect the window gone and, on opening it again, the backup asked for as the first time.
