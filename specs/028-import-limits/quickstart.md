# Quickstart: checking the import limits

Every check is automated. Run each in the dev container (`scripts/dev-container.sh`), or on the OS being checked.

| Check | Command | Expect |
|---|---|---|
| The limits and their messages; 025's and later columns still fit (028 FR-001, FR-003) | `cargo test --manifest-path src-tauri/Cargo.toml --lib import_reader` | pass |
| The hostile corpus and the limits' edges (028 US1) | after `npm run build`: `cargo test --profile e2e --features custom-protocol,e2e --manifest-path src-tauri/Cargo.toml --test import_reader_test -- --nocapture` | pass; no case above 3.5 s on a CI runner (028 SC-001) |
| The largest export imports (028 US2) | `CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml --release --test import_largest_test -- --ignored --nocapture` | pass; every row imports, as a workbook and as CSV files |
| The refusal and Stop reading in the app | `npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts` | pass |
