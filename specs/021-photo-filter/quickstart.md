# Quickstart: Photo Filter

## Automated checks

Run through the dev container (`DEVELOPMENT.md`, `docs/development/testing.md`):

```bash
scripts/dev-container.sh cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^(list_firearms_test|list_accessories_test|export_test)::/)'
scripts/dev-container.sh npx vitest run src/features/browse src/features/accessories src/features/import-export
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/photos-documents.e2e.ts --spec e2e/specs/record-firearm.e2e.ts --spec e2e/specs/accessories-dispose.e2e.ts'
scripts/dev-container.sh bash -c 'CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml --release --features upgrade-test-steps --test performance_test photo -- --ignored --nocapture --test-threads=1'
```

Expected: every test passes; the performance rows print each photo choice's time, all under 500 ms (research.md §8).

## Manual checks (best effort before a release)

### Setup

1. Run `scripts/human-testing.sh` (it seeds the sandbox and launches the app).
2. In the chooser, open **Main collection** with the passphrase `human testing passphrase`.
3. The collection page is shown, List view, no search, "Filter None".

### M1. Firearms without photos

1. Choose **Filter**, then **Without photos**.
2. Expected: every listed row shows its type's drawing, not a photo; the button reads "Filter 1 on"; "Reset all" is beside it; the heading reads "N of M firearms · $X of $Y estimated replacement value".
3. Choose **Tiles**.
4. Expected: the same firearms, as tiles, each with a drawing.

### M2. A photo added leaves the list

1. Continue from M1, in List view. Open the first listed firearm.
2. Drop any JPEG or PNG on its photo strip.
3. Choose **Back**.
4. Expected: that firearm is no longer listed, and the heading's count is one less.

### M3. Reset all

1. Continue from M2. Type `colt` in the search box.
2. Expected: only Colt firearms without photos are listed; the heading counts them.
3. Choose **Reset all**.
4. Expected: the search box is empty, the button reads "Filter None", "Reset all" is gone, and the heading reads "M firearms · $Y estimated replacement value" with no "of".

### M4. Keyboard

1. Press Tab until the **Filter** button has focus.
2. Press Enter.
3. Expected: the menu opens with focus on **Hide**.
4. Press ArrowDown until **With photos** has focus, then press Enter.
5. Expected: the menu closes, focus is back on the button, and the button reads "Filter 1 on".

### M5. Accessories page

1. Choose the **Accessories** tab.
2. Expected: the toolbar has its own "Filter None", unaffected by the collection page's.
3. Choose **Filter**, then **Without photos**.
4. Expected: only accessories showing their kind's drawing are listed, and the heading reads "N of M accessories".
