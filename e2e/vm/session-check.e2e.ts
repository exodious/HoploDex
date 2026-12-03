import path from "node:path";
import { detachedLauncher, leaveAppRunning, relaunchApp } from "../support/app";
import { lockScreen, logOutAfter, screenIsLocked } from "../support/macInput";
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
 * The macOS VM's session check (#36): a real screen lock and a real log out,
 * which only the macOS VM may have, since unlocking needs the password at the
 * lock screen and a log out ends every app. `scripts/tart-vm.sh session-check`
 * runs this file four times, HOPLODEX_E2E_SESSION_CHECK naming the run:
 * `lock`, then `after-lock` once it has restarted the VM, then `logout` and
 * `after-logout` the same way. The first run of each pair leaves the app's
 * unsaved input to the real event, and the second opens the database again in
 * the same sandbox (support/sandbox.ts, SESSION_CHECK_SANDBOX) and resumes it.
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
};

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
    if (process.platform !== "darwin") this.skip();
  });

  if (run === "lock") {
    it("locks at a real screen lock, keeping unsaved input (003 US6-4d, FR-038)", async () => {
      await startEditing(NOTES.lock);
      expect(screenIsLocked()).toBe(false);

      lockScreen();
      await browser.waitUntil(() => screenIsLocked(), {
        timeout: 10000,
        timeoutMsg: "Control-Command-Q didn't lock the screen",
      });
      // A locked screen gives the page no frames, so settle() would never
      // return: the page is only read until the VM's restart.
      await browser.waitUntil(() => chooserSays(`HoploDex locked “${NAME}”.`), {
        timeout: 10000,
        timeoutMsg: "the app didn't lock at the real screen lock",
      });
      // The session's end kills the app, so only what the lock wrote is kept.
    });
  }

  if (run === "logout") {
    it("is left editing for a real log out (003 US6-6a, FR-039)", async () => {
      const sandbox = sandboxPath()!;
      // An app that outlives this run, for loginwindow to quit.
      await relaunchApp(detachedLauncher(path.join(sandbox, "app.log")));
      await browser.waitUntil(
        async () => (await browser.execute(() => document.readyState)) === "complete",
        { timeout: 10000, timeoutMsg: "the relaunched app never finished loading" },
      );
      await startEditing(NOTES.logout);
      leaveAppRunning();
      // The wdio launcher is this worker's parent.
      logOutAfter(process.ppid, path.join(sandbox, "logout.log"));
    });
  }

  if (run === "after-lock" || run === "after-logout") {
    const event = run === "after-lock" ? "lock" : "logout";
    const title =
      event === "lock"
        ? "opens with the input the real screen lock kept (003 US6-4d, US6-6)"
        : "opens with the input the real log out kept (003 US6-6a)";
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
