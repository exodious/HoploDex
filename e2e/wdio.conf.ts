import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { browser } from "@wdio/globals";
import { SevereServiceError } from "webdriverio";
import { SCREENSHOT_WINDOW, SCREENSHOT_ZOOM, screenshotsEnabled } from "./support/screenshots";
import { application, assignWorkerPort, failOnCrashes, killApp, launchApp } from "./support/app";
import { readStoreShots } from "./screenshots/storeShots";
import { buildApp } from "./support/build";
import { startDisplay, stopDisplay } from "./support/display";
import {
  buildAndInstallCheck,
  endFlatpakRun,
  flatpakMode,
  startFlatpakRun,
  uninstallCheck,
} from "./support/flatpak";
import {
  keychainMode,
  prepareKeychainHome,
  removeKeychainEntries,
  startKeychain,
  stopKeychain,
} from "./support/keychain";
import { startOsEvents, stopOsEvents } from "./support/osEvents";
import { zoomTo } from "./support/zoom";
import {
  applySessionSettings,
  isolateAppData,
  removeSandbox,
  seedCollection,
  SESSION_CHECK_SANDBOX,
  sessionCheckRun,
  STORE_SHOTS_SANDBOX,
  sweepStaleSandboxes,
} from "./support/sandbox";

// The E2E build (support/build.ts) is `cargo build --profile e2e --features
// custom-protocol,e2e`; `onPrepare` builds it, and the human-testing seed,
// once before any worker starts, and support/app.ts launches the binary. Each
// session's sandbox is support/sandbox.ts's, which the `wdio session`
// launcher (session.ts) uses too.
//
// Spec files run in parallel workers (HOPLODEX_E2E_WORKERS, see
// `workerCount`). Each worker is its own process, with its own sandbox,
// WebDriver port and, on Linux, X display (support/display.ts).

/**
 * How many spec files run at once: HOPLODEX_E2E_WORKERS, or on Linux half
 * the CPUs, at most 8. Each worker runs its own app (a few hundred MB for
 * WebKitGTK). On a 24-core host 8 workers slow each spec by about a tenth
 * against 4, and the run then waits on its longest spec file (#77, step 6).
 * On Windows and macOS the default is 1: workers share one desktop there, and
 * another worker's window taking the foreground closes an open menu or select
 * list. HOPLODEX_E2E_WORKERS=1 runs one spec file at a time, for debugging.
 */
function workerCount(): number {
  const set = process.env.HOPLODEX_E2E_WORKERS;
  if (set) {
    const count = Number(set);
    if (!Number.isInteger(count) || count < 1) {
      throw new Error(`HOPLODEX_E2E_WORKERS must be a whole number of at least 1, not "${set}"`);
    }
    return count;
  }
  if (process.platform !== "linux") return 1;
  return Math.max(1, Math.min(8, Math.floor(os.availableParallelism() / 2)));
}

/**
 * The longest spec files, longest first (#77, step 10). WebdriverIO hands
 * spec files to free workers in the order `specs` lists them, so with the
 * glob alone, in file name order, the long ones can start last and run alone
 * after the rest are done. Starting them first lets the short ones fill the
 * other workers. WebdriverIO keeps the patterns' order and drops a file the
 * glob names again. A name that matches no file only draws a warning from
 * WebdriverIO and the run goes on, so a renamed or removed file would leave
 * the list stale unnoticed: loading this config fails instead. Re-measure
 * with the per-spec times in issue #77 when specs are split or added.
 */
const LONGEST_FIRST = [
  "./specs/document-preview.e2e.ts",
  "./specs/databases.e2e.ts",
  "./specs/accessories-browse.e2e.ts",
  "./specs/regulated-items.e2e.ts",
  "./specs/accessories-mounting.e2e.ts",
  "./specs/accessories-dispose.e2e.ts",
  "./specs/accessories-record.e2e.ts",
  "./specs/locking.e2e.ts",
  "./specs/record-firearm.e2e.ts",
  "./specs/session-isolation.e2e.ts",
  "./specs/value-insurance.e2e.ts",
  "./specs/backups.e2e.ts",
];
const missing = LONGEST_FIRST.filter(
  (spec) => !fs.existsSync(fileURLToPath(new URL(spec, import.meta.url))),
);
if (missing.length > 0) {
  throw new Error(
    `LONGEST_FIRST in e2e/wdio.conf.ts names spec files that don't exist: ${missing}`,
  );
}

/**
 * The Flatpak check (HOPLODEX_E2E_FLATPAK=1, by `npm run test:flatpak`; 011
 * research.md §16) runs one spec file against the check variant installed in
 * its sandbox, with one worker, and no other run includes that file: it needs
 * the container's Flatpak installation and buses, and builds its own app.
 */
const FLATPAK_SPEC = "./specs/flatpak.e2e.ts";
const flatpakRun = flatpakMode();
/** Whether this process installed the check variant, and so uninstalls it. */
let installedCheck = false;

/**
 * The real-keychain journey (HOPLODEX_E2E_KEYCHAIN=1, by `scripts/os-keyring-test.sh
 * --e2e`; #36) runs one spec file against the `keychain-check` build, the E2E
 * build with the OS keyring, with one worker, and no other run includes that
 * file: it writes to the OS store (support/keychain.ts).
 */
const KEYCHAIN_SPEC = "./specs/keychain.e2e.ts";
const keychainRun = keychainMode();

/**
 * The VMs' session check (`scripts/tart-vm.sh session-check`,
 * `scripts/proxmox-vm.sh session-check`), run only by naming it with --spec,
 * outside `specs/`: a real screen lock or sleep, or a real log out or shutdown
 * in one run and, once the user is back, a check of what the app kept in the
 * next. Its sandbox is at a fixed path (support/sandbox.ts) that the log out or
 * shutdown run leaves and the run after goes on with and removes.
 */
const SESSION_CHECK_SPEC = "/e2e/vm/session-check.e2e.ts";
const isSessionCheck = (specs: string[]) => specs.some((spec) => spec.endsWith(SESSION_CHECK_SPEC));

// Above settle's 30 s (support/ui.ts), so settle's own message is reported.
const setScriptTimeout = () => browser.setTimeout({ script: 40_000 });

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: flatpakRun
    ? [FLATPAK_SPEC]
    : keychainRun
      ? [KEYCHAIN_SPEC]
      : [...LONGEST_FIRST, "./specs/**/*.e2e.ts"],
  exclude: flatpakRun || keychainRun ? [] : [FLATPAK_SPEC, KEYCHAIN_SPEC],
  maxInstances: flatpakRun || keychainRun ? 1 : workerCount(),
  // How many more times a failed spec file runs before the run fails: 0 by
  // default; ci.yml sets 1 for a release's macOS E2E, whose runner flakes (#369).
  specFileRetries: Number(process.env.HOPLODEX_E2E_SPEC_RETRIES ?? 0),
  // Each worker starts its own display in beforeSession (Linux), so the
  // testrunner mustn't start the one shared display it otherwise starts for
  // the whole run when DISPLAY is unset.
  displayServerEnabled: false,
  capabilities: [
    {
      // The embedded server ignores capabilities; the name is what the spec
      // reporter prints ("RUNNING in wry").
      browserName: "wry",
      // WebdriverIO defaults to requesting a Bidi session (webSocketUrl:
      // true) unless this flag opts back into plain WebDriver classic, the
      // only protocol the embedded server speaks.
      "wdio:enforceWebDriverClassic": true,
    },
  ],
  reporters: ["spec"],
  framework: "mocha",
  mochaOpts: {
    ui: "bdd",
    timeout: 60000,
  },
  hostname: "127.0.0.1",
  path: "/",
  // How often waitUntil, waitForExist and the rest ask again (default 100
  // ms). A condition that holds after 5 ms is found after 20, not 100: over
  // thousands of waits that adds up (#77, step 10). The calls are local.
  waitforInterval: 20,

  // One build before any worker starts, so workers neither build nor wait on
  // cargo's lock. A failed build ends the run with no spec run and a non-zero
  // exit: WebdriverIO stops for an instance of webdriverio's
  // SevereServiceError and only logs anything else this hook throws, even an
  // Error named so (#92).
  onPrepare: async () => {
    // Sandboxes an interrupted run left in the temp folder (#111).
    await sweepStaleSandboxes();
    if (flatpakRun) {
      // The check variant is built inside flatpak-builder from the derived
      // manifest, so the host's `e2e` build is not made here. It is installed
      // before any worker starts, because a worker's session needs the app.
      try {
        installedCheck = buildAndInstallCheck().installedHere;
      } catch (error) {
        console.error(error);
        throw new SevereServiceError("building and installing the Flatpak check variant failed");
      }
      return;
    }
    // The real-keychain journey on a machine with no build toolchain (the Linux
    // VM) runs the `keychain-check` binary built elsewhere and copied in.
    if (keychainRun && process.env.HOPLODEX_E2E_PREBUILT === "1") {
      if (!fs.existsSync(application)) {
        throw new SevereServiceError(
          `HOPLODEX_E2E_PREBUILT is set, but there is no app at ${application}`,
        );
      }
      return;
    }
    if (!buildApp()) throw new SevereServiceError("building the app for E2E failed");
  },

  // A worker that ends without reaching afterSession (WebdriverIO gives up
  // on a session whose app died, say) leaves its sandbox; every worker is gone
  // by now, so the run's own leftovers are swept here, and an interrupted
  // run's at the start of the next (#111).
  onComplete: async () => {
    await sweepStaleSandboxes(undefined, undefined, 15_000);
    if (installedCheck) uninstallCheck();
  },

  beforeSession: async (config, _capabilities, specs, cid) => {
    // The store shots (`npm run screenshots:store`, 011 FR-017) and the
    // showcase's (`npm run screenshots:showcase`) run in a sandbox at the same
    // path every time, which the chooser's shot shows.
    const showcaseShots = specs.some((spec) => spec.endsWith("/e2e/screenshots/showcase.e2e.ts"));
    const storeShots =
      showcaseShots || specs.some((spec) => spec.endsWith("/e2e/screenshots/store.e2e.ts"));
    const sessionCheck = isSessionCheck(specs) ? sessionCheckRun() : undefined;
    const sandbox = isolateAppData(
      storeShots
        ? { fixedDir: STORE_SHOTS_SANDBOX }
        : sessionCheck
          ? { fixedDir: SESSION_CHECK_SANDBOX, reuse: sessionCheck.startsWith("after-") }
          : {},
    );
    // The Flatpak check's home, buses and stand-in services; the app is started
    // by support/app.ts's default launcher, which is the Flatpak's under
    // HOPLODEX_E2E_FLATPAK=1.
    if (flatpakRun) await startFlatpakRun({ sandbox });
    else if (keychainRun && process.platform === "darwin") prepareKeychainHome();
    // On Linux the locking and passphrase dialog specs' apps get private system
    // and session buses, with stand-ins for logind and the screen savers that
    // their journeys send the OS's notices from (support/osEvents.ts), never the
    // container's or the host's. The real-keychain journey's gets them too, with
    // a real Secret Service on that session bus.
    else if (
      process.platform === "linux" &&
      (keychainRun ||
        specs.some(
          (spec) => spec.endsWith("/locking.e2e.ts") || spec.endsWith("/passphrase-dialog.e2e.ts"),
        ))
    ) {
      const events = await startOsEvents({
        dir: path.join(sandbox, "bus"),
        logDir: path.join(sandbox, "os-events"),
      });
      // Before this process's session bus is the private one, which the
      // daemon's script would refuse as the one it was started from.
      if (keychainRun) await startKeychain(sandbox, events.session.address);
      process.env.DBUS_SYSTEM_BUS_ADDRESS = events.system.address;
      process.env.DBUS_SESSION_BUS_ADDRESS = events.session.address;
    }
    // WebdriverIO connects with this same config object once the hook
    // returns, so the session goes to this worker's app.
    config.port = assignWorkerPort(cid);
    // Only a spec named here gets a setting for its whole session; a spec that
    // needs another sets the variable itself and calls relaunchApp()
    // (applySessionSettings in support/sandbox.ts), as document-preview does
    // for PDF preview off. The one named: the locking spec, whose idle minute
    // lasts 3 s so its test doesn't wait a real one.
    applySessionSettings({
      idleMinuteSeconds: specs.some((spec) => spec.endsWith("/locking.e2e.ts")) ? 3 : undefined,
    });
    // The screenshot walk, 007's preview specs (`document-preview`,
    // `document-open-elsewhere` and `document-open-setting`, which open the seed's Glock and its documents) and 008's session
    // isolation spec (which switches between the seed's two databases) want
    // the realistic collection.
    const screenWalk = specs.some((spec) => spec.endsWith("/e2e/screenshots/screens.e2e.ts"));
    if (
      specs.some(
        (spec) =>
          screenWalk ||
          storeShots ||
          spec.endsWith("/e2e/specs/document-preview.e2e.ts") ||
          spec.endsWith("/e2e/specs/document-open-elsewhere.e2e.ts") ||
          spec.endsWith("/e2e/specs/document-open-setting.e2e.ts") ||
          spec.endsWith("/e2e/specs/session-isolation.e2e.ts"),
      )
    ) {
      seedCollection({
        fixedTimes: storeShots,
        seedDir: storeShots ? readStoreShots().seedDir : undefined,
        showcase: showcaseShots,
        linked: screenWalk || storeShots,
      });
    }
    // The Linux VM's session check runs the app on the test user's own desktop
    // (DISPLAY, its Xwayland), which a real log out ends; every other run gets
    // a display of its own.
    if (!(sessionCheck && process.platform === "linux")) await startDisplay();
    await launchApp();
  },

  afterSession: async (_config, _capabilities, specs) => {
    await killApp();
    if (keychainRun) {
      // The OS store's entries go before the sandbox that names them, and
      // before the crash check, which throws.
      removeKeychainEntries();
      await stopKeychain();
    }
    failOnCrashes();
    if (flatpakRun) await endFlatpakRun();
    else await stopOsEvents();
    await stopDisplay();
    // The session check's log out or shutdown run leaves its sandbox to the run
    // after the user is back.
    const run = isSessionCheck(specs) ? sessionCheckRun() : undefined;
    if (run !== "logout" && run !== "shutdown") await removeSandbox();
  },

  onReload: setScriptTimeout,

  before: async () => {
    await setScriptTimeout();
    // The webview's first paint can lag slightly behind session creation;
    // without this, the very first interaction can hit a not-yet-painted
    // window and fail with "element click intercepted".
    await browser.waitUntil(
      async () => (await browser.execute(() => document.readyState)) === "complete",
      { timeout: 10000, timeoutMsg: "app document never reached readyState=complete" },
    );
    await browser.pause(500);
    if (screenshotsEnabled()) {
      await browser.setWindowSize(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);
      await browser.pause(300);
      if (SCREENSHOT_ZOOM !== 100) await zoomTo(SCREENSHOT_ZOOM);
    }
  },
};
