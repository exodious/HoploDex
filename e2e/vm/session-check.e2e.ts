import path from "node:path";
import { detachedLauncher, leaveAppRunning, relaunchApp } from "../support/app";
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
 * The VMs' session check (#36): a real screen lock, log out or shutdown, which
 * only a test VM may have, since unlocking needs the password at the lock
 * screen and a log out or shutdown ends every app. A script on the host runs
 * this file once per run, HOPLODEX_E2E_SESSION_CHECK naming it, and gets the
 * desktop back between them:
 *
 * - **macOS** (`scripts/tart-vm.sh session-check`): `lock`, then `after-lock`
 *   once it has restarted the VM, then `logout` and `after-logout` the same way.
 * - **Windows** (`scripts/proxmox-vm.sh session-check windows`): `shutdown`,
 *   then `after-shutdown` once Proxmox has started the VM again, then `logout`
 *   (a sign-out) and `after-logout`. The script shuts the VM down or signs the
 *   user out from inside, after the run has ended.
 * - **Linux** (`scripts/proxmox-vm.sh session-check linux`): `lock` and
 *   `after-lock` (the script unlocks the screen between them), `sleep` (which
 *   suspends the VM and waits for the script to wake it through Proxmox) and
 *   `after-sleep`, then `shutdown` and `logout` as on Windows, with the app on
 *   the user's GNOME desktop.
 *
 * The first run of each pair leaves the app's unsaved input to the real event,
 * and the second opens the database again in the same sandbox
 * (support/sandbox.ts, SESSION_CHECK_SANDBOX) and resumes it.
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
  logout: "typed before the real log out",
  shutdown: "typed before the real shutdown",
  sleep: "typed before the real sleep",
};
type SessionEvent = keyof typeof NOTES;

/** Where each event's runs go: the platforms a session check script covers it on. */
const PLATFORMS: Record<SessionEvent, NodeJS.Platform[]> = {
  lock: ["darwin", "linux"],
  logout: ["darwin", "win32", "linux"],
  shutdown: ["win32", "linux"],
  sleep: ["linux"],
};
/** A real screen lock: Control-Command-Q on macOS, logind's on Linux. */
const screen = process.platform === "linux" ? linuxSession : macInput;
const event = run.replace(/^after-/, "") as SessionEvent;

/** Creates the database with a record and leaves `notes` typed into its edit
 * form, unsaved, with the lock at a screen lock on. */
async function startEditing(notes: string) {
  await waitForChooser();
  await createDatabase({ folder, name: NAME });
  await addFirearm(firearm);
  await invokeCommand("update_lock_settings", {
    idleEnabled: true,
    idleMinutes: 240,
    onScreenLock: true,
  });
  await editNotes(notes);
}

describe("003 US6 - Lock the Application When I Step Away", () => {
  before(function () {
    if (!PLATFORMS[event].includes(process.platform)) this.skip();
  });

  if (run === "lock") {
    it("locks at a real screen lock, keeping unsaved input (003 US6-4d, FR-038)", async () => {
      await startEditing(NOTES.lock);
      expect(screen.screenIsLocked()).toBe(false);

      screen.lockScreen();
      await browser.waitUntil(() => screen.screenIsLocked(), {
        timeout: 10000,
        timeoutMsg: "the screen didn't lock",
      });
      // A locked screen gives the page no frames, so settle() would never
      // return: the page is only read until the VM's restart (or, on Linux,
      // the script's unlock).
      await browser.waitUntil(() => chooserSays(`HoploDex locked “${NAME}”.`), {
        timeout: 10000,
        timeoutMsg: "the app didn't lock at the real screen lock",
      });
      // The session's end kills the app, so only what the lock wrote is kept.
    });
  }

  if (run === "sleep") {
    it("locks at a real sleep, keeping unsaved input (003 US6-4a)", async function () {
      // Asleep until the script's resume, which it gives a few minutes.
      this.timeout(10 * 60 * 1000);
      await startEditing(NOTES.sleep);
      linuxSession.suspend();
      // The page is only read until the run after: GNOME locks the screen as
      // it sleeps, and a locked screen gives the page no frames.
      await browser.waitUntil(() => chooserSays(`HoploDex locked “${NAME}”.`), {
        timeout: 8 * 60 * 1000,
        interval: 2000,
        timeoutMsg: "the app didn't lock at the real sleep",
      });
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

  if (run.startsWith("after-")) {
    const title = {
      lock: "opens with the input the real screen lock kept (003 US6-4d, US6-6)",
      logout: "opens with the input the real log out kept (003 US6-6a)",
      shutdown: "opens with the input the real shutdown kept (003 US6-6a)",
      sleep: "opens with the input the real sleep kept (003 US6-4a, US6-6)",
    }[event];
    it(title, async () => {
      await waitForChooser();
      expect(await selectedChooserRow()).toBe(NAME);
      await submitPassphrase(E2E_PASSPHRASE);
      expect(await dialogTitled("Unsaved changes to Lockable One (edit)")).toContain(
        "Your changes were kept.",
      );
      await clickButton("Resume editing");
      await dialogTitled(`Edit ${firearm.make} ${firearm.model}`);
      expect(await fieldValue("Notes")).toBe(NOTES[event]);
    });
  }
});
