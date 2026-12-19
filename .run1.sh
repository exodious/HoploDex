(
  npx eslint e2e/specs/linked-copies.e2e.ts > .lint.log 2>&1; echo "eslint $?"
  npx prettier --check e2e/specs/linked-copies.e2e.ts docs specs/042-linked-copies-desktop specs/041-copy-changes > .prettier.log 2>&1; echo "prettier $?"
  npx tsc --noEmit -p e2e > .tsc.log 2>&1; echo "tsc $?"
) &
cd src-tauri
cargo fmt --all --check; echo "fmt $?"
cargo clippy --features test-kdf --all-targets -p hoplodex-core -p hoplodex > ../.clippy.log 2>&1; echo "clippy $?"
timeout 1200 cargo nextest run --features test-kdf --no-fail-fast -E 'test(/linked_copies/) | test(/a_step_stopped/) | test(/log_contents/) | test(/services::link/)' > ../.test.log 2>&1; echo "nextest $?"
wait
cd ..
npm run build > .build.log 2>&1; echo "build $?"
timeout 1200 npm run test:e2e -- --spec e2e/specs/linked-copies.e2e.ts > .e2e.log 2>&1; echo "e2e $?"
grep -E "Summary|^ +FAIL" .test.log | head
grep -E "^(warning|error)" -A6 .clippy.log | head -30
grep -E "passing|failing|pending|✓|✖|Error:|Spec Files" .e2e.log | head -30
tail -5 .tsc.log .lint.log .prettier.log
