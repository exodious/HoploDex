# Quickstart: Documents Filter

Automated checks first; the manual ones are best effort before a release.

## Automated

From the repository root (through `scripts/dev-container.sh` on a host with podman):

```bash
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^(list_firearms_test|list_accessories_test|policy_search_test|export_test|query_plan_test)::/)'
npx vitest run src/features/browse src/features/accessories src/features/insurance src/features/import-export
npm run build && npm run test:e2e -- --spec e2e/specs/photos-documents.e2e.ts
```

Release-only timings (spec SC-002): `cargo nextest run --release --manifest-path src-tauri/Cargo.toml --features test-kdf --run-ignored only -E 'test(the_documents_filter_lists_within_budget) | test(the_policy_search_completes_within_budget)'` (the documents rows).

## Manual M1: filter the collection by documents (Linux, macOS, Windows)

Setup: `scripts/human-testing.sh` seeds "Main collection" (passphrase in `docs/development/human-testing.md`).

1. Open "Main collection" and its Collection page.
2. Choose Filter › Documents › Without documents. Expect: only firearms with no documents; the button reads "Filter 1 on"; the heading reads "N of M firearms · $X of $Y …"; Reset all appears.
3. Open one listed firearm, attach a document, go back. Expect: it is gone from the list.
4. Choose Documents › With documents. Expect: the firearms with documents, each once.
5. Choose Reset all. Expect: the full list, empty search, "Filter None".

## Manual M2: accessories and policies

1. Open the Accessories page; repeat steps 2 and 4 of M1. Expect "N of M accessories".
2. Open the Insurance page. Choose Filter › Documents › With documents. Expect: only policies with documents, "Policies 3 of 7" style count, the coverage overview unchanged.
3. Type a search in the policies box that matches one of them. Expect: the cards are the ones meeting both.
4. Choose Reset all. Expect: all policies, empty search.
