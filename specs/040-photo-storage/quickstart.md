# Quickstart: How a Database Stores Photos

Automated: `cargo nextest` and `npm test` for what is stored, the question, the settings and the upgrade; `npm run test:e2e` for the journey (`photos-documents.e2e.ts`). Run them as `DEVELOPMENT.md` says.

By hand, on the human-testing seed (`docs/development/human-testing.md`), never a real database.

## Setup

1. Run `scripts/human-testing.sh`.
2. Open "Shared collection" with the passphrase `human testing passphrase`.

The seed answers "Main collection" (Full size, Keep all) and leaves "Shared collection" unanswered.

## M1. The question

1. Do the [Setup](#setup).
2. Open the Beretta 92FS record and press "Add photos".
3. Choose `src-tauri/examples/seed-photos/glock-19-gen3.jpg`. The question appears, nothing selected, "Add photo" disabled, and it says photos already in the database are not changed.
4. Press Cancel. No photo is added.
5. Press "Add photos" and choose the same file again. The question appears again.
6. Choose "Smaller copies" and "Remove all", then press "Add photo". The photo appears.

## M2. Database settings

1. Do the [Setup](#setup).
2. Open the database menu and choose "Database settings". Both questions show "Not chosen yet" and dashed borders; Save is disabled.
3. Choose "Full size" and press Save.
4. Open Database settings again. "Full size" is selected; the other question still shows "Not chosen yet".
5. Open the Beretta 92FS record, press "Add photos" and choose `src-tauri/examples/seed-photos/glock-19-gen3.jpg`. The question opens with "Full size" already selected.
