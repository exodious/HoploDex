# Test

_Part of the [development docs](../../DEVELOPMENT.md)._

```bash
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf   # Rust unit + integration tests, real temp SQLCipher DB (on Windows, in a desktop session: windows.md)
cargo test --manifest-path src-tauri/Cargo.toml --doc                        # Rust doctests (nextest doesn't run them; there are none today)
cargo nextest run --manifest-path src-tauri/Cargo.toml -p hoplodex-core --no-default-features --features test-kdf   # the core without its `desktop` feature
npm test                                                                     # Vitest frontend unit tests (jsdom)
npm run build && npm run test:e2e                                            # WebdriverIO E2E, driven against the built app
```

## Run part of a suite

To run part of a suite:

```bash
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^firearm_lifecycle_test::/)'   # one integration-test file
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^firearm_lifecycle_test::/) & test(<name>)'  # tests in it whose name contains <name>
cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf <name>                                   # tests anywhere whose name contains <name>
npx vitest run src/features/firearms/FirearmForm.fields.test.tsx                                                    # one Vitest file
npm run test:e2e -- --spec e2e/specs/record-firearm.e2e.ts                                                      # one E2E spec

cargo test --manifest-path src-tauri/Cargo.toml --features test-kdf --test integration firearm_lifecycle_test::  # the same without nextest
```

## How the Rust tests are laid out

Every file in `src-tauri/tests/` is a module of one test program,
`tests/integration.rs`, so the test crate links once instead of once per file
(a rebuild after a change to `src/` took 8 s with a program per file, 3 s with
one), and a test's name starts with its file's name: `firearm_lifecycle_test::`.
`autotests` is off, so **a new test file needs a `mod` line in
`tests/integration.rs`** (`test_files_test` fails when one is missing), and a
test file refers to the shared helpers as `crate::support`,
`crate::preview_support` and `crate::sheets`. The exceptions, each its own
`[[test]]` in `Cargo.toml`, are the two release-only tests below,
`performance_test` and `import_largest_test`; `import_reader_test`, which CI
also builds on the `e2e` profile, alone (below); `macos_screen_lock_test`,
which has its own `main`; `portability_test` and `tiff_preview_test`,
which set environment variables for a test. That is sound only while no
other thread reads the environment, and `cargo test` runs a program's tests
as threads of one process; `release_upgrade_test` and `restore_upgrade_test` (an
older-layout backup read for a restore, 031), which key with the
pinned KDF (below); and `log_contents_test`, which installs the process-wide
logger in child processes it starts. A test in one of these isn't prefixed with its
file's name: select it with `-E 'binary(portability_test)'`, or
`--test portability_test` under `cargo test`.

## The `test-kdf` feature

**`--features test-kdf`** (#77 step 11) keys every test database with 1,000
PBKDF2 iterations instead of the pinned 1,000,000, which was three quarters of
the Rust tests' CPU; every other cipher setting and every code path is the
app's. The tests pass without it too, only slower. A file a `test-kdf` build
makes opens in no other build, so the feature is for the tests alone:
the app's `lib.rs` and the core's `db/cipher.rs` won't compile it with Tauri's
`custom-protocol` or `e2e` or without debug assertions (so never in a release, E2E or shipped build), and
the app itself (`cargo run`, `tauri dev`), `human_seed` and `portable_fixture` refuse to run with it, though the tests still start the binary's helpers. `test_kdf_startup_test` checks the app's refusal; it starts the app in a sandbox, since a `test-kdf` build, like an E2E build, takes its directories only from the `HOPLODEX_E2E_*` variables (`app_dirs.rs`). `portability_test`
keys with the pinned KDF whatever the build (`cipher::test_kdf::use_real_kdf`,
which applies to its whole process), so the committed fixture and the pinned
settings are checked in every run; so does `release_upgrade_test`, for the
stored release databases. Both take `support::one_at_a_time_with_the_real_kdf()`
first in every test, so a test program that needs the pinned KDF is one of
their own, never `integration`. A test that makes two backups of one file
needs them a second apart, since a backup's name says the second it was made:
use a `ManualClock` and move it on, rather than sleeping.

## Vitest

Vitest runs every test file in its own worker thread, one worker per CPU up
to 4, then half the CPUs, never fewer than 4 (`pool` and `maxWorkers` in
`vite.config.ts`, #77): a worker on each of a 24-thread host's CPUs ran no
faster and made the slowest tests time out under load. A run's wall time is
about the slowest file plus the rest divided by the worker count. Keep a file
well under ten seconds: `FirearmForm`'s tests are four files by topic
(`FirearmForm.*.test.tsx`, sharing `firearmFormTestSupport.tsx`) for that
reason. Vitest's end-of-run summary shows each file's time.

## Counted work

A test that guards against work growing faster than its input (a walk over
every mounted record on each move, a search through every spelling for each
cell) counts the work instead of timing it, so it fails on any machine at any
load and passes on a busy one. A test of how fast something must be is a
timing budget instead ([Timing budgets](ci.md)).

The counter is `crate::steps` in `src-tauri/core/src/lib.rs`, for the unit tests in
`src-tauri/core/src/`, and exists only in them. `steps::count(n)` counts `n` steps where the
work is done, `steps::of(|| ...)` returns the steps a piece of work
counted, and `steps::assert_linear(what, size, steps_at)` fails when the steps
at twice `size` are three or more times those at `size`: work that grows with
the input doubles, and work that grows with its square quadruples. In the unit
tests each comparison and hash of a `RecordRef` is a step (`models/record.rs`),
so the mount graph's tests (`services/mounts.rs`) count any walk over records
without a counter of their own. In the same way each comparison and hash of a
spelling in the import's spelling vote is a step (`CellText` in
`services/suggestions.rs`), and `the_count_catches_the_search_the_vote_replaced`
runs the search the vote replaced on the same spellings and checks that its
count fails. A new loop over the work such a test guards counts its steps too.

## Release-only tests

**The import's refusal budgets** (008 SC-002: a hostile file is refused within
5 s) are release budgets. `import_reader_test.rs` runs in the default debug run
too, which allows the cases that are slow unoptimized (`SLOW_IN_DEBUG`: the zip
bomb and the sixteen-sheet workbook) twelve times as long, so there only a
refusal that hangs fails them. Their times are logged there, and on pull
requests nothing runs them optimized. In a release's run each E2E job (Linux,
Windows, macOS) runs the file on the `e2e` profile with the E2E build's
features (release's opt-level, without fat LTO and with more codegen units, and
no debug assertions), and `release.mjs checks` runs it the same way with the
5 s enforced ([Timing budgets](ci.md)). The CI step doesn't reuse its job's
build: Cargo builds a test and its dependencies to unwind while the profile
aborts, so the step compiles its own copy of them, and the binary under test is
still the abort build. It runs after quit-cleanup, even when E2E failed
([The CI workflow](ci.md#the-ci-workflow)). To do the same, printing each case's time (run `npm run build`
first: `custom-protocol` embeds `dist/`; prefix `HOPLODEX_BUDGETS=1` to
enforce the 5 s):

```bash
cargo test --profile e2e --features custom-protocol,e2e --manifest-path src-tauri/Cargo.toml \
  --test import_reader_test -- --nocapture
```

**The single-instance check** (#274) tests #231's guard, which only a shipped
Linux or Windows build has (E2E and debug builds leave it out, and macOS has
none). `scripts/single-instance-check.py` starts the release binary and waits
for it to finish starting: on Linux it gives it 5 s after the window appears
(GTK shows it first), and on Windows, where the app shows its window only once
it is built, it fails if the window is visible before its web view exists
(#410). Then it plants a file in each folder start-up clears (`main-webview`,
`preview-webview2` and `opened-documents` in the app's cache directory), moves
the window out of the way and starts the binary again. It fails unless the
second copy exits with 0 within 30 s, the first is still running with one
window, every planted file is still there and the first window comes forward:
on Linux it takes the X input focus, on Windows it is restored from minimized.
A build without the guard fails every one of those. The Linux and Windows package jobs in CI run it on the
binary they built, and the Flatpak job on the Flatpak it installed
([The CI workflow](ci.md#the-ci-workflow)). To run it yourself, after a release
build (`npm run build`, then `cargo build --release --features custom-protocol
--manifest-path src-tauri/Cargo.toml`, or any `tauri build`):

```bash
scripts/dev-container.sh xvfb-run -a python3 scripts/single-instance-check.py
scripts/dev-container.sh --flatpak scripts/flatpak/single-instance-check.sh  # after npm run bundle:flatpak
```

On Windows, run `python scripts\single-instance-check.py` in the desktop
session, as an account that doesn't use HoploDex.
[Test isolation](test-isolation.md) says how each OS keeps it away from your
data.

**The performance budgets and the largest import** run only here: the default
run skips them. The performance budgets (search 500 ms, actions 1 s, suggestions 50 ms at
10,000 records) are timed only in a release build, so `performance_test.rs`
is `#[ignore]`d and the default run skips it. **Run it before opening
any pull request that touches search, listing, persistence or the `ops` layer
(the pull request must note its impact against the budgets, per the
constitution), and before every release.** Run the tests one at a time so that
none is timed while another copies a database, and read the timings with
`--nocapture`:

```bash
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml \
  --release --features upgrade-test-steps --test performance_test -- --ignored --nocapture --test-threads=1
```

`panic=unwind` is needed because `cargo test --release` builds the library
for the tests with unwinding and for the binary with the profile's
`panic = "abort"`, and the two then fail to link. `upgrade-test-steps` is the
upgrade's test hooks (see [Changing the data layout](data-layout.md)),
which the upgrade's timing in this test uses; it is on in every `test-kdf`
build, but this one can't take `test-kdf`: `db::cipher` refuses it without
debug assertions, and the budgets must be timed in a release build.

The restore and import budgets (031 SC-004, 032 SC-003) have release-only tests of
their own in the `integration` program, `restore_budget_test` and `import_db_budget_test`
(10,000 firearms and 10,000 accessories in both databases; the list, a search, hiding
the records already here, and a copy each within 1 s). **Run `import_db_budget_test`
before a pull request that touches `services/import_db/` or the matching it uses**, with
the same `panic=unwind` and `upgrade-test-steps` as above and `--test integration
import_db_budget_test:: -- --ignored --nocapture --test-threads=1`.

Linked copies' budget test (041, `linked_copies_test.rs`) is in the
`integration` program too. **Run it before a pull request that touches
`services/link/`**, with the same `panic=unwind` and `upgrade-test-steps` as
above and `--test integration exchanging_stays -- --ignored --nocapture`, and
set `HOPLODEX_BUDGETS=1`, without which its limit is only logged
([Timing budgets](ci.md)).

The desktop's linked copies are timed at full size against 042 SC-007 (each
figure at most 1 s) by three release-only tests: two in
`linked_copies_budget_test.rs` (the status read, settling conflicts, the changes
folder check, and the longest a page request waits during an exchange) and one in
the core (the "What changed" summary). Each collection has 10,000 firearms and
10,000 accessories; those of the two tests in `linked_copies_budget_test.rs` also
have about 2 GB of photos and 100 MB of documents, while the summary test's has
none, because naming a record reads none. The two copies
take about 4.4 GB of disk and about 2 minutes to build for each of the two
integration tests. **Run them before a pull request that changes how linked
copies exchange, settle or build the summary**, on an otherwise idle machine:

```bash
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml \
  --release --features upgrade-test-steps --test integration full_size -- --ignored --nocapture --test-threads=1
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml \
  -p hoplodex-core --release --lib the_summary_of_1000 -- --ignored --nocapture
```

Settling conflicts and the page wait currently miss the 1 s limit, as recorded
under 042 SC-007, so those two failures are expected.

The import has a release-only test of its own, `import_largest_test.rs`
(008 research.md §9, SC-003). It writes the largest
export the app can make, 10,000 firearms, 10,000 accessories and 100
insurance policies with every text field at its maximum, as one workbook and
as three CSV files (one per table), then reads
each through `import_reader::read_files` and imports it into a fresh database.
Nothing may be refused and every row must import; it prints the reading time,
the import time and the process's peak memory. It takes minutes and a few
hundred MB of disk, it does not exist in a debug build, and it is `#[ignore]`d,
so the default run skips it. **Run it before a pull request that touches the
import's reading or matching (`services/import_reader/`,
`commands/import_export.rs`), and note the three figures in the pull request.**
The [release workflow](ci.md#the-release-workflow) runs the same command for
every release:

```bash
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --manifest-path src-tauri/Cargo.toml \
  --release --test import_largest_test -- --ignored --nocapture
```

`HOPLODEX_LARGEST_ROWS=500` (any count) sets the number of firearms and of
accessories, for a quick check of the test itself; its timings then mean
nothing.

**The list and the tiles at 10,000 items** have an opt-in measurement of their
own, since the backend budgets above stop where the web view starts:
`e2e/perf/collection-10k.e2e.ts`, outside `e2e/specs/` so that `npm run test:e2e`
and CI never pick it up. It imports 10,000 firearms through the Import dialog,
opens the list (`PERF_VIEW=tile` for the tiles), and prints, as JSON in
`PERF_OUT` (default `/tmp/perf-collection-10k.json`) and as a table, how many
rows are drawn and how much memory the web view holds, how long a jump to the end,
the middle and the top takes until a row is in view, the frames of a step scroll
through the whole list, a regrouping, a search and clearing it, and going back
to the list from the middle. It asserts nothing about time, since CI skips timing
assertions: only that every row is reachable (the last one's name appears after
scrolling to the end), that a few hundred rows at most are ever drawn, and that
regrouping and searching leave the list non-empty. Run it after the app is built
(`npm run build` first, as for `test:e2e`) and **note the numbers in the pull
request of a change to the list, the tiles or the page's scrolling** (the
constitution's performance note):

```bash
npm run build && scripts/dev-container.sh npm run perf:ui
```

`PERF_ROWS` sets the number of firearms (a smaller one for a quick check of the
spec itself), and `PERF_VIEW=tile` the tiles. On Windows and macOS it runs as any
spec does there ([windows.md](windows.md), [macos.md](macos.md)), with the
variables set inside the command it runs.

This command stays on `cargo test` on purpose: nextest runs each test in its
own process, so it would repeat the 10,000-record seeding that
`performance_test.rs` does once per process under `cargo test`. If you do run
it with `cargo nextest run --release --run-ignored all`, `src-tauri/.config/nextest.toml`
puts `performance_test` in a one-at-a-time group that also holds every CPU
slot, so no other test runs beside it.

## Fuzz the document type readers

`src-tauri/fuzz/` is a [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
crate with one target, `classify`: it feeds
`services::document_types::classify` and `classify_header`, and the signature
checks under them (the PDF, TIFF, text and RTF checks, the compound file
bounds and `cfb`, the ZIP bounds and `zip`, the relationship parts and
`quick-xml`), an arbitrary file name and content. An input is the name, a NUL,
then the bytes. These checks judge every attached document in the app's own
process, so the fuzzing looks for a panic, a slow input and a large allocation.
The crate is its own workspace, outside the app's dependency tree and its
audits, and builds on stable Rust with `--sanitizer none`: the address
sanitizer would need nightly, and what it looks for needs none. libFuzzer's
own `-malloc_limit_mb` does need a sanitizer's malloc hooks, so the target's
allocator enforces the limit instead: a single allocation over 128 MiB aborts,
and libFuzzer records the input as a crash. Its
`Cargo.lock` is a copy of the app's, made before each build, so it fuzzes the
versions the app ships; `corpus/`, `artifacts/` and that copy are ignored.
CI doesn't run it.

Run it in the dev container. The first command installs cargo-fuzz into the
`/home/dev` volume once; the seed test writes every document fixture, every
hostile document the tests generate and each type's bare signature into the
corpus; then it fuzzes for an hour on eight processes:

```bash
scripts/dev-container.sh bash -c '
  set -e
  cargo install cargo-fuzz --version 0.13.2 --locked
  cp src-tauri/Cargo.lock src-tauri/fuzz/Cargo.lock
  HOPLODEX_FUZZ_CORPUS=$PWD/src-tauri/fuzz/corpus/classify cargo test \
    --manifest-path src-tauri/Cargo.toml --features test-kdf --test integration \
    document_types_test::writes_the_fuzz_seeds -- --ignored
  cd src-tauri && cargo fuzz run --sanitizer none --target-dir target/fuzz classify -- \
    -fork=8 -ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1 -max_total_time=3600 \
    -max_len=131072 -timeout=5 -rss_limit_mb=1024 -print_final_stats=1'
```

`-timeout=5` reports an input that takes over 5 seconds, and
`-rss_limit_mb=1024` one whose process grows past 1 GiB resident, for inputs
of at most 128 KiB (`-max_len`). The `-ignore_*` flags keep the run going past
a finding, so it collects them all in `src-tauri/fuzz/artifacts/classify/`.
To replay one: `cargo fuzz run --sanitizer none --target-dir target/fuzz
classify fuzz/artifacts/classify/<file>` from `src-tauri`. A crash, hang or
allocation it finds in an attached document's checks is a security matter:
handle it as `SECURITY.md` says, and keep the input out of public issues and
pull requests until it is fixed.

## The OS keyring

Every other test of saved passphrases, apart from the
[real-keychain journey](#the-real-keychain-journey), uses keyring-core's
in-memory store (`mock-keyring`) or `Keyring::off()`. `tests/os_keyring_test.rs` (#36) runs the
app's real store, `Keyring::system()`: it saves a passphrase, loads it in another
process (as a relaunch does), forgets it and finds nothing left, and on Linux and
macOS checks that a locked keyring loads nothing and doesn't hang. On Linux it
also checks that with no Secret Service a save is refused and nothing loads. Each
keyring call runs in a child process that is stopped after 30 s, and each entry
is the app's own kind, `passphrase:` with a throwaway id, deleted when the test
ends, whether it passed or failed.

On macOS and Windows it writes to the signed-in user's real store, so it never
runs by default. Its tests are `#[ignore]`d and also do nothing unless
`HOPLODEX_OS_KEYRING_TEST=1`. CI runs it on every OS (the "OS keyring" step of
each Checks job); `scripts/tart-vm.sh test` doesn't, so on a test VM run it
yourself in the desktop session (below). Run it anywhere else only if you mean
to, with the script, which sets that variable:

```bash
scripts/dev-container.sh scripts/os-keyring-test.sh   # Linux, in the dev container
scripts/os-keyring-test.sh                            # macOS, in a desktop session; Windows, from Git Bash in a desktop session
```

- **Linux:** each test starts its own `dbus-daemon` and `gnome-keyring-daemon`
  on a private bus, with its files in a temp folder, and points its child
  processes at that bus alone, never the container's or the host's. It
  touches no keyring of yours, so it is safe anywhere. "Locked" is the
  collection locked through the Secret Service's `Lock`; "missing" is a bus
  with no Secret Service on it.
- **macOS:** the script makes a throwaway keychain, puts it first in your
  search list and makes it the default, and puts both back and deletes the
  keychain when the run ends. The tests refuse to run with any other default
  keychain, so they never write to or lock your login keychain. "Locked" is
  `security lock-keychain`. The read then waits on the prompt macOS shows,
  which the test answers Cancel through the Accessibility API
  (`real_input.swift`'s `press`), so whatever runs it needs Accessibility.
  Over SSH the keychain is locked and no prompt is shown, so on the macOS VM
  run it in the desktop session (`scripts/tart-vm.sh gui`).

  On your own Mac, two things to know before you run it. While it runs, any
  other app that saves a password to the default keychain saves it to the
  throwaway one, and that password is deleted with it at the end. And if the
  run is killed so hard that its clean-up can't run (`kill -9`, a crash, a
  power cut), your default keychain and search list are left pointing at the
  throwaway keychain. To put them back to the usual login keychain (add any
  other keychains you keep to the list):

  ```bash
  security default-keychain -d user -s ~/Library/Keychains/login.keychain-db
  security list-keychains -d user -s ~/Library/Keychains/login.keychain-db
  ```

  The throwaway keychain is left in a `hoplodex-os-keyring-test.*` folder in
  `$TMPDIR`. Delete it with `security delete-keychain` and the path of the
  keychain file in that folder, then delete the folder.
- **Windows:** the Credential Manager, entries named
  `passphrase:<id>.io.github.exodious.HoploDex`. It has no locked state. It
  refuses a logon that isn't interactive (error 1312, over SSH), so on the
  Windows VM run it in the desktop session (`scripts/windows/gui.ps1`).

### The real-keychain journey

`e2e/specs/keychain.e2e.ts` (#36) is the app itself against the OS keyring,
run before each release on the Linux, macOS and Windows test VMs
([RELEASING.md](../../RELEASING.md), step 6), not on every pull request. It is
the E2E build with the real store (the `keychain-check` feature,
[E2E](e2e.md#the-e2e-profile-and-features)), and the journey of
`databases.e2e.ts`'s saved passphrases (003 FR-017 to FR-019):

- tick Remember on this computer at open, and the store holds the app's entry;
- relaunch, and Open opens it with no passphrase asked;
- forget it in Database settings, and the entry is gone and the next open asks;
- **locked** (Linux and macOS): save it again, lock the store, and Open says the
  saved passphrase no longer opens the database, then opens with the one typed.
  On macOS the read waits on the prompt macOS shows to unlock the keychain,
  which the journey answers Cancel through the Accessibility API;
- **missing** (Linux): with no Secret Service, saving shows as unavailable and
  the database opens with the one typed.

The Credential Manager has no locked state, and is missing only in a logon that
isn't interactive, where the app has no window, so on Windows the last two are
skipped; a Mac always has a keychain. The stores and the opt-in are the OS
keyring test's (above): a gnome-keyring-daemon on the run's private session bus
on Linux, the throwaway default keychain on macOS, the signed-in user's
Credential Manager on Windows, and only with the script, which sets
`HOPLODEX_E2E_KEYCHAIN=1`. On macOS the app runs with the sandbox's home, and
macOS reads a user's keychain list from that home's own preferences: there
the app finds no keychain at all (saving shows as unavailable), so the journey
makes the throwaway keychain the only one, and the default, for that home. What the store holds is read with its own tools
(`secret-tool`, `security`, `cmdkey`), and when the session ends the entries of
the databases on the sandbox's recent list are deleted, whether it passed or
failed. Each VM is used under its VM lock, and left as it was found.

```bash
scripts/dev-container.sh scripts/os-keyring-test.sh --e2e   # Linux, in the dev container (the Linux VM: below)
scripts/tart-vm.sh sync && scripts/tart-vm.sh gui scripts/os-keyring-test.sh --e2e   # the macOS VM, from the Mac host
```

On the Windows VM, from Linux (`winps` as in
[Windows](windows.md#driving-a-test-machine-from-linux-over-ssh)):

```bash
winps <<'PS'
C:\HoploDex\scripts\windows\gui.ps1 "& 'C:\Program Files\Git\bin\bash.exe' scripts/os-keyring-test.sh --e2e"
exit $LASTEXITCODE
PS
```

Git for Windows' `bash.exe` is named by its path: the test machine's `PATH` has
Git's `cmd` folder, not its `bin`. The script runs `npm run build` and then the
suite in its keychain mode, which builds the `keychain-check` variant first.

The Linux VM has no build toolchain and its test user no admin rights, so the
app is built in the dev container and copied in, and the run is told to use it
(`HOPLODEX_E2E_PREBUILT=1`, which makes `buildApp()` build nothing in any mode). It runs over SSH:
the journey brings its own Xvfb display and private buses. The VM needs
`xvfb`, `python3-dbusmock` and `libsecret-tools` besides what an Ubuntu
desktop has (`gnome-keyring`, `dbus-daemon`, `gdbus`, WebKitGTK 4.1), and
Node goes in the test user's home from the official tarball, removed after:

```bash
scripts/dev-container.sh bash -c 'npm run build && cargo build --profile e2e --features custom-protocol,keychain-check --manifest-path src-tauri/Cargo.toml --target-dir src-tauri/target/keychain-check --bin hoplodex && mkdir -p e2e/wdio-logs && cp src-tauri/target/keychain-check/e2e/hoplodex e2e/wdio-logs/hoplodex.keychain-check'
out=$(mktemp -d)
mv e2e/wdio-logs/hoplodex.keychain-check "$out/"
git archive --format=tar.gz -o "$out/src.tgz" HEAD
# copy $out/src.tgz, $out/hoplodex.keychain-check and
# node-v<Dockerfile's NODE_VERSION>-linux-x64.tar.xz to ~/work on the VM; there,
# extract the source into ~/work/<task> and Node into ~/work/node, put the binary
# at <task>/src-tauri/target/keychain-check/e2e/hoplodex, then:
cd ~/work/<task> && export PATH=~/work/node/bin:$PATH && npm ci
HOPLODEX_E2E_PREBUILT=1 scripts/os-keyring-test.sh --e2e
# then remove ~/work/<task>, ~/work/node and ~/.npm on the VM, and "$out" here
```

The container's `src-tauri/target` is a volume of its own, so the binary
comes out through `e2e/wdio-logs/`, which git ignores.
