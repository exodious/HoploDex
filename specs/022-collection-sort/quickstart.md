# Quickstart: Sort the Collection

How to check 022 works. The automated checks are merge gates. The manual checks are done best effort before a release.

Run every command from the repository root, inside the dev container (`scripts/dev-container.sh ...`) unless a step names the macOS VM or the Windows VM.

## Automated

| What | Command | Expect |
|---|---|---|
| Each field in both directions, missing values last, $0, ties, groups, search, disposed, the summary's `sortValue`, and the Accessories page's sorts (022 US1 to US5, FR-001 to FR-006, FR-013) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^collection_sort_test::/)'` | all pass |
| "Current results" exports in the page's order (022 US3-5, FR-012) | `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^export_test::/)'` | all pass |
| Every sort within 500 ms at 10,000 records (022 FR-014, SC-002) | `CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml --release --features upgrade-test-steps --test performance_test -- --ignored --nocapture --test-threads=1` ([testing.md](../../docs/development/testing.md)) | all pass; the times printed go in research.md §7 |
| The menu, the line, the pages' state and the export's filter (022 FR-002, FR-007 to FR-011, US3-4, US4-3, US5-2) | `npx vitest run src/features/browse src/features/accessories/AccessoriesPage.test.tsx src/features/app/AppShell.test.tsx src/features/import-export/ExportDialog.test.tsx` | all pass |
| The journeys in the real app (022 US1 to US5) | `npm run build && npm run test:e2e -- --spec e2e/specs/browse-search.e2e.ts` | all pass |
| The toolbar, the open menu and a sorted list before and after ([contracts/ui-sort.md](contracts/ui-sort.md)) | `npm run build && npm run screenshots` on `main` and on this branch ([screenshots.md](../../docs/development/screenshots.md)) | after: the collection page's and the Accessories page's toolbars show "Sort by Make & model ↑"; the new sort shots show the open menu and "Acquired …" lines |

## Manual

### Setup

1. Run `scripts/human-testing.sh --reset` on Linux or macOS. It reseeds "Main collection" and "Shared collection" in `.human-testing/` and launches the app on them.
2. In the chooser, open "Main collection" with the passphrase `human testing passphrase`.

### M1. Sort by value and back

1. On the Collection page, press Tab until the "Sort by" button is focused, then press Enter.
2. Expect a menu with "Sort by" (Make & model checked) and "Order" (A to Z checked), with focus on "Make & model".
3. Press the Down arrow once and Enter.
4. Expect the button to read "Sort by Est. value" with a downward arrow, and the list to start with its most valuable firearm; the firearms showing "—" in Est. value are at the end.
5. Open the menu again, choose "Lowest first".
6. Expect the cheapest valued firearm first, and the firearms with "—" still at the end.
7. Choose the Accessories tab, then the Collection tab.
8. Expect the list still sorted by Est. value, lowest first.
9. Open the menu and choose "Make & model".
10. Expect the order the page had before step 3.

### M2. The line, in list and tiles

1. Open the Sort by menu and choose "Date acquired".
2. Expect "Acquired <date>" in small text under each serial number that has an acquisition date, the newest first, and the firearms without one at the end with no such line.
3. Choose "Tiles".
4. Expect each tile to show the same "Acquired <date>" line under its caliber and serial.
5. Choose "List", open the Sort by menu and choose "Last changed".
6. Open the second firearm in the list, choose Edit, change nothing but "Notes" (add a word), and save.
7. Choose the Collection tab. Expect that firearm first, with "Changed <date>" under its serial number, the date being today's in UTC (the day of the stored moment, as the record page's "last changed" shows it), so west of UTC in the evening it reads tomorrow.

### M3. With grouping, search and disposed firearms

1. With Sort by "Est. value", choose Group by "Type".
2. Expect the groups in their usual order, and inside each the most valuable firearm first.
3. Type `a` in the search box.
4. Expect the matching firearms, still most valuable first in each group.
5. Clear the search, open the Filter menu and choose Disposed firearms: Show.
6. Expect the disposed firearms, shown muted, placed among the active ones by their own value.

### M4. The Accessories page

1. Choose the Accessories tab and open its Sort by menu.
2. Expect "Make & model", "Value", "Price paid", "Date acquired", "Date added" and "Last changed", and no "Year of manufacture".
3. Choose "Value".
4. Expect the most valuable accessory first.
5. Choose the Collection tab. Expect the collection page's own sort, unchanged by step 3.

### M5. A new open starts at Make & model

1. With any sort but Make & model chosen, choose "Lock now" (the lock button beside the database menu).
2. Unlock "Main collection" with the passphrase `human testing passphrase`.
3. Expect the Sort by button to read "Sort by Make & model" with an upward arrow.
