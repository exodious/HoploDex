# Continuous integration

_Part of the [development docs](../../DEVELOPMENT.md)._

Six workflows run on GitHub: the [CI workflow](#the-ci-workflow)
(`.github/workflows/ci.yml`) and CodeQL (`.github/workflows/codeql.yml`) on
every pull request to `main` and on pushes to it (CodeQL weekly too), the
[dependency audit](dependency-audit.md) (`.github/workflows/audit.yml`), the
check of a pull request description's required sections
(`.github/workflows/pr-body.yml`), the [release workflow](#the-release-workflow)
(`.github/workflows/release.yml`) on a `v*` tag, and the showcase site's
publishing (`.github/workflows/pages.yml`, [screenshots.md](screenshots.md#the-showcase))
on a push to `main` that changes it. In all of them, third-party actions are
pinned to a commit (#72) and GitHub's own to a release tag. They, the
[vcpkg pin](dependency-audit.md#the-pinned-openssl) and the exact npm every job
installs (the `Dockerfile`'s `NPM_VERSION`, in `.github/actions/setup`) are moved by hand:
Dependabot's version updates are off (`.github/dependabot.yml`), since its pull
requests can't meet the pull request rules.

On a pull request, the audit skips its work when the change can't affect it:
when the pull request changes only Markdown, or only `codeql.yml`,
`.github/codeql/` and `pr-body.yml`, which nothing the audit runs reads. The job
diffs the pull request's merge commit against `main` (`--no-renames`, so a
renamed file counts under both names) and skips its remaining steps, not the
job or the workflow, so the check still reports a result. A fault in deciding
fails the job rather than skipping the audit. The scheduled and manual runs
always audit.

CodeQL and the PR description check always run. The description check checks
the description, not the files. CodeQL can't skip because of the `Default`
ruleset's code scanning rule: a pull request whose head has no CodeQL analysis
is blocked from merging, whether the analysis was skipped by a `paths` filter,
a job-level `if` or a skipped step. #142 showed it: with the analysis steps
skipped, its head got no `CodeQL` code scanning check and stayed `BLOCKED`, and
once the next head was analyzed it was `CLEAN`. Skipping CodeQL on a docs-only
pull request would therefore need the ruleset changed, or a placeholder
analysis uploaded.

The Rust scan of **macOS** runs on pushes to `main`, weekly and by hand, not on
pull requests (#485), and a failure fails its job. The same rule would block a
pull request with nothing under that scan's category, so `codeql.yml` uploads
an empty result there, from pull requests only (on `main` it would close the
macOS alerts); #486 tried it. That job is named "Analyze (rust, macOS not
scanned on a pull request)", and `Analyze (rust, macos-latest)` is not a
required check. A weakness only the macOS scan finds is therefore seen after
the merge, and the pull request's CodeQL check says "no new alerts" although
macOS wasn't looked at. A release is refused unless `main` has a real macOS
scan of the release commit itself (`ai-security-review.mjs reviewed`): a
canceled or missing one, or the empty result (no rules), doesn't count.

## The CI workflow

`.github/workflows/ci.yml` (#25) runs on every pull request to `main` and on
every push to it. It is a second net, not the first: run the tests in your own
Linux, macOS and Windows environments before you open a pull request, and say
in it which ran where. The jobs run natively on pinned images (`ubuntu-26.04`,
`windows-2025`, `macos-26`), not in the dev container:

| Job | What it runs |
|---|---|
| Checks (Linux) | `npm run format:check`, `cargo fmt --check`, `npm run lint`, both clippys ([Linting & formatting](lint.md)), `npm test`, `cargo nextest run --features test-kdf --no-fail-fast`, the `passphrase_period` tests with `test-kdf,mock-keyring`, `scripts/os-keyring-test.sh` ([The OS keyring](testing.md#the-os-keyring)), the doctests, `npm run build` |
| Checks (Windows, macOS) | both clippys, `npm test`, nextest as above, `scripts/os-keyring-test.sh` |
| E2E (Linux, Windows, macOS) | `npm run build`, `npm run test:e2e`, then the quit-cleanup script for that OS; in a release also `import_reader_test` on the `e2e` profile, even when E2E failed ([Release-only tests](testing.md#release-only-tests)). macOS not on pull requests |
| Packages (Linux) | On `ubuntu-24.04`, which sets the packages' glibc floor: `npm run bundle:linux -- --bundles deb,rpm`, which then runs `scripts/check-no-webdriver.mjs` on the binary, then the [single-instance check](testing.md#release-only-tests) on it under Xvfb (#274), then `scripts/check-package.mjs --rename` checks the `.deb` installs `/usr/bin/hoplodex`, `NOTICES.txt`, the launcher entry and apport's ignore entry for it (#166), and the `.rpm` the first three, and gives each its release name (#209, RELEASING.md); then `scripts/check-linux-install.sh` installs the `.rpm` on clean `fedora:44` and `fedora:45` images and the `.deb` on clean `ubuntu:24.04` and `ubuntu:26.04` ones, with only what each declares, and fails if `ldd` finds a library missing, `xdg-open` is missing, or a library the binary links isn't declared (#208); no AppImage, since Linux ships the `.deb`, `.rpm` and Flatpak (010 FR-017) |
| Packages (Windows) | `npm run tauri build -- --config src-tauri/tauri.bundle.conf.json --bundles nsis` (no MSI, #19), then `scripts/check-no-webdriver.mjs` on `hoplodex.exe`, the [single-instance check](testing.md#release-only-tests) on it (#274), and `scripts/check-package.mjs --rename` on the installer (7-Zip lists `hoplodex.exe` and `NOTICES.txt`), which then takes its release name |
| Packages (macOS) | `npm run tauri build -- --config src-tauri/tauri.bundle.conf.json --bundles app,dmg`, then `scripts/check-no-webdriver.mjs` on the binary and `scripts/check-package.mjs --rename` on the `.dmg`: the `.app` in it has `NOTICES.txt` and a valid ad-hoc signature (`codesign --verify`), and the `.dmg` then takes its release name |
| Flatpak | `npm run bundle:flatpak`, whose manifest runs `scripts/check-no-webdriver.mjs` on the release binary (the check's variant carries the driver on purpose); `scripts/flatpak/single-instance-check.sh`, the [single-instance check](testing.md#release-only-tests) on the Flatpak it installed (#274); then, only when the pull request changes one of the paths [The Flatpak check](flatpak.md#the-flatpak-check) lists, the check's stand-ins and `npm run build && npm run test:flatpak` |

The packages are those a release publishes, built the same way. A pull
request's run keeps them for 7 days ([Trying a pull request's
packages](#trying-a-pull-requests-packages)); only a release keeps them as
`packages-*`. `performance_test` and `import_largest_test` don't run
here; [Test](testing.md) says when to run them.

- **One app at a time on Windows and macOS.** E2E there runs one worker
  (`wdio.conf.ts`'s default off Linux), since workers would share a desktop
  and another worker's window can close an open menu ([E2E](e2e.md)); Linux
  runs half the runner's CPUs, each worker on a display of its own.
- **E2E on macOS: on `main` and in a release, not on pull requests** (#485).
  The runner has 3 CPUs and 7 GB, which one worker fills. A failure fails the
  job, on a push to `main` too; it isn't a required check, and in a release
  nothing is drafted without it (#369). The run's summary and warnings name
  the failed spec files. In a release, a failed spec file runs once
  more before it counts (`HOPLODEX_E2E_SPEC_RETRIES=1`, WebdriverIO's
  `specFileRetries`); if it still fails,
  [RELEASING.md](../../RELEASING.md#the-release-workflow) says what to do. A
  failure only macOS shows is therefore seen after the merge.
- **Docs-only pull requests** skip each job's steps, as the audit does: a
  pull request that changes only Markdown (`*.md`) passes without them
  (`.github/actions/scope`). A change to any other file, the other workflows'
  included, runs them. Vitest reads some Markdown (the spec citations,
  `README.md`), so a docs-only change that breaks it shows on the next pull
  request that runs it.
- **Caches** (npm, one Rust cache per OS and profile, and the Windows
  OpenSSL) are saved only by pushes to `main` and restored by every other run
  (`.github/actions/setup`), about 3 GB of the repository's 10 GB. The release
  builds and the Flatpak installation (6.3 GB, fetched in about a minute) have
  none.
- **What each runner needs** is set up by its job: on Linux, every Ubuntu
  package it uses, named rather than left to the image, from the sets in
  `.github/actions/apt` (`build` is the Debian/Ubuntu list in
  [Prerequisites](prerequisites.md); `tests`, `e2e`, `packages`, `flatpak` and
  `flatpak-check` add what those steps run); on Windows, `TEMP` on the D: disk with a Defender call for the
  tests, which makes nextest three times faster there, and the desktop at
  1920×1080 with animations on for E2E; on macOS, Reduce Motion off and the
  screen at 1920×1080 (`displayplacer`) for E2E. The release workflow's surface
  checks set the same screen size on both, since the default 1024×768 is shorter
  than their window.
- **Downloads are retried**, never the tests after them. The install check
  (`scripts/check-linux-install.sh`) tries its container image, and the
  packages it fetches inside, up to three times, then installs once; the Linux
  CodeQL job installs through the action below. `.github/actions/apt` fetches the package lists
  up to three times, 5 minutes a try and 20 s apart, while `apt-get update`
  fails, hangs or reports a list it couldn't fetch (it exits 0 on that), then
  goes on with the lists it has. It downloads the packages up to three times
  the same way, fetching the lists once more before each retry, and installs
  offline. Each step that uses it ends after 20 minutes (a mirror once held
  two jobs for 43). The Flatpak scripts try each
  Flathub download (the remote, the runtime, SDK and extensions, the linter
  and `--fresh-install`'s runtime) up to four times, 30 s apart, the retries
  with `--no-static-deltas`, since an HTTP 503 on one static delta failed a
  release's dry run three times (`flathub_retry` in `scripts/flatpak/env.sh`).
  Each retry is a warning in the run's summary.
- **A macOS job cancelled before it started**, unless a newer push to its pull
  request superseded the run, carries GitHub's annotation "The job was not
  acquired by Runner of type hosted even after multiple attempts": GitHub
  found no `macos-26` arm64 runner and gave up. From 2026-11-27 to 2026-12-04,
  67 of the 69 such jobs carried it (the other 2 were rows a rerun copied from
  an earlier attempt), after 15 to 51 minutes in the queue, never under 15.
  No workflow sets that limit; rerun the job.

**Timing budgets.** A budget is an upper bound on how fast the code must
be, such as an SC's (`007 SC-001`, `010 SC-004`, `006 SC-001`, `005 SC-001`,
`011 SC-002`, `011 SC-006`, `014 SC-001`) or a named one
(`import_reader_test`'s refusal and stop budgets). **A budget is enforced only
with `HOPLODEX_BUDGETS=1`**, which the run before a release sets
(`release.mjs checks`, on a quiet machine: [RELEASING.md](../../RELEASING.md)).
Everywhere else, pull requests and `main` included, the work is measured once
and a time over its budget is only logged, since a loaded machine's speed isn't
the code's (#485). (The [release-only tests](testing.md#release-only-tests) that
assert their own times, without the helper below, enforce them whenever they are
run.) What the test checks besides the time (the result, the
refusal, the memory) is asserted as ever. So a change that makes something
slower than its budget merges, and is found at the release run. Each logged
limit also goes to `budgets-not-enforced.log` at the repository root
(git-ignored; `HOPLODEX_BUDGETS_LOG` names another file) and, under GitHub
Actions, to the job's summary:

```text
Timing budget not enforced: 007 SC-001: a 10 MB PDF ready: budget 1000 ms, took 1843 ms
```

Enforced, a budget is best of three: a time over it is measured again, up to
twice more, and the fastest kept, so a test fails only when all three tries are
over, and one that needed a retry is logged with each try's time. Rust tests
write one as `support::assert_budget("what", budget, || { ...; took })`
(`src-tauri/tests/support/budget.rs`; unit tests in `src-tauri/src/` as
`crate::budget::assert_budget`, from the same file), and E2E specs and Vitest
tests as `await expectWithinBudget("what", ms, async (attempt) => { ...; return took; })`
(`e2e/support/budgets.ts`). The closure does the timed work and returns how
long it took, and it must be able to run again from the same start. Put a new
budget through the helper.

A few limits stay enforced everywhere, because being over one is a fault and
not a slow machine: hang limits (the 40 s for a crafted TIFF among them), the
macOS PDF copy watch's 50 ms (`surface/macos.rs`), and the Flatpak's sleep
letting logind's delay inhibitor go within 5 s (`flatpak.e2e.ts`). A few budgets are
measured once even when enforced, because a second try wouldn't measure the
same thing: the whole-journey limits of the accessory and regulated-item specs
(`TASK_LIMIT_MS`), and About's first open in `databases.e2e.ts`.

A budget that exists to catch work growing faster than its input, such as
the mount graph's moves or the import's spelling vote, counts the work
instead of timing it, which holds on any machine at any load: see
[Counted work](testing.md#counted-work). A bound that tells waiting out a
time-out from not waiting (`portal_opener_test`), and a lower bound, are
behavior, and are plain assertions.

**Reproducing a job locally.** Each step is a command from these documents, so run
it in the dev container (Linux), the macOS VM or on Windows. The Windows jobs' OpenSSL is the pinned
one: [Windows](windows.md) says how to build against it.

**The vcpkg pin.** `scripts/windows/vcpkg/vcpkg.json` pins the vcpkg commit
(`builtin-baseline`) whose OpenSSL every Windows job links statically
(`openssl:x64-windows-static-md`). CI fetches vcpkg at that commit, builds
OpenSSL into the fixed folder `C:\hoplodex-openssl` (fixed, because
libsqlite3-sys rebuilds SQLCipher whenever `OPENSSL_DIR` changes) and caches
it under a key from the manifest, so it is built again only when the pin
moves. The pin is moved by hand; `npm run audit:openssl` checks the
OpenSSL it resolves to ([The pinned OpenSSL](dependency-audit.md#the-pinned-openssl)).

## Trying a pull request's packages

A pull request run (not a Markdown-only one) keeps the packages it built as
artifacts for 7 days, after which GitHub deletes them: `pr-packages-deb`,
`pr-packages-rpm`, `pr-packages-windows`, `pr-packages-macos` and
`pr-packages-flatpak`. Download one from the run's Artifacts section (the
bottom of the run's summary page, or `gh run download <run id> -n <name>`).
They are separate steps from the release's `packages-*` uploads, which are
unchanged. The packages are unsigned. On macOS, the first open of the
unsigned app needs right-click > Open, or `xattr -dr com.apple.quarantine
<the .app>` after copying it out of the `.dmg`. Nothing else cleans them up:
each push to the pull request adds a new set, and each expires on its own.

## The release workflow

`.github/workflows/release.yml` (#19) runs on a `v*` tag and opens a draft
GitHub release; [RELEASING.md](../../RELEASING.md) is the process around it.
It calls this CI workflow (`workflow_call`) with its `release` input set, which
changes only this: E2E runs against the shipping profile
(`HOPLODEX_E2E_PROFILE=release`), macOS E2E retries a failed spec file once,
the E2E jobs run the optimized build's refusal tests, the Flatpak job runs `test:flatpak` and then
`test:flatpak -- --fresh-install`, and the package
jobs keep what they built as artifacts, whose ids the workflow's outputs
return for the draft job to download. Its own jobs check the tag and the
release's AI security review, run `npm run audit`, `import_largest_test` and
the [surface checks](surface-checks.md) on each OS, then draft the release.
A final tag on a published release candidate's commit takes the promote path
instead: no build, CI or surface check, only the review, `npm run audit`, and
the promote job, which checks the candidate's own files against its
immutable, attested release and drafts the release from them. Run by hand
(`workflow_dispatch`), it is a dry run of every job but the draft; with
`rehearse` set to a published release's tag, it rehearses the promote path
against that release instead, and drafts nothing.
Keep the job names in `ci.yml` as they are: the `Default` ruleset requires
them by name.
