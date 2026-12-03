import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { crashLinesIn, detachedLauncher, leaveAppRunning, relaunchApp } from "../support/app";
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
 * which only the macOS VM may have, since they lock or end the whole session.
 * `scripts/tart-vm.sh session-check` runs this file three times,
 * HOPLODEX_E2E_SESSION_CHECK naming the run, and types the test user's
 * password into the VM over VNC to unlock the screen or log back in:
 * `lock` leaves the app's unsaved input to a real screen lock and goes on
 * after the unlock; `logout` leaves it to a real log out, which ends the run,
 * and `after-logout` opens the database again in the same sandbox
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

/** The crash reports macOS wrote for the app since `since` (ms): one for a
 * fault or an abort, which can end it with no crash line in its log. */
function crashReportsSince(since: number): string[] {
  const dir = path.join(os.homedir(), "Library/Logs/DiagnosticReports");
  if (!fs.existsSync(dir)) return [];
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

describe("003 US6 - Lock the Application When I Step Away", () => {
  before(function () {
    if (process.platform !== "darwin") this.skip();
  });

  if (run === "lock") {
    it("locks at a real screen lock, keeping unsaved input, and opens nothing at the unlock (003 US6-4d, US6-6, FR-033, FR-038)", async function () {
      // Beyond the wait for the unlock below.
      this.timeout(180000);
      await startEditing(NOTES.lock);
      expect(screenIsLocked()).toBe(false);

      lockScreen();
      await browser.waitUntil(() => screenIsLocked(), {
        timeout: 10000,
        timeoutMsg: "Control-Command-Q didn't lock the screen",
      });
      // A locked screen gives the page no frames, so settle() would never
      // return: the page is only read until the unlock.
      await browser.waitUntil(() => chooserSays(`HoploDex locked “${NAME}”.`), {
        timeout: 10000,
        timeoutMsg: "the app didn't lock at the real screen lock",
      });
      // session-check types the password at the lock screen once this is there.
      fs.writeFileSync(path.join(sandboxPath()!, "locked"), "");
      await browser.waitUntil(() => !screenIsLocked(), {
        timeout: 120000,
        interval: 1000,
        timeoutMsg: "the screen wasn't unlocked (session-check types the password over VNC)",
      });

      // The unlock opens nothing: the chooser still says the app locked.
      await waitForChooser();
      expect(await chooserSays(`HoploDex locked “${NAME}”.`)).toBe(true);
      expect(await selectedChooserRow()).toBe(NAME);
      expect(await browser.execute(() => document.querySelectorAll('[role="dialog"]').length)).toBe(
        0,
      );
      await resumeKept(NOTES.lock);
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

  if (run === "after-logout") {
    it("opens with the input the real log out kept, the app having logged no crash (003 US6-6a)", async () => {
      const log = path.join(sandboxPath()!, "app.log");
      expect(crashLinesIn(fs.readFileSync(log, "utf-8"))).toEqual([]);
      expect(crashReportsSince(fs.statSync(log).birthtimeMs)).toEqual([]);
      await waitForChooser();
      expect(await selectedChooserRow()).toBe(NAME);
      await resumeKept(NOTES.logout);
    });
  }
});
