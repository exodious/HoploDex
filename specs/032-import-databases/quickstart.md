# Quickstart: checking import from another database

Run everything through the dev container (`DEVELOPMENT.md`). Nothing here touches the developer's own databases: tests use throwaway folders, and the manual checks use the human-testing seed (`docs/development/human-testing.md`), which refuses the real data directory.

## Automated

```bash
scripts/dev-container.sh bash -c 'cd src-tauri && cargo nextest run --features test-kdf,mock-keyring -E "test(/^import_/) + test(/^restore_/)"'
scripts/dev-container.sh npm test                       # Vitest, citations, attack surface
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts --spec e2e/specs/passphrase-dialog.e2e.ts --spec e2e/specs/locking.e2e.ts'
```

The budget test is release-gated: `CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release --features upgrade-test-steps --test integration import_db_budget_test:: -- --ignored --nocapture --test-threads=1`. On macOS and Windows the same Rust and E2E runs are repeated on the VMs (the per-VM `hoplodex-031-import-databases` folders), since file identity, locking and the temporary copy differ by OS.

## Manual (best effort before a release, not a merge gate)

**Setup** (the checks cite it).
1. Run `scripts/human-testing.sh` and note the passphrase it prints for "Main collection" (the source in every check).
2. In the app, open "Main collection" with that passphrase. In Database settings tick "Remember passphrase" and press Save. Then choose Database, Lock now.
3. Create the destination: on the database chooser press "Create a database", name it "Import destination", and give it the passphrase `import-destination-test`. It opens, empty.

**M1. Copy records, passphrase saved.**
1. In "Import destination" press Import in the toolbar.
2. Choose "Another HoploDex database". Expect the list of databases, "Main collection" marked "(passphrase saved)" and "Import destination" not listed.
3. Choose "Main collection" and press Open. Expect no passphrase dialog, and the list of its firearms.
4. Type a make that "Main collection" has in the search box. Expect the list to narrow and the count in the "Show" tabs to stay the same.
5. Tick two new records (a firearm with photos, and one with a mounted accessory, ticked with it) and press "Import". Expect a toast, and the records in the Collection with their photos, documents and mount.

**M2. An already-here record.**
1. After M1, open one imported firearm in "Import destination", change its Notes to `changed here` and save. Then repeat M1 steps 1 to 3 and search for that firearm.
2. Expect "Already here: …" under it. Tick it. Expect a select with nothing chosen and the Import button off.
3. Choose "Replace existing", press Import, confirm. Expect the firearm's Notes to be "Main collection"'s again, and no photo removed.

**M3. A passphrase that is not saved.**
1. Press Import, choose "Another HoploDex database", then "Choose another database file…", and pick the file of a database whose passphrase is not saved.
2. Expect the system passphrase dialog. Type a wrong passphrase: expect "That passphrase didn't open …". Type the right one: expect the list.

**M4. The other database stays as it was.** After M1, close "Import destination" and check `Main collection.hoplodex`'s modification time has not changed.

**M5. Lock.** With the selection screen open, press Lock now. Expect the dialog gone and, after unlocking, no import window and nothing imported.
