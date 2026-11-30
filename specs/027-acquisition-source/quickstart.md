# Quickstart: Acquisition Details

Everything here has an automated test (plan.md, "Test Levels"); run them as `docs/development/testing.md` and `e2e.md` say, in the dev container:

```bash
scripts/dev-container.sh bash -c 'npm run lint && npm test'
scripts/dev-container.sh bash -c 'cd src-tauri && cargo nextest run'
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e'
```

## Manual check of the upgrade (best effort before a release)

1. On Linux or macOS, run `scripts/human-testing.sh --older --reset`; note the passphrases it prints.
2. In the chooser, open "Older collection" with the passphrase `release fixture 0.1.0`.
3. Agree to the upgrade. Expected: it completes and the collection opens.
4. Open a record that has an Acquired from value. Expected: "How acquired: Not recorded", and Acquired from as before.
5. Search the collection for that value. Expected: the record is listed.
