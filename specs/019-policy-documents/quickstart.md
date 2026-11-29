# Quickstart: validating spec 019

How to check that a policy's documents work. The automated checks are the merge gates. The manual checks are done best effort before a release.

## Automated

Run them through the dev container, as `docs/development/testing.md` says:

```bash
scripts/dev-container.sh bash -c 'cd src-tauri && cargo test --features upgrade-test-steps --test document_test --test policy_deletion_test --test deletion_wipe_test --test release_upgrade_test --test upgrade_steps_test --test fts_search_test --test export_test --test human_seed_coverage_test'
scripts/dev-container.sh npx vitest run src/features/media/DocumentList.test.tsx src/features/insurance/PolicyPage.test.tsx src/features/insurance/PolicyDeleteDialog.test.tsx
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/photos-documents.e2e.ts --spec e2e/specs/document-preview.e2e.ts --spec e2e/specs/document-open-elsewhere.e2e.ts'
```

What each check shows:

| Check | Where |
|---|---|
| A document belongs to exactly one firearm, accessory or policy. The database refuses none or two. | `document_test.rs` |
| A policy takes, lists and deletes documents. Non-document types and a missing policy are refused. The 50-document and 1 GiB limits apply, worded for a policy. | `document_test.rs` |
| Deleting a policy deletes its documents. Its impact counts them. | `policy_deletion_test.rs` |
| No byte or name of a deleted policy's document is left in the file. | `deletion_wipe_test.rs` |
| 0.1.0 and 0.1.1 databases upgrade with a backup first. Every document is unchanged, with `policy_id` NULL. The names index passes `integrity-check`. | `release_upgrade_test.rs`, `upgrade_steps_test.rs` |
| A policy's document makes no firearm or accessory match a search. | `fts_search_test.rs` |
| An export writes nothing of a policy's document. | `export_test.rs` |
| The seed fills `policy_id`. | `human_seed_coverage_test.rs` |
| The policy page's two columns, the policy wording, a photo drop refused, the delete dialog's line | Vitest |
| Attach by chooser and drop, delete a document, delete the policy | E2E `photos-documents.e2e.ts` |
| Preview a policy's document | E2E `document-preview.e2e.ts` |
| Open a policy's document in another app after the native confirmation | E2E `document-open-elsewhere.e2e.ts` |
| The policy page with documents, and its delete dialog | Screenshot walk (`npm run screenshots`) |

## Manual

### Setup

1. Run `scripts/human-testing.sh --reset` (`docs/development/human-testing.md`) and note the passphrase it prints.
2. In the app, open "Main collection" with that passphrase.
3. Open **Insurance**, and choose the policy named **Collector Schedule**.

### M1: Attach, preview, open and delete on a policy

1. On Collector Schedule's page, check that the Documents column is beside the policy card and lists the seeded declarations page and letter.
2. Choose **Attach**, and pick any PDF. **Expected:** it is added to the list with "PDF · added {today}".
3. Choose the new PDF's name. **Expected:** it opens in the viewer. Close the viewer with Escape.
4. Open the PDF's **More actions** menu and choose **Open in another app…**. **Expected:** the operating system's own dialog names the file. Choose to open it. **Expected:** it opens in the computer's PDF app.
5. Drag a JPEG photo from the file manager onto the window. **Expected:** a message says it wasn't attached and a policy has no photos. The list is unchanged.
6. Choose the new PDF's delete button, then confirm. **Expected:** it is gone from the list.

### M2: Delete a policy with documents

1. On Collector Schedule's page, choose the delete button in the policy card.
2. **Expected:** the dialog says "Its 2 documents are deleted with it, and can't be recovered."
3. Choose **Cancel**. **Expected:** the policy and its two documents are still there.

### M3: Narrow window

1. On Collector Schedule's page, make the window narrower than 1000px.
2. **Expected:** the Documents section moves below the policy card, and every control in it can still be reached with Tab.
