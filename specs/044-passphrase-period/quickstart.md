# Quickstart: checking the feature

Every check is automated ([plan.md](plan.md#test-levels)). Run them in the dev container, as [DEVELOPMENT.md](../../DEVELOPMENT.md) describes:

```bash
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf,mock-keyring passphrase_period
npm test
npm run build && npm run test:e2e -- --spec e2e/specs/locking.e2e.ts
```

Expected: all pass. No manual check is added: the passphrase dialog's new first line is read by the Rust tests through the stand-in dialog.
