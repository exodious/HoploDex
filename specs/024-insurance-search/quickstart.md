# Quickstart: validating the Insurance page search

## Automated

In the dev container (`scripts/dev-container.sh`), as [testing.md](../../docs/development/testing.md) describes:

- `cargo nextest run --features test-kdf -E 'test(policy_search)'`: US1 and US2's rules.
- `cargo nextest run -E 'binary(release_upgrade_test)'`: the upgrade step (FR-011).
- The release-only timings (FR-010).
- `npm test`, then `npm run build && npm run test:e2e -- --spec e2e/specs/value-insurance.e2e.ts`.

## Manual (best effort before a release)

Setup: run `scripts/human-testing.sh`, select "Main collection", enter the passphrase `human testing passphrase`, and open Insurance.

1. Press `/`. The box under "Policies" takes focus.
2. Type `heritage`. "Collector Schedule" and "Vault Schedule" are listed, the heading reads "2 of 5", and the coverage totals haven't changed.
3. Press Escape, then type `letter`. Only "Collector Schedule" is listed (its document "Letter from Heritage Fine Arts.txt").
4. Press Escape, then type `zzz`. No card is listed, and the note says what the search looks through.
5. Activate "Clear search". All 5 policies are listed again.
