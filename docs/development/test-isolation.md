# Test isolation

_Part of the [development docs](../../DEVELOPMENT.md)._

Your real application data is more than one file. It is every `.hoplodex`
database you have created or opened, wherever you keep it, and its backups
(in `HoploDex backups` next to it, or the folder you chose);
`machine.json`, with the recent-databases list, in the app's config
directory (`~/.config/io.github.exodious.HoploDex/` on Linux); the suggested
`<Documents>/HoploDex` folder; and each saved passphrase, a
`passphrase:<database id>` entry under `io.github.exodious.HoploDex` in the
OS keyring.
The database from before the passphrase model,
`~/.local/share/com.hoplodex.app/hoplodex.db`, and its key in the keyring
count too; nothing reads them any more. None of the tooling here touches any
of it:

- Rust tests use `tests/support::TestDb`, a real SQLCipher database in a temp
  directory, created by `db::create_database` with a fixed test passphrase
  and the production cipher settings. Tests never mock the database, and
  take every path (database, config directory) as a parameter.
  `MachineSettings::load` starts with the keyring off, so they never reach the
  OS keyring. The tests that need a keyring run only with
  `--features mock-keyring`, against keyring-core's in-memory store:
  `tests/keyring_test.rs`, `create_and_open_write_nothing_to_the_keyring` in
  `tests/passphrase_protection_test.rs`, the `remembering` module of
  `tests/upgrade_test.rs`, one test in `tests/upgrade_lock_test.rs`, the
  saved-passphrase cases in `tests/import_db_sources_test.rs` and
  `tests/restore_sources_test.rs`, `portability_test` (which checks the
  keyring stays empty), and the saved-passphrase cases of
  `tests/passphrase_period_test.rs` and
  `tests/passphrase_period_reason_test.rs`. One filter runs them all, with the
  rest of the `upgrade_lock_test`, `import_db_sources_test`,
  `restore_sources_test` and `passphrase_period_test` files; a test that gains
  `#[cfg(feature = "mock-keyring")]` joins it, here and in
  `scripts/tart-vm.sh`:
  `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf,mock-keyring -E 'test(/^keyring_test::/) | test(/^passphrase_protection_test::.*::create_and_open_write_nothing_to_the_keyring$/) | test(/^upgrade_test::remembering::/) | test(/^upgrade_lock_test::/) | test(/^import_db_sources_test::/) | test(/^restore_sources_test::/) | test(/^passphrase_period_/) | binary(portability_test)'`.
- `tests/os_keyring_test.rs` is the one test of the real OS keyring. It does
  nothing unless `HOPLODEX_OS_KEYRING_TEST=1` (set by CI, or by
  `scripts/os-keyring-test.sh` when you run it yourself), writes only throwaway
  `passphrase:` entries and deletes them, uses a private `gnome-keyring-daemon`
  on Linux and a throwaway default keychain on macOS
  ([The OS keyring](testing.md#the-os-keyring)). The
  [real-keychain journey](testing.md#the-real-keychain-journey) is its E2E
  counterpart, with the same opt-in and the same stores: it runs only with
  `HOPLODEX_E2E_KEYCHAIN=1` (`scripts/os-keyring-test.sh --e2e`), and deletes
  the entries of the databases on its sandbox's recent list when its session
  ends, whether it passed or failed.
- On Windows, each helper a test or E2E run starts has an AppContainer profile
  in the user's own profile, named for its process (`services/helper/job.rs`). It
  holds no database, key or setting, and is deleted when the helper ends. The
  app's start-up deletes any left by processes that have gone, its own or a real
  one's, and leaves those of running ones.
- On Windows, `tests/tiff_helper_test.rs` reads the Credential Manager, read
  only: a generic credential named `hoplodex-test-no-such-credential`, which
  nobody has, to show that the test is told it isn't there and a helper is
  refused. It writes nothing and reads no real entry.
- The troubleshooting log (`src-tauri/core/src/logging.rs`, 013) writes under the app's
  cache directory, so an E2E run's file is in its sandbox like the rest. The
  sandbox also sets `HOPLODEX_LOG=off`, so no run gets the log's notice on the
  chooser or writes the file, unless a journey changes it. Rust tests name their own
  folders, and the process-wide logger is only installed in
  `tests/log_contents_test.rs`'s child processes.
- `e2e/wdio.conf.ts` gives each session (one spec file, in a worker of its
  own) a throwaway sandbox (`e2e/support/sandbox.ts`, which `npm run session`
  uses too). An E2E build takes its config and cache
  directories and its documents folder (the suggested place for a new
  database) from `HOPLODEX_E2E_CONFIG_HOME`, `HOPLODEX_E2E_CACHE_HOME` and
  `HOPLODEX_E2E_DOCUMENTS`, never from the OS, and won't start without them
  (`src-tauri/src/app_dirs.rs`; every command gets its directories there).
  That's what isolates Windows, whose known folders ignore `APPDATA` and the
  like. The webview's own data goes into the sandbox too: through `XDG_*`
  directories on Linux (with a `user-dirs.dirs`) and `HOME` on macOS. On
  Windows the app puts each web view's data folder (`main-webview` and
  `preview-webview2`) under `HOPLODEX_E2E_CACHE_HOME`, so no
  `WEBVIEW2_USER_DATA_FOLDER` is set. One thing is shared on purpose: on
  Linux, Mesa's shader cache (`MESA_SHADER_CACHE_DIR`) is
  `node_modules/.cache/hoplodex-e2e-shaders` for every sandbox and run. In
  software rendering (the dev container's Xvfb), Mesa compiles the dialog
  shadow's shader the first time one is drawn, which stops the window
  painting for about a second; with a cache per sandbox, every spec paid that
  (#102). It holds compiled shaders only. Each spec starts at
  a first run and creates its database by typing a location in the sandbox
  (`createDatabase()` in `e2e/support/ui.ts`), or unlocks the seeded one
  with its passphrase (`unlock()`). There is no database key in the
  environment: a database opens with its passphrase alone, as in the app.
  E2E builds use the
  `e2e` feature, which includes `mock-keyring`, an in-memory keyring for saved
  passphrases, since a headless session can't unlock a real one. The harness keeps it in
  `keyring.json` in the sandbox (`HOPLODEX_E2E_KEYRING_FILE`) so a remembered
  passphrase survives a relaunch. The app's `lib.rs` won't compile
  `mock-keyring` with Tauri's `custom-protocol` unless `e2e` brings it, and
  the variable's name is one of the markers `scripts/check-no-webdriver.mjs`
  looks for in a shipped binary. A computer without a keyring is tested in
  Rust and Vitest (`tests/keyring_test.rs`,
  `DatabaseChooser.test.tsx`, `DatabaseSettingsDialog.test.tsx`), and in E2E
  only by the real-keychain journey, on Linux.
- A sandbox is a `hoplodex-e2e-XXXXXX` directory in the system's temp
  folder with an owner file (`.hoplodex-e2e-owner`, the creating process's
  id) written at creation (#111). When a session ends, `removeSandbox()`
  retries for up to 30 s, because on Windows WebView2's processes keep the
  folder open for a moment after the app is killed, and logs a folder it could
  not remove. A run that is interrupted (Ctrl+C, a crash) never gets there, so
  `onPrepare` and `onComplete` in `wdio.conf.ts` and the `npm run session`
  launcher sweep first (`sweepStaleSandboxes`): a directory directly in the
  temp folder, with that name and an owner file, whose owner process is no
  longer running. Anything else there is left alone (the screenshots' plain
  `hoplodex-e2e-screen-<pid>.png` files, a folder from before the owner file
  existed, a sandbox another run is using), so several runs can be live at
  once. Delete old unmarked ones by hand.
- E2E steps don't sleep. The frontend counts its backend calls and pending
  search debounces (`src/lib/busy.ts`, `window.__hoplodexBusy`), and the
  helpers in `e2e/support/ui.ts` call `settle()` after each action, which
  waits for that count to reach 0, for finite animations shorter than a
  second to end, and for two painted frames. It leaves the chooser plate's
  animations running (its draw-in as well as its endless cycle), so a test
  about the plate calls `settleChooserPlate()`. Anything it can't see (a smooth
  scroll, a thing appearing) gets a `waitUntil` on that condition, not a
  `browser.pause()`. `waitUntil` and `waitForExist` ask every 20 ms
  (`waitforInterval` in `wdio.conf.ts`), not WebdriverIO's 100.
- `scripts/human-testing.sh` and `src-tauri/examples/human_seed.rs` point the
  app at `.human-testing/`: via `XDG_*_HOME` on Linux, and on macOS via a
  `HOME` of its own there (cargo, rustup and npm keep the real one). The seed writes only into a
  directory that is new, empty or holds the `.hoplodex-sandbox` marker it
  left there, refuses anything inside the real data, config or documents
  directory, and never touches the keyring.
- The drop check's app part (`src-tauri/examples/app_drop_check.rs`) runs a
  build without the `e2e` feature, so it can't move the app's directories.
  On Windows (`scripts/windows/drop-check.ps1`) the app keeps its settings in
  the user's own `%APPDATA%\io.github.exodious.HoploDex`, so run it as a user
  who doesn't use HoploDex: the script refuses to run if that folder is there,
  unless an earlier run left it (its `.drop-check` mark) with no
  `machine.json` in it, and deletes only a folder it made. The app's web view
  data and caches go to the user's `%LOCALAPPDATA%\io.github.exodious.HoploDex`
  as usual. On macOS (`scripts/macos/drop-check.sh`) the app gets a `HOME` of
  its own in the check's scratch folder. Its database and files are in a fresh
  scratch folder on both.
- The [single-instance check](testing.md#release-only-tests)
  (`scripts/single-instance-check.py`, #274) runs a release build, which can't
  move the app's directories either. On Linux, the Flatpak included, it gives
  the app a private session bus that starts no service and throwaway `HOME` and
  `XDG_*` folders. On Windows a release build uses the account's own
  `%APPDATA%` and `%LOCALAPPDATA%` folders, which no variable moves, so the
  script refuses to run when HoploDex is running or either
  `io.github.exodious.HoploDex` folder exists for the account, and deletes both
  when it ends.
- On macOS, `locking`'s and `passphrase-dialog`'s screen-lock tests post the real
  `com.apple.screenIsLocked`, which reaches every HoploDex of the user and
  locks it, writing its pending changes to its database. They run only with
  `HOPLODEX_E2E_SYSTEM_NOTICES=1`, which only CI and `scripts/tart-vm.sh test`
  set, and with one worker, so no other worker's app gets them
  ([E2E tests](e2e.md#how-the-harness-runs-the-app)). Windows' notices go
  to the test app's own window alone.
- `e2e/vm/session-check.e2e.ts` locks the screen, puts the VM to sleep, logs
  the user out or shuts the VM down for real, so it runs only in the test VMs,
  through `scripts/tart-vm.sh session-check` (macOS) and `scripts/proxmox-vm.sh
  session-check` (Windows and Linux), which alone set
  `HOPLODEX_E2E_SESSION_CHECK`. Its sandbox is at a fixed path,
  `~/.hoplodex-session-check` in the VM, kept across the log out or shutdown
  for the run after and then deleted ([macOS](macos.md#a-real-screen-lock-and-log-out-before-a-release),
  [Windows and Linux](proxmox-vms.md)).
- The [development container](dev-container.md) has
  none of the host's app data at all.
