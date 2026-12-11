# Quickstart: How a Database Stores Photos

Automated: `cargo nextest` and `npm test` for what is stored, the question, the settings and the upgrade; `npm run test:e2e` for the journey (`photos-documents.e2e.ts`). Run them as `DEVELOPMENT.md` says.

By hand, in the sandbox of `scripts/human-testing.sh` (`docs/development/human-testing.md`), never a real database. The seed's two databases have already answered both questions, so these checks make a third.

## Setup

1. Run `scripts/human-testing.sh`.
2. On the chooser, press "Create a new database…", name it "Quickstart photos" and give it the passphrase `quickstart photos passphrase`.
3. Add a firearm: Make "Ruger", Model "10/22", Caliber ".22 LR", Type "Rifle", Serial "QS-1". Stay on its record.

## M1. The question

1. Do the [Setup](#setup).
2. Press "Add photos" and choose `src-tauri/examples/seed-photos/glock-19-gen3.jpg`. The question appears, nothing selected and "Add photo" disabled.
3. Press Cancel. No photo is added.
4. Press "Add photos" and choose the same file again. The question appears again.
5. Choose "Smaller copies" and "Remove all", then press "Add photo". The photo appears.
6. Open the database menu and choose "Database settings". Both answers are selected.

## M2. Database settings

1. Do the [Setup](#setup).
2. Open the database menu and choose "Database settings". Both questions show "Not chosen yet" and dashed borders; Save can't be used.
3. Choose "Full size" and press Save.
4. Open Database settings again. "Full size" is selected; the other question still shows "Not chosen yet".
5. Close it, press "Add photos" and choose `src-tauri/examples/seed-photos/glock-19-gen3.jpg`. The question opens with "Full size" already selected.
