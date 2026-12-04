import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { crashLinesIn, detachedLauncher, leaveAppRunning, relaunchApp } from "../support/app";
import * as linuxSession from "../support/linuxSession";
import * as macInput from "../support/macInput";
import { sandboxPath, sessionCheckRun } from "../support/sandbox";
import {
  E2E_PASSPHRASE,
  addFirearm,
  browser,
  chooserSays,
  clickButton,
  createDatabase,
  dialogTitled,
  editNotes,
  expect,
  fieldValue,
  invokeCommand,
  scratchDocuments,
  selectedChooserRow,
  submitPassphrase,
  waitForChooser,
} from "../support/ui";

/**
 * The VMs' session check (#36): a real screen lock, sleep, log out or
 * shutdown, which only a test VM may have, since they lock or end the whole
 * session. A script on the host runs this file once per run,
 * HOPLODEX_E2E_SESSION_CHECK naming it, and gets the desktop back between
 * them:
 *
 * - **macOS** (`scripts/tart-vm.sh session-check`): `lock`, `logout` and
 *   `after-logout`; the script types the test user's password into the VM over
 *   VNC to unlock the screen or log back in.
 * - **Windows** (`scripts/proxmox-vm.sh session-check windows`): `shutdown` and
 *   `after-shutdown` once Proxmox has started the VM again, then `logout` (a
 *   sign-out) and `after-logout` once the script has signed the user back in.
 *   The script shuts the VM down or signs the user out from inside, after the
 *   run has ended.
 * - **Linux** (`scripts/proxmox-vm.sh session-check linux`): `lock`, `sleep`
 *   (which suspends the VM and waits for the script to wake it through Proxmox
 *   and unlock the screen), then `shutdown` and `logout` as on Windows, with the
 *   app on the user's GNOME desktop.
 *
 * `lock` and `sleep` leave the app's unsaved input to the real event and go on
 * after the unlock. `logout` and `shutdown` leave it to an event that ends the
 * run, and their `after-` run opens the database again in the same sandbox
 * (support/sandbox.ts, SESSION_CHECK_SANDBOX) once the user is back.
 * `locking.e2e.ts` covers the same stories with the notices sent to the app.
 */

const run = sessionCheckRun();
const folder = `${scratchDocuments()}/Session check`;
const NAME = "Session check";
const firearm = {
  make: "Lockable",
  model: "One",
  caliber: "9mm",
  type: "Handgun" as const,
  serial: "LK-1",
};
const NOTES = {
  lock: "typed before the real screen lock",
  sleep: "typed before the real sleep",
  logout: "typed before the real log out",
  shutdown: "typed before the real shutdown",
};
type SessionEvent = keyof typeof NOTES;

/** Where each event's runs go: the platforms a session check script covers it on. */
const PLATFORMS: Record<SessionEvent, NodeJS.Platform[]> = {
  lock: ["darwin", "linux"],
  sleep: ["linux"],
  logout: ["darwin", "win32", "linux"],
  shutdown: ["win32", "linux"],
};
/** A real screen lock: Control-Command-Q on macOS, logind's on Linux. */
const screen = process.platform === "linux" ? linuxSession : macInput;
const event = run.replace(/^after-/, "") as SessionEvent;

/** Creates the database with a record and leaves `notes` typed into its edit
 * form, unsaved, with the idle lock on and the lock at a screen lock as
 * `onScreenLock` says. */
async function startEditing(notes: string, onScreenLock = true) {
  await waitForChooser();
  await createDatabase({ folder, name: NAME });
  await addFirearm(firearm);
  await invokeCommand("update_lock_settings", {
    idleEnabled: true,
    idleMinutes: 240,
    onScreenLock,
  });
  await editNotes(notes);
}

/** The crash reports macOS wrote for the app since `since` (ms): one for a
 * fault or an abort, which can end it with no crash line in its log. None
 * elsewhere. */
function crashReportsSince(since: number): string[] {
  const dir = path.join(os.homedir(), "Library/Logs/DiagnosticReports");
  if (process.platform !== "darwin" || !fs.existsSync(dir)) return [];
  return fs
    .readdirSync(dir)
    .filter((name) => /^hoplodex-.*\.ips$/.test(name))
    .filter((name) => fs.statSync(path.join(dir, name)).mtimeMs > since);
}

/** Opens the database and resumes the input the app kept as pending changes. */
async function resumeKept(notes: string) {
  await submitPassphrase(E2E_PASSPHRASE);
  expect(await dialogTitled("Unsaved changes to Lockable One (edit)")).toContain(
    "Your changes were kept.",
  );
  await clickButton("Resume editing");
  await dialogTitled(`Edit ${firearm.make} ${firearm.model}`);
  expect(await fieldValue("Notes")).toBe(notes);
}

/** After a real screen lock or sleep: once the screen is unlocked, the app has
 * opened nothing, and it resumes what it kept. */
async function afterTheUnlock(notes: string, timeout: number) {
  await browser.waitUntil(() => !screen.screenIsLocked(), {
    timeout,
    interval: 1000,
    timeoutMsg: "the screen wasn't unlocked (session-check unlocks it)",
  });
  // The unlock opens nothing: the chooser still says the app locked.
  await waitForChooser();
  expect(await chooserSays(`HoploDex locked “${NAME}”.`)).toBe(true);
  expect(await selectedChooserRow()).toBe(NAME);
  expect(await browser.execute(() => document.querySelectorAll('[role="dialog"]').length)).toBe(0);
  await resumeKept(notes);
}

describe("003 US6 - Lock the Application When I Step Away", () => {
  before(function () {
    if (!PLATFORMS[event].includes(process.platform)) this.skip();
  });

  if (run === "lock") {
    it("locks at a real screen lock, keeping unsaved input, and opens nothing at the unlock (003 US6-4d, US6-6, FR-033, FR-038)", async function () {
      // Beyond the wait for the unlock below.
      this.timeout(180000);
      await startEditing(NOTES.lock);
      expect(screen.screenIsLocked()).toBe(false);

      screen.lockScreen();
      await browser.waitUntil(() => screen.screenIsLocked(), {
        timeout: 10000,
        timeoutMsg: "the screen didn't lock",
      });
      // A locked screen gives the page no frames, so settle() would never
      // return: the page is only read until the unlock.
      await browser.waitUntil(() => chooserSays(`HoploDex locked “${NAME}”.`), {
        timeout: 10000,
        timeoutMsg: "the app didn't lock at the real screen lock",
      });
      // On macOS, session-check types the password at the lock screen once this
      // is there; on Linux, logind unlocks it, as GNOME's lock screen would.
      fs.writeFileSync(path.join(sandboxPath()!, "locked"), "");
      if (process.platform === "linux") linuxSession.unlockScreen();
      await afterTheUnlock(NOTES.lock, 120000);
    });
  }

  if (run === "sleep") {
    it("locks at a real sleep, keeping unsaved input, and opens nothing at the unlock (003 US6-4a, US6-6)", async function () {
      // Asleep until the script's resume, which it gives a few minutes.
      this.timeout(12 * 60 * 1000);
      // GNOME locks the screen before the VM sleeps: with the lock at a screen
      // lock off, only the lock at sleep (003 FR-037) can lock the app.
      await startEditing(NOTES.sleep, false);
      linuxSession.suspend();
      // GNOME locks the screen as the VM sleeps, and a locked screen gives the
      // page no frames: the page is only read until the script's unlock.
      await browser.waitUntil(() => chooserSays(`HoploDex locked “${NAME}”.`), {
        timeout: 8 * 60 * 1000,
        interval: 2000,
        timeoutMsg: "the app didn't lock at the real sleep",
      });
      await afterTheUnlock(NOTES.sleep, 3 * 60 * 1000);
    });
  }

  if (run === "logout" || run === "shutdown") {
    const title =
      run === "logout"
        ? "is left editing for a real log out (003 US6-6a, FR-039)"
        : "is left editing for a real shutdown (003 US6-6a, FR-039)";
    it(title, async () => {
      const sandbox = sandboxPath()!;
      // An app that outlives this run, for the session's end to quit.
      await relaunchApp(detachedLauncher(path.join(sandbox, "app.log")));
      await browser.waitUntil(
        async () => (await browser.execute(() => document.readyState)) === "complete",
        { timeout: 10000, timeoutMsg: "the relaunched app never finished loading" },
      );
      await startEditing(NOTES[run]);
      leaveAppRunning();
      // On macOS the log out is asked for here, for once the run has ended (the
      // wdio launcher is this worker's parent); on Windows and Linux the script
      // ends the session itself once the run has ended.
      if (process.platform === "darwin") {
        macInput.logOutAfter(process.ppid, path.join(sandbox, "logout.log"));
      }
    });
  }

  if (run === "after-logout" || run === "after-shutdown") {
    const title =
      run === "after-logout"
        ? "opens with the input the real log out kept, the app having logged no crash (003 US6-6a)"
        : "opens with the input the real shutdown kept, the app having logged no crash (003 US6-6a)";
    it(title, async () => {
      const log = path.join(sandboxPath()!, "app.log");
      expect(crashLinesIn(fs.readFileSync(log, "utf-8"))).toEqual([]);
      expect(crashReportsSince(fs.statSync(log).birthtimeMs)).toEqual([]);
      await waitForChooser();
      expect(await selectedChooserRow()).toBe(NAME);
      await resumeKept(NOTES[event]);
    });
  }
});
