# Quickstart: Linked Copies on the Desktop

**Automated.** `cargo nextest` for the cycle, the timers, the settle, the notices and the setting (`src-tauri/tests/linked_copies_desktop_test.rs`, over the core's two-installation support); `npm test` for the strip and the dialogs; `npm run test:e2e` for the journeys (`linked-copies.e2e.ts`) and `npm run screenshots` for the walk. Run them as `DEVELOPMENT.md` says, through `scripts/dev-container.sh`.

**By hand**, in the sandbox of `scripts/human-testing.sh` ([human testing](../../docs/development/human-testing.md)), never a real database. The seed's "Linked collection" (`Linked/Linked collection.hoplodex`) is, once task T022 is done, listed in the chooser with its exchange folder already chosen (`Linked/Exchange/`, holding another copy's waiting changes, one of them a conflict and one a report of a new copy), and its passphrase is the seed's, `human testing passphrase`. Manual checks are done best effort before a release and are not merge gates.

## Setup

1. Run `scripts/human-testing.sh --reset`.
2. On the chooser, press "Linked collection" and type the passphrase `human testing passphrase` in the passphrase dialog.
3. The collection opens. The status strip names a report that needs an answer (the new copy), not the conflict yet.

## M1. A report is answered before anything else (spec US4)

1. Do the [Setup](#setup).
2. Press "Review…" in the strip. The dialog names the new copy, the copy that made it, when that copy says it did and when this one first heard.
3. Press "Accept". The strip now names the conflict, and the changes that were not in conflict are not yet applied (spec FR-005).

## M2. Settle a conflict (spec US3)

1. Do M1.
2. Press "Settle…". Every row has no choice, and "Apply choices" is off.
3. Choose "Keep mine" on one row and "Take theirs" on each of the others. "Apply choices" turns on; press it.
4. The strip clears (or shows what changed), and the record shows the chosen values.

## M3. What changed (spec US2)

1. Do M2.
2. Press "What changed" in the strip. New, changed and deleted records are listed with the copy that sent each.
3. Press "Dismiss". The strip clears. Lock the collection with "Lock now" and open it again: the list is gone.

## M4. Make a linked copy (spec US1)

1. Do the [Setup](#setup), then open "Main collection" instead (passphrase `human testing passphrase`); it is not linked.
2. Open the Database menu and choose "Linked copies…". It explains linking and offers "Make a linked copy…".
3. Press it. Type "Desk" as this copy's name and "Laptop" as the new copy's name, press "Choose folder…" and pick an empty folder inside the sandbox, then choose where to save the new copy.
4. Press "Make a linked copy", type the passphrase in the native dialog. The result says to move the new copy to the other computer, open it there and choose the same folder.
5. Open "Linked copies…" again: both copies are listed.

## M5. Move a copy here (spec US5)

1. Run `scripts/human-testing.sh`, and on the chooser press "Open another database file…" and pick `Linked/other-computers/Laptop/Linked collection.hoplodex` in the sandbox (the seed's copy that belongs to another computer).
2. The row says it belongs to another computer and offers "Move this copy here…". "Move" is off until the box is ticked; tick it, press "Move" and type the passphrase.
3. Open it and press "Choose folder…" in the strip, picking `Linked/Exchange/`. The strip says it is waiting for the other copies to accept this one.

## M6. Compare with another copy (spec US7)

1. Do the [Setup](#setup), then open "Linked copies…" from the Database menu.
2. Under Problems, "Workshop PC has files out of order." (the seed's copy that was put back as it was). Press "Compare with another copy…" there. Step 1 says in a few lines what happened; press "Next".
3. Press "Choose file…" and pick `Linked/other-computers/Workshop PC/Linked collection.hoplodex`; press "Next".
4. Type `human testing passphrase` in the passphrase window.
5. Choose "Keep mine" or "Take theirs" on every row; "Apply choices" stays off until each row has one. Press it.
6. Press "Make a linked copy…" to open the usual form, close it, and press "Finish". No copy was removed.

## M4 to M6 are not run in CI

They need a second installation, which the E2E journeys stand in for by starting each app in turn over one folder.
