# E2E tests

_Part of the [development docs](../../DEVELOPMENT.md)._

## Building and running

`npm run test:e2e` builds the app with `cargo build --profile e2e --features
custom-protocol,e2e` and drives it through the WebDriver server compiled
into it. That binary embeds whatever is in `dist/`, so **run `npm run build`
first** (the same goes for `npm run screenshots`). With
`HOPLODEX_E2E_PREBUILT=1` it builds nothing and runs the app and seed already
in `src-tauri/target/` (in keychain mode too); the Linux test VM's session
check and the real-keychain journey on that VM set it, since that guest has no
Rust toolchain ([Proxmox VMs](proxmox-vms.md), [testing](testing.md)).

Spec files run in parallel, each in a WebdriverIO worker of its own: up to
`HOPLODEX_E2E_WORKERS` at once, by default half the CPUs and at most 8 on
Linux, and 1 on Windows and macOS (see the display section below). Each
worker runs its own app (a few hundred MB for WebKitGTK) and several hundred
threads, which is why `scripts/dev-container.sh` raises the container's
process limit. A run takes at least as long as its longest spec file, and
each file has a start-up cost of its own; "E2E files" below says how tests are
grouped into files. WebdriverIO hands spec files to workers in
the order `specs` lists them, so `wdio.conf.ts` names the longest files first
(`LONGEST_FIRST`) and then globs the rest; otherwise file name order can leave
a long file to start last and run alone. When a spec file is split, renamed or
grows long, update that list from the per-spec times (issue #77's
"Measuring"); a name that matches no file fails the run at start-up. `--spec`
bypasses the order. `wdio.conf.ts` builds the app and
the human-testing seed once, in `onPrepare`, before any worker starts. For
debugging, run one spec file at a time, so the log isn't interleaved:

```bash
HOPLODEX_E2E_WORKERS=1 npm run test:e2e
```

## Linked copies

`linked-copies.e2e.ts` (042) has its own setup: a collection and an exchange
folder under the scratch documents folder. The second computer is a second
launch of the app with its own configuration directory, since the harness runs
one app at a time, so its stories run in order and share that state.

## Writing a spec

Two WebdriverIO 10 rules to keep in mind when writing a spec or a helper:

- **`$` is strict.** It fails (`StrictSelectorError`) when its selector
  matches more than one element. Narrow the selector to the element the test
  means (`button.hd-policy__open=<name>`, `aria/<name>`, a chain from its
  row), or say you want the first one with `$$(selector)[0]`. To assert a
  count or an absence, use `expect($$(selector)).toBeElementsArrayOfSize(n)`.
  Don't turn strictness off.
- **The support modules load twice in a worker:** once with `wdio.conf.ts`
  and once with the spec files. A module's own variables aren't shared
  between the copies, so state the config's hooks and the specs both use
  lives on `globalThis` (the worker's port and app in `e2e/support/app.ts`).

## The `e2e` profile and features

The `e2e` profile (`[profile.e2e]` in `src-tauri/Cargo.toml`) is the release
profile without fat LTO, with 16 codegen units and incremental builds, so
touching the backend rebuilds in seconds instead of a minute. It keeps
`panic = "abort"`. The trade-off: E2E doesn't drive a byte-identical copy of
the shipping binary. (It never did, because of the in-memory keyring.) The
[release workflow](ci.md#the-release-workflow) runs the suite against the
shipping profile; to do the same by hand:

```bash
npm run build && HOPLODEX_E2E_PROFILE=release npm run test:e2e
```

`HOPLODEX_E2E_PROFILE` is `e2e` (the default) or `release`; it picks the
profile `wdio.conf.ts` builds the app and the seed with, and the binary it
and the [quit cleanup](#quit-cleanup) scripts launch
(`target/<profile>/hoplodex`).

The `e2e` Cargo feature is for builds that must never reach a shipped one. It
compiles in `tauri-plugin-wdio-webdriver`, a W3C WebDriver server on
`127.0.0.1` at `TAURI_WEBDRIVER_PORT` (#29). It has no authentication and runs
any script in the page, so `scripts/check-no-webdriver.mjs` checks that a
shipped build has none of it: the dependency graph in `npm run audit`, and the
release binary in `scripts/build-appimage.sh`. The feature also implies
`mock-keyring`, and lets
`HOPLODEX_E2E_IDLE_MINUTE_SECONDS` set how many seconds the idle lock counts
as one minute (default 60). The harness sets it to 3 for
`locking.e2e.ts`, so its idle-lock test waits seconds, not a real minute;
the notice and the settings still say "1 minute". The scaling's unit tests
(`session/idle.rs`) run in the default Rust test run. It also lets
`HOPLODEX_E2E_COPY_DELAY_MS` hold each copy chunk of a backup or restore,
each file of a move of backups and a passphrase change's export for that many
milliseconds, or until the operation is stopped (`e2e_hold` in
`services/backups.rs`), so `locking.e2e.ts` can send a sleep while one runs
(003 US6-4c); a test database's are otherwise over at once. Those journeys run
on Linux and Windows; macOS has no sleep notice a test can send.

No WebDriver can pick in a native chooser or drop a file from the desktop, so an
`e2e` build answers every chooser Rust opens (the import's, the export's, the
databases' and the backups') from the queue file `HOPLODEX_E2E_CHOOSER` names
(`answerChooser` and `chooseFolder` in `e2e/support/ui.ts`, `chooseImportFiles`
and `chooseExportFolder` in `e2e/support/importExport.ts`), and hands the paths of
the `tauri://drag-drop` events a spec sends (`dropFiles`) to `drops::record`,
the recorder a real drop goes through; only the event's source differs. A real
drop, in a build without `e2e`, is the [drop check](surface-checks.md#drop-check)'s to show. The backend reads only those, so a spec that
calls `add_*_from_path` or the import and export commands with a path of its
own is refused. Nor does a test machine mount a network share: an `e2e` build
takes a folder under `HOPLODEX_E2E_NETWORK_FOLDER` (the sandbox's
`network-share`) to be on one, so an export there asks its native
confirmation, which `HOPLODEX_E2E_CONSENT` answers.

The `flatpak-check` feature builds on `e2e` for the Flatpak check alone
(`scripts/flatpak/checkManifest.mjs` turns it on; the `e2e` suite, the `.deb`
and every other build never do). It keeps the WebDriver server and the
`HOPLODEX_E2E_*` seams, and leaves out two of `e2e`'s stand-ins: the build
scripts turn it into the `app_opener` and `mock_keyring` cfgs, so the check variant
has the real `AppOpener` (the OpenURI portal inside a Flatpak) and the real
keyring (inside a Flatpak, the Secret portal's file keyring) in place of
`E2eOpener` and the in-memory store.
[The Flatpak check](flatpak.md#the-flatpak-check) says what it talks to.

The `keychain-check` feature builds on `e2e` for the real-keychain journey
alone (`e2e/specs/keychain.e2e.ts`): `support/build.ts` builds it in place of
`e2e` when `HOPLODEX_E2E_KEYCHAIN=1`, which only `scripts/os-keyring-test.sh
--e2e` sets. `core/build.rs` leaves out the `mock_keyring` cfg for it, so the app has
the OS keyring (the Secret Service, the Keychain, the Credential Manager), and
keeps every other stand-in of `e2e`'s, `E2eDialog` and `E2eOpener` among them.
In that mode `wdio.conf.ts` runs that one spec with one worker, and no other run
includes it. It builds into a target directory of its own,
`src-tauri/target/keychain-check/` (`support/app.ts`'s `targetDir`), so it never
replaces the `e2e` binary at `target/<profile>/hoplodex`, which
`scripts/check-no-webdriver.mjs` reads to see that its markers are still there
(#350).
[The real-keychain journey](testing.md#the-real-keychain-journey) says what it
checks and where it runs.

## How the harness runs the app

The harness, not a driver, owns the app's process (`e2e/support/app.ts`):
`wdio.conf.ts` launches the app before each spec file's session, with the
sandbox's environment and `TAURI_WEBDRIVER_PORT`, waits for its server to
answer, and kills it afterwards. Each worker has a port of its own: 4445 for
the run's first worker, and one up for each later one (worker `0-5` uses
4450). A spec that relaunches the app calls
`relaunchApp()`, which kills it (SIGKILL, so no exit handler runs, like a
crash), starts it again on the same sandbox, display and port, and opens a
new session.
On Linux, `killApp()` first freezes the app and kills its WebKit processes
and the bwrap sandboxes they run in. Left behind, a web process exits on its
own, and WebKitGTK 2.52's could abort doing that, which printed
`free(): corrupted unsorted chunks` to the run's log. It's a WebKitGTK bug,
fixed upstream in 2.54.1, not HoploDex's (#166). HoploDex's own helpers are
left to see their parent die, as after a crash.
Ending a WebDriver session alone doesn't close the app. The server runs
scripts and dispatches keys in the page, so key presses are synthetic
(untrusted) `KeyboardEvent`s; `e2e/support/ui.ts` already clicks and fills
through page scripts. For genuine input, see [Real keyboard and mouse
input](real-input.md).

On Linux each worker starts an isolated Xvfb virtual display of its own
(`e2e/support/display.ts`, with `-noreset`, so that the display can't
reset under the app's GTK init when the sandbox probe leaves it) and
points `DISPLAY` at it, so the app never touches your real desktop and
parallel workers never share a screen, a pointer or a keyboard. WebdriverIO 10's testrunner would otherwise start one
display shared by the whole run, so `wdio.conf.ts` turns it off
(`displayServerEnabled: false`), and `run-e2e.mjs` drops `WAYLAND_DISPLAY`,
which would make the testrunner point GTK at your compositor even then. On Windows and macOS
workers would share a desktop, so another worker's window could take the foreground at any moment,
and Radix closes an open menu or select list when its window loses focus. So the suite runs one
worker at a time there by default; setting `HOPLODEX_E2E_WORKERS` higher brings the race back.
The harness self-heals after an interrupted prior run,
killing anything left over on a worker's port before launching the app.

### The OS's notices on Linux

`locking.e2e.ts` sends the app the OS's sleep, shutdown and screen-lock
notices, and `passphrase-dialog.e2e.ts` the sleep and screen-lock ones that
take the native dialog down. On Linux, `wdio.conf.ts` gives those files'
workers a private system bus and session bus each (`e2e/support/osEvents.ts`), with
python-dbusmock stand-ins on them: logind on the system bus, with a session
(`c1`) whose own path its `GetSession("auto")` answers and from which the
session's signals come, as real logind sends them (never from
`session/auto`), and `org.gnome.ScreenSaver` and `org.freedesktop.ScreenSaver`
on the session bus. The app is started with
`DBUS_SYSTEM_BUS_ADDRESS` and `DBUS_SESSION_BUS_ADDRESS` pointing at them, so
its own listener (`src-tauri/src/platform/linux.rs`) reads what the specs send,
and nothing reaches the container's or the host's buses. The specs send
`PrepareForSleep`, `PrepareForShutdown`, the session's `Lock` and `Unlock`, its
`LockedHint` (through `PropertiesChanged`) and `ActiveChanged`, read logind's
inhibitors, and take the session and the screen savers away to show the
screen-lock setting unavailable. The Flatpak check uses the same module on its
own buses, and the real-keychain journey's worker gets them too, with a real
Secret Service on the session bus (`e2e/support/keychain.ts`). On Windows and macOS these specs send the notices they can through
the senders below instead, and every other spec file keeps the buses it was
started with. A host needs `dbus-daemon` and
python-dbusmock ([prerequisites](prerequisites.md)); the dev container has
both.

### The OS's notices on Windows and macOS

`locking`'s last block sends the OS's own sleep, screen-lock and session-end
notices to the running app's listener (#36, `e2e/support/systemNotices.ts`),
and `passphrase-dialog` sends a screen lock and a sleep while the native
passphrase dialog is up.
On Windows `e2e/scripts/system-message.ps1` sends each window message to the
app's hidden `HoploDexSystemMessages` window, found by its process id, as the
OS does at a real suspend, resume, lock, unlock or sign-out; the computer
itself does none of them. A sign-out's messages go to every top-level window
of the app, `HoploDexSystemMessages` last, since tao's own hidden window gets
`WM_ENDSESSION` too and would end the event loop without the app's subclass
(#349). On macOS `real_input.swift`'s `notify` posts the screen lock's
distributed notices under their real names, which lock every HoploDex
the user is running, so those tests run only with
`HOPLODEX_E2E_SYSTEM_NOTICES=1`, which CI's macOS E2E and `scripts/tart-vm.sh
test` set, and only with one worker (`HOPLODEX_E2E_WORKERS` unset or `1`), so
another worker's app doesn't get them. Never set it on a Mac where you use
HoploDex. macOS's sleep and power-off notices can't be posted from outside the
app, and Linux's notices come over D-Bus (above). A real screen lock, sleep,
log out and shutdown are checked before a release in the test VMs, outside the
suite (`e2e/vm/session-check.e2e.ts`: [macOS](macos.md#a-real-screen-lock-and-log-out-before-a-release),
[Windows and Linux](proxmox-vms.md)).

## The crash check

A crash of one of the app's processes fails the spec file it happens in, even
when no test needed that process (an abort at exit once went unnoticed that
way, #166). `e2e/support/app.ts` pipes the app's standard error, passes it on
to the run's log, and records two things:

- **A crash line** (`CRASH_LINES`): the app's own `ending without a core dump
  (#166)`, a panic's `[PANIC] at …` (or, in a debug build, `thread '…'
  panicked at`), `Segmentation fault`, glibc's heap-check, assertion and fortify
  messages, and macOS's libmalloc errors.
- **The app ending on its own** any other way than with exit code 0, which a
  test that quits it gets. `killApp()`'s own SIGKILL is the one expected kill;
  an app that had already crashed when `killApp()` ran ends another way, and
  counts.

`afterSession` then fails the spec file through the worker's exit status
(`failOnCrashes()`), because WebdriverIO only logs what a hook throws. So the
spec reporter can list every test as passed while the run counts the file as
failed (`FAILED in …`). Look for `E2E crash check:` in the log, which lists
what was seen. `e2e/support/app.test.ts` covers the check with stand-in
processes.

What it can see differs by OS:

| OS | Checks | Can't see |
|----|--------|-----------|
| Linux | The lines, from the app and from WebKit's processes, which share its standard error. The app ending on its own: a signal, or exit status 128 plus the signal from its handler (`platform/core_dumps.rs`). | A WebKit process that dies without printing: a segfault prints nothing here, since no shell runs it. HoploDex's helpers, whose standard error the app discards. |
| macOS | The app ending on its own: SIGSEGV, SIGBUS, SIGILL, SIGTRAP, or SIGABRT (a panic, an uncaught exception, a failed assertion). libmalloc's lines from the app. | WebKit's processes, which are launchd's XPC services and don't share its standard error. The helpers. |
| Windows | The app ending on its own with a status other than 0: 101 for a panic, 0xc0000017 for a failed allocation, a fault's or heap check's status such as 0xc0000005 or 0xc0000374. Native crashes print no line to match. | WebView2's processes. The helpers. |

The Flatpak check isn't covered: its app's output goes to a log file, and some
of its tests end the sandbox themselves. Nor are the quit cleanup scripts, which
start the app on their own. `npm run session` passes the lines on and fails
nothing. The macOS VM's log out check (`e2e/vm/session-check.e2e.ts`) leaves its
app's output in a log, and the run after it fails on a crash line there
(`crashLinesIn`) or on a `hoplodex-….ips` crash report in
`~/Library/Logs/DiagnosticReports` newer than the log, which macOS writes for a
fault or an abort that prints nothing.

## Quit cleanup

The E2E suite kills the app rather than quitting it, so a script checks
that decrypted document copies are removed when the app quits, against the
built E2E binary. It also closes the window as soon as it shows, before the
page listens for the quit request, and there checks only that the app exits:

- **Linux:** `xvfb-run -a python3 e2e/scripts/quit-cleanup.py` (needs Xvfb,
  no other packages). Window closed, SIGTERM, SIGHUP and SIGINT. It also
  checks that no process of the app can leave a core dump, and that on a quit
  by signal the app ends its web processes itself (#166), so it needs a hard
  core limit above 0 (`ulimit -H -c`).
- **macOS:** `python3 e2e/scripts/quit-cleanup.py`, in a logged-in desktop
  session (in a tart VM, `scripts/tart-vm.sh gui python3
  e2e/scripts/quit-cleanup.py`). Window closed, Cmd+Q, SIGTERM, SIGHUP and
  SIGINT. It presses the close button through the Accessibility API and
  posts Cmd+Q to the app, so whatever runs it needs Accessibility.
- **Windows:** `powershell -ExecutionPolicy Bypass -File
  e2e/scripts/quit-cleanup.ps1`, in a desktop session (over SSH, through
  `scripts\windows\gui.ps1`). Window closed,
  `taskkill` without /F, and a log-off (`WM_QUERYENDSESSION` and
  `WM_ENDSESSION` to every window, then the process ended at once, as
  Windows may).

None needs the real directories: each launch gets a scratch sandbox. An
E2E build never hands an opened document to the OS either, so no real
viewer starts: `open_document` writes the copy's path to
`HOPLODEX_E2E_OPENED_LOG` instead, which `photos-documents` checks.

## E2E-only seams

Feature 007 adds two more E2E-only seams, both read only by a build with the
`e2e` feature. `HOPLODEX_E2E_CONSENT` answers the native confirmation before a
document goes to another app, which no WebDriver can click: `open` answers
"Open in another app", anything else (or nothing) "Cancel". Each request's
title is appended to the file `HOPLODEX_E2E_CONSENT_LOG` names, which the
harness points into the sandbox. `wdio.conf.ts` sets the answer to `open` for
every spec, and a spec that tests the dialog sets its own and calls
`relaunchApp()`, since the app reads it at start-up.
`HOPLODEX_E2E_PDF_PREVIEW=off` makes the start-up check say the computer's PDF
viewer can't be used, so PDFs aren't previewable while TIFF and text still
are (a spec sets it and calls `relaunchApp()`, as `document-preview.e2e.ts`
does). Both
variable names are among the markers `scripts/check-no-webdriver.mjs` looks
for, so a shipped binary that carries either one fails `build-appimage.sh`'s
check, just as one with the WebDriver server does.

WebDriver drives only the main web view. What goes on inside the PDF surface,
a child web view, is the PDF surface check's.

## E2E files

An E2E file is named for the area of the app whose setup its tests share
(`locking.e2e.ts`, `accessories-mounting.e2e.ts`), with no spec or story
number in it: one file can hold journeys from several stories, and from
several specs. Each story's tests are one top-level `describe()` titled
`"<spec> US<n> - <the story's heading in spec.md>"`, such as
`describe("006 US2 - Mount an Item on a Firearm", …)`, and a regression test
that belongs to no story is `describe("Issue #<n> - …")`. The citation check
([Spec citations](citations-and-attack-surface.md#spec-citations)) fails when a title names a story its spec doesn't have, or doesn't quote
the story's heading exactly. To find a story's tests,
`grep -rl '"006 US2 -' e2e/specs`. A title that ends in `(was us9-locking)`
gives the file's name before #121, when a `usN` number, unrelated to the
specs' story numbers, began every name.

`flatpak.e2e.ts` and `keychain.e2e.ts` are the exceptions: each has its own
setup and runs only in its own mode, and `wdio.conf.ts` excludes both from every
other run and runs nothing else in either mode. `flatpak.e2e.ts` has the
container's Flatpak installation, private buses and stand-in services
(`support/flatpak.ts`) and runs only under `npm run test:flatpak`;
`keychain.e2e.ts` has the OS keychain and its private buses
(`support/keychain.ts`) and runs only under `HOPLODEX_E2E_KEYCHAIN=1`
([The `e2e` profile and features](#the-e2e-profile-and-features)).
`vm/session-check.e2e.ts` is another, outside `specs/`, run only by
`scripts/tart-vm.sh session-check`
([macOS](macos.md#a-real-screen-lock-and-log-out-before-a-release)) and
`scripts/proxmox-vm.sh session-check` ([Windows and Linux](proxmox-vms.md)).

A new journey goes into a new `describe()` in the existing file whose setup
it shares (the same seed, the same databases, the same relaunch or idle-lock
setting in `wdio.conf.ts`), whatever spec it belongs to. Each file costs
about 2.2 s to start and 2.5 s to set up its database or seed (#77), and at
1 worker, on the macOS and Windows VMs, a split costs more than it saves. Start
a new file only when a journey shares setup with no existing file, or when
the per-spec times (issue #77's "Measuring") show that one file has grown long
enough to hold the run up. Then split it along its `describe()` blocks, name
each part for what it shares, move shared helpers into `e2e/support/` (as
`accessories.ts` and `documentPreview.ts` hold the `accessories-*` and
`document-*` files' helpers), and update `LONGEST_FIRST`.
