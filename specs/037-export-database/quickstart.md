# Quickstart: Export Records to a New HoploDex Database

```bash
scripts/dev-container.sh cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf,mock-keyring -E 'test(/^export_database_test::/)'
scripts/dev-container.sh npx vitest run src/features/import-export/ExportDialog.test.tsx
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts'
```

By hand (human testing, `docs/development/human-testing.md`): open "Main collection", Export → A new HoploDex database, name it, choose a folder, Export, choose a passphrase of 12 or more characters. The confirmation says what was copied. The new file is in the database chooser's list; open it with that passphrase, or Import → Another HoploDex database to compare. "Main collection" itself is unchanged and still open.
