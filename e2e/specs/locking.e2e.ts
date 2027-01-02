import fs from "node:fs";
import path from "node:path";
import { appPid, killApp, relaunchApp, waitForAppToQuit } from "../support/app";
import { logMark, waitForLog } from "../support/dialogInput";
import { sendLogOutQuitEvent, skipWithoutMacInput } from "../support/macInput";
import {
  addLogindSession,
  emitActiveChanged,
  emitPrepareForShutdown,
  emitPrepareForSleep,
  emitSessionLock,
  holdsInhibitor,
  removeLogindSession,
  setLockedHint,
  startScreenSavers,
  stopScreenSavers,
} from "../support/osEvents";
import { repoRoot } from "../support/build";
import { HANG, backdateBackup, openListedBackup } from "../support/restore";
import { auditBar, selectionBox, selectionStatus } from "../support/review";
import { realKey, skipWithoutRealInput } from "../support/realInput";
import { copyReleaseFixture, sandboxPath, seedCollection } from "../support/sandbox";
import {
  canSendSystemNotice,
  sendSystemNotice,
  skipWithoutSystemNotices,
} from "../support/systemNotices";
import {
  $,
  $$,
  E2E_PASSPHRASE,
  addFirearm,
  answerPassphrase,
  clickEl,
  attachFile,
  browser,
  choose,
  chooseFolder,
  chooseMenuItem,
  clickButton,
  chooserSays,
  confirmTakeOver,
  answerPhotoStorage,
  createDatabase,
  dialogTitled,
  editNotes,
  expect,
  fieldValue,
  fill,
  goTo,
  invokeCommand,
  isFieldDisabled,
  listedNames,
  openFirearm,
  passphraseLog,
  scratchDocuments,
  selectChooserRow,
  selectOption,
  selectedChooserRow,
  settle,
  submitPassphrase,
  switchDatabase,
  toggle,
  unlock,
  waitForChooser,
  waitForCollection,
  windowIsFullScreen,
} from "../support/ui";

/**
 * End-to-end coverage of 003 US6 against the real built app: "lock now" with
 * Ctrl+L while a form has unsaved input and the pending changes resumed at the
 * next open, and the idle lock.
 */

const folder = `${scratchDocuments()}/Locking`;
const firearm = {
  make: "Lockable",
  model: "One",
  caliber: "9mm",
  type: "Handgun" as const,
  serial: "LK-1",
};
const LABEL = "Lockable One (edit)";
// A valid 20x20 PNG, which the backend really decodes.
const SAMPLE_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAABQAAAAUCAIAAAAC64paAAAAGUlEQVR42mNgaPhPPhrVPKp5VPOo5oHVDADApFaPDOtbFgAAAABJRU5ErkJggg==";

/** Presses Ctrl+L on whatever has focus, as the user would. */
async function pressLockShortcut() {
  await browser.execute(() => {
    const target = document.activeElement ?? document.body;
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: "l", ctrlKey: true, bubbles: true, cancelable: true }),
    );
  });
}

function pendingQuestion(): Promise<string> {
  return dialogTitled(`Unsaved changes to ${LABEL}`);
}

// The OS's notices (003 FR-007, FR-037 to FR-039) come from stand-ins for
// logind and the screen savers on private buses, which wdio.conf.ts starts for
// this file on Linux only (support/osEvents.ts).
const NOTICES = "Notices";
const noticed = {
  make: "Noticed",
  model: "One",
  caliber: "9mm",
  type: "Handgun" as const,
  serial: "NT-1",
};
const SCREEN_LOCK = "Lock when the computer's screen locks";

/** Skips a test of the OS's notices where nothing stands in for them. */
function skipWithoutOsEvents(context: Mocha.Context) {
  if (process.platform !== "linux") context.skip();
}

/** Waits for the chooser that a notice's lock shows, saying it locked. */
async function waitForNoticeLock(what: string) {
  await browser.waitUntil(() => $(".hd-chooser__title").isExisting(), {
    timeout: 10000,
    timeoutMsg: `${what} never locked the database`,
  });
  await waitForChooser();
  expect(await chooserSays(`HoploDex locked “${NOTICES}”.`)).toBe(true);
}

/** At the open after a lock: the pending changes of the noticed firearm's edit
 * form are offered, resumed with `notes`, then discarded. */
async function resumeNoticedNotes(notes: string) {
  expect(
    await dialogTitled(`Unsaved changes to ${noticed.make} ${noticed.model} (edit)`),
  ).toContain("Your changes were kept.");
  await clickButton("Resume editing");
  await dialogTitled(`Edit ${noticed.make} ${noticed.model}`);
  expect(await fieldValue("Notes")).toBe(notes);
  await clickButton("Cancel");
  await $('[role="alertdialog"]*=Discard changes?').waitForExist({ timeout: 5000 });
  await clickButton("Discard");
  await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });
}

// 043: locking is a setting of this computer. Stories 1 and 2 come first in the
// file, so the sandbox's settings file is still without lock settings: the
// defaults apply. Stories 3 and 4 are at its end, since they rewrite that file.
const idleLock = (name: string, minutes: number) =>
  `HoploDex locked “${name}” after ${minutes} ${minutes === 1 ? "minute" : "minutes"} without use.`;

/** Opens the database the last test left, if a lock has put the chooser up. */
async function openLeftDatabase() {
  if (await $(".hd-chooser__title").isExisting()) await unlock(E2E_PASSPHRASE);
}

/** Whether the labeled checkbox of the open dialog is checked. */
async function isChecked(label: string): Promise<boolean> {
  return browser.execute((label: string) => {
    const labelEl = [...document.querySelectorAll<HTMLLabelElement>('[role="dialog"] label')].find(
      (l) => l.textContent?.trim() === label,
    );
    const box = labelEl && document.getElementById(labelEl.htmlFor);
    if (box instanceof HTMLInputElement) return box.checked;
    return box?.getAttribute("aria-checked") === "true";
  }, label);
}

describe("043 US1 - A Computer Locks Safely Without Being Set Up", () => {
  const NAME = "Default A";

  it("locks after 10 minutes without use, with nothing set (043 US1-1)", async () => {
    await createDatabase({ folder, name: NAME });
    // 10 minutes are 30 seconds here, with the idle minute scaled to 3 seconds.
    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 60000,
      interval: 500,
      timeoutMsg: "the default idle lock never locked",
    });
    expect(await chooserSays(idleLock(NAME, 10))).toBe(true);
  });

  it("locks at a sleep, with nothing set (043 US1-2)", async function () {
    if (process.platform !== "linux") skipWithoutSystemNotices(this, "sleep", "wake");
    await openLeftDatabase();
    if (process.platform === "linux") emitPrepareForSleep(true);
    else sendSystemNotice("sleep");
    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 10000,
      timeoutMsg: "the sleep never locked the database",
    });
    await waitForChooser();
    expect(await chooserSays(`HoploDex locked “${NAME}”.`)).toBe(true);
    if (process.platform === "linux") {
      emitPrepareForSleep(false);
      await browser.waitUntil(() => holdsInhibitor("sleep"), {
        timeout: 10000,
        timeoutMsg: "the sleep inhibitor was not taken again after waking",
      });
    } else sendSystemNotice("wake");
  });

  it("has the screen-lock choice on and locks when the screen does, where the OS reports it, and shows it unavailable where not (043 US1-3, US1-4)", async function () {
    await openLeftDatabase();
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    const available = !(await isFieldDisabled(SCREEN_LOCK));
    const checked = await isChecked(SCREEN_LOCK);
    const reason = (
      await browser.execute(() => document.querySelector('[role="dialog"]')?.textContent ?? "")
    ).includes("Not available: this computer doesn't tell applications when the screen locks.");
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });

    if (!available) {
      expect(checked).toBe(false);
      expect(reason).toBe(true);
      return;
    }
    expect(checked).toBe(true);
    // shortcut: macOS can't send the notices in every setup, so the lock itself is
    // not driven there; Rust covers it (lock_per_computer_test.rs).
    if (process.platform !== "linux" && !canSendSystemNotice("screenLocked")) return;
    if (process.platform === "linux") emitSessionLock(true);
    else sendSystemNotice("screenLocked");
    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 10000,
      timeoutMsg: "the screen lock never locked the database",
    });
    await waitForChooser();
    expect(await chooserSays(`HoploDex locked “${NAME}”.`)).toBe(true);
    if (process.platform === "linux") emitSessionLock(false);
    else sendSystemNotice("screenUnlocked");
  });
});

describe("043 US2 - Choose How This Computer Locks, For Every Database", () => {
  /** Chooses the idle time in Database settings, which saves it as it is chosen. */
  async function chooseIdleTime(label: string) {
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await selectOption("After", label);
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });
  }

  it("applies the time chosen in one database to another, saved as it is chosen (043 US2-1, US2-5)", async () => {
    await openLeftDatabase();
    await chooseIdleTime("2 minutes");
    await pressLockShortcut();
    await waitForChooser();
    await createDatabase({ folder, name: "Default B" });
    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 30000,
      interval: 500,
      timeoutMsg: "the 2 minutes chosen in the other database never applied",
    });
    expect(await chooserSays(idleLock("Default B", 2))).toBe(true);

    // Leave the computer as the stories after this one expect it.
    await unlock(E2E_PASSPHRASE);
    await chooseIdleTime("10 minutes");
    await pressLockShortcut();
    await waitForChooser();
  });
});

describe("003 US6 - Lock the Application When I Step Away (was us9-locking)", () => {
  // One journey for the story: lock with Ctrl+L while a form has unsaved input,
  // then resume it at the next open (003 US6-1, US6-2, US6-6 and US6-7). What the
  // chooser says after a lock (the notice, the selected row), discarding the
  // changes and closing from the dialog are covered below the E2E level.
  it("locks with Ctrl+L while a firearm is being edited, leaving nothing from the collection, and resumes the exact input at the next open", async () => {
    await createDatabase({ folder, name: "Locked" });
    await answerPhotoStorage();
    await addFirearm(firearm);
    await editNotes("typed before the lock");

    await pressLockShortcut();
    await waitForChooser();

    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
    const text = await browser.execute(() => document.body.textContent ?? "");
    expect(text).not.toContain("typed before the lock");
    expect(text).not.toContain("LK-1");

    await submitPassphrase(E2E_PASSPHRASE);

    expect(await pendingQuestion()).toContain("Your changes were kept.");
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
    await clickButton("Resume editing");

    await dialogTitled(`Edit ${firearm.make} ${firearm.model}`);
    expect(await fieldValue("Notes")).toBe("typed before the lock");

    // Leave the form so the next test finds the collection. It holds unsaved
    // input, so Cancel asks first (014 FR-021a).
    await clickButton("Cancel");
    await $('[role="alertdialog"]*=Discard changes?').waitForExist({ timeout: 5000 });
    await clickButton("Discard");
    await browser.waitUntil(async () => !(await $('[role="dialog"]').isExisting()), {
      timeout: 5000,
      timeoutMsg: "the edit form never closed",
    });
  });

  it("014 US4: resumes with the same fields marked, and keeps nothing once they are reverted (014 US4-2 to US4-4, US4-8)", async () => {
    // The database and firearm of the journey above, whose record page is open.
    await editNotes("marked across a lock");
    await pressLockShortcut();
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);
    await pendingQuestion();
    await clickButton("Resume editing");
    const form = await dialogTitled(`Edit ${firearm.make} ${firearm.model}`);

    // Notes, and only Notes, differs from what is saved; Save is available.
    expect(form.match(/Changed/g)).toHaveLength(1);
    const save = await $('[role="dialog"] button[type="submit"]');
    expect(await save.getAttribute("aria-disabled")).toBeNull();

    // Escape asks before dropping the change; Keep editing keeps it.
    await browser.execute(() =>
      document.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      ),
    );
    await $('[role="alertdialog"]*=Discard changes?').waitForExist({ timeout: 5000 });
    await clickButton("Keep editing");
    expect(await fieldValue("Notes")).toBe("marked across a lock");

    // Reverting the last change leaves nothing unsaved: Save says so, and the
    // next lock keeps nothing, so the next open goes straight to the collection.
    await browser.execute(() =>
      document.querySelector<HTMLElement>('[aria-label^="Revert Notes to"]')?.click(),
    );
    await browser.waitUntil(async () => (await save.getAttribute("aria-disabled")) === "true", {
      timeout: 5000,
      timeoutMsg: "Save never said there was nothing to save",
    });
    await browser.execute(() => window.dispatchEvent(new Event("blur")));
    await pressLockShortcut();
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);
    await $('nav[aria-label="Sections"]').waitForExist({ timeout: 10000 });
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
  });

  it("locks after the idle duration set in its settings", async () => {
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    // 043 FR-010: saved as it is chosen, so Cancel only closes the dialog.
    await selectOption("After", "1 minute");
    await clickButton("Cancel");
    await browser.waitUntil(async () => !(await $('[role="dialog"]').isExisting()), {
      timeout: 5000,
      timeoutMsg: "the settings never closed",
    });

    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 20000,
      interval: 500,
      timeoutMsg: "the idle lock never locked",
    });

    expect(await chooserSays("HoploDex locked “Locked” after 1 minute without use.")).toBe(true);
  });

  // 030 US1-13, FR-010, FR-022: a slideshow nobody touches locks as anything
  // does, and leaves neither a photo nor the full screen it started.
  it("locks during a slideshow, and ends its full screen", async () => {
    const idleAfter = (idleMinutes: number) =>
      invokeCommand("update_lock_settings", {
        idleMinutes,
        onScreenLock: false,
      });
    // The idle lock above left the chooser, and its one minute (3 s here).
    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    await idleAfter(30);
    await openFirearm("Lockable One");
    await attachFile('input[aria-label="Add photos"]', {
      name: "photo.png",
      type: "image/png",
      base64: SAMPLE_PNG_BASE64,
    });
    await $(".hd-photo").waitForExist({ timeout: 8000 });
    await goTo("Collection");
    await clickButton("Slideshow");
    await $("img[data-photo]").waitForExist({ timeout: 8000 });
    await browser.keys(["f"]);
    await browser.waitUntil(windowIsFullScreen, {
      timeoutMsg: "the window never entered full screen",
    });
    await idleAfter(1);

    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 20000,
      interval: 500,
      timeoutMsg: "the idle lock never locked during the slideshow",
    });

    await expect($(".hd-show")).not.toExist();
    await expect($$("img[data-photo]")).toBeElementsArrayOfSize(0);
    await browser.waitUntil(async () => !(await windowIsFullScreen()), {
      timeoutMsg: "the window stayed in full screen after the lock",
    });
  });

  // 036 US3-4, FR-004: a run is held only while the database is open. After a
  // lock the button reads Audit, and what was marked is passed over.
  it("036 US3-4: a lock lets go of the audit, and a new run passes over what was marked", async () => {
    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    await invokeCommand("update_lock_settings", {
      idleMinutes: 30,
      onScreenLock: false,
    });
    for (const model of ["Two", "Three"]) {
      await goTo("Collection");
      await addFirearm({ ...firearm, model, serial: `LK-${model}` });
    }
    await goTo("Collection");
    await clickButton("Audit");
    await $(".hd-audit-bar").waitForExist();
    expect((await auditBar()).position).toBe("1 of 3");
    await clickButton("Mark verified & next");
    await browser.waitUntil(async () => (await auditBar()).position === "2 of 3");
    await clickButton("Mark verified & next");
    await browser.waitUntil(async () => (await auditBar()).position === "3 of 3");
    await clickButton("Close");

    await pressLockShortcut();
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    await goTo("Collection");

    await expect($("button*=Resume audit")).not.toExist();
    await clickButton("Audit");
    await $(".hd-audit-bar").waitForExist();
    // The two marked are steps, passed over, so the walk stands at the third.
    expect((await auditBar()).position).toBe("3 of 3");
    await clickButton("Close");

    // Leave what the next tests expect, as the slideshow's test did: the idle
    // lock at one minute, and the chooser showing.
    await invokeCommand("update_lock_settings", {
      idleMinutes: 1,
      onScreenLock: false,
    });
    await pressLockShortcut();
    await waitForChooser();
  });

  // 003 FR-039, #107: on macOS a log out, restart or shut down asks every
  // application to quit with the quit Apple Event and a reason. Canceling it
  // (as a user's Quit is, to ask about unsaved changes) cancels the log out.
  it("quits at once for a log out's quit event, keeping unsaved input as pending changes (macOS)", async function () {
    skipWithoutMacInput(this);
    // The idle lock above left the chooser.
    await submitPassphrase(E2E_PASSPHRASE);
    await $('nav[aria-label="Sections"]').waitForExist();
    // The open lands on the collection list, not on the record.
    await openFirearm(`${firearm.make} ${firearm.model}`);
    await editNotes("typed before the log out");

    // The quit loginwindow sends, to this process only.
    sendLogOutQuitEvent(appPid());
    // The process ends without the unsaved-changes question being answered.
    await waitForAppToQuit(15000);

    await relaunchApp();
    await browser.waitUntil(
      async () => (await browser.execute(() => document.readyState)) === "complete",
      { timeout: 10000, timeoutMsg: "the relaunched app never finished loading" },
    );
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);
    expect(await pendingQuestion()).toContain("Your changes were kept.");
    await clickButton("Resume editing");
    await dialogTitled(`Edit ${firearm.make} ${firearm.model}`);
    expect(await fieldValue("Notes")).toBe("typed before the log out");
    await clickButton("Cancel");
  });

  it("003 US6-4a, 003 FR-037, 003 FR-039: logind's PrepareForSleep locks at once, keeping a form's unsaved input, and lets go of the sleep inhibitor (Linux)", async function () {
    skipWithoutOsEvents(this);
    await waitForChooser();
    await createDatabase({ folder, name: NOTICES });
    // The idle time is too long to lock first.
    await invokeCommand("update_lock_settings", {
      idleMinutes: 30,
      onScreenLock: false,
    });
    await addFirearm(noticed);
    await editNotes("typed before the sleep");
    expect(holdsInhibitor("sleep")).toBe(true);

    emitPrepareForSleep(true);
    await waitForNoticeLock("PrepareForSleep");
    // The lock done, the app lets the sleep go ahead, and only the sleep.
    await browser.waitUntil(() => !holdsInhibitor("sleep"), {
      timeout: 10000,
      timeoutMsg: "the sleep inhibitor was never let go",
    });
    expect(holdsInhibitor("shutdown")).toBe(true);
    emitPrepareForSleep(false);
    await browser.waitUntil(() => holdsInhibitor("sleep"), {
      timeout: 10000,
      timeoutMsg: "the sleep inhibitor was not taken again after waking",
    });

    await submitPassphrase(E2E_PASSPHRASE);
    await resumeNoticedNotes("typed before the sleep");
  });

  it("003 US6-4d, 003 FR-038: with locking on a screen lock turned on, each way the OS reports one locks: logind's Lock signal, its LockedHint and the screen saver's ActiveChanged (Linux)", async function () {
    skipWithoutOsEvents(this);
    // The sleep journey above left the database open.
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    expect(await isFieldDisabled(SCREEN_LOCK)).toBe(false);
    await toggle(SCREEN_LOCK);
    // 043 FR-010: saved as it is chosen, so Cancel only closes the dialog.
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });

    const reports: [string, (locked: boolean) => void][] = [
      ["logind's Lock", emitSessionLock],
      ["logind's LockedHint", setLockedHint],
      ["the screen saver's ActiveChanged", (locked) => emitActiveChanged(locked)],
    ];
    for (const [what, report] of reports) {
      report(true);
      await waitForNoticeLock(what);
      report(false);
      await unlock(E2E_PASSPHRASE);
    }
  });

  it("003 US6-6a, 003 FR-039: logind's PrepareForShutdown ends the app, keeping the open form's input as pending changes for the next open (Linux)", async function () {
    skipWithoutOsEvents(this);
    // The screen-lock journey above left the database open.
    await openFirearm(`${noticed.make} ${noticed.model}`);
    await editNotes("typed before the shutdown");

    emitPrepareForShutdown(true);
    await waitForAppToQuit(20000);

    await relaunchApp();
    await submitPassphrase(E2E_PASSPHRASE);
    await resumeNoticedNotes("typed before the shutdown");
    await switchDatabase();
  });

  it("003 FR-007: a sleep or a screen lock takes the native passphrase dialog down, with nothing submitted (Linux)", async function () {
    skipWithoutOsEvents(this);
    // The real dialog, which waits for keys nobody presses (passphrase-dialog.e2e.ts).
    process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG = "native";
    try {
      await relaunchApp();
      const notices: [string, (starting: boolean) => void][] = [
        ["PrepareForSleep", emitPrepareForSleep],
        ["ActiveChanged", (active) => emitActiveChanged(active)],
      ];
      for (const [what, notice] of notices) {
        await waitForChooser();
        const mark = logMark();
        await $(".hd-db-row--selected button[type=submit]").click();
        await waitForLog(mark, (l) => "shown" in l, "the open dialog's field taking the focus");
        const shown = logMark();
        notice(true);
        await waitForLog(shown, (l) => "closed" in l, `${what} taking the dialog down`);
        notice(false);
        // Closed and nothing else: no answer reached the open.
        expect(passphraseLog().slice(shown)).toEqual([{ closed: true }]);
        expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
      }
    } finally {
      delete process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG;
      await relaunchApp();
    }
  });

  it("003 US6-4e, 003 FR-038: with no screen saver and no logind session, Database settings shows the screen-lock option unavailable (Linux)", async function () {
    skipWithoutOsEvents(this);
    await stopScreenSavers();
    removeLogindSession();
    try {
      await relaunchApp();
      await unlock(E2E_PASSPHRASE);
      await chooseMenuItem("button.hd-db-menu", "Database settings…");
      await $('[role="dialog"]').waitForExist();
      expect(await isFieldDisabled(SCREEN_LOCK)).toBe(true);
      expect(
        await browser.execute(() => document.querySelector('[role="dialog"]')?.textContent ?? ""),
      ).toContain("Not available: this computer doesn't tell applications when the screen locks.");
      await clickButton("Cancel");
      await switchDatabase();
    } finally {
      await startScreenSavers();
      addLogindSession();
      await relaunchApp();
    }
  });

  // 003 US6-4c: a sleep stops a backup, a restore, a passphrase change or a move
  // of backups, sent on Linux and Windows. On a test database each is over in
  // an instant, so the e2e build holds each copy for
  // HOPLODEX_E2E_COPY_DELAY_MS, or until it is stopped (services/backups.rs
  // `e2e_hold`), and the sleep is sent once the copy's file shows.
  describe("a sleep while an operation runs", () => {
    const STOPPED = "Interrupted";
    const stoppedFolder = path.join(scratchDocuments(), STOPPED);
    const stoppedBackups = path.join(stoppedFolder, "HoploDex backups");
    const elsewhere = path.join(scratchDocuments(), "Interrupted elsewhere");
    // The copy a restore or a passphrase change makes beside the database.
    const newCopy = path.join(stoppedFolder, `.${STOPPED}.hoplodex.new`);
    const kept = {
      make: "Kept",
      model: "One",
      caliber: "9mm",
      type: "Handgun" as const,
      serial: "ST-1",
    };
    // Held until the sleep stops it; the test fails long before it runs out.
    const UNTIL_STOPPED_MS = 60000;

    /** Relaunches the app with each copy held for `ms`, or not held. */
    async function relaunchHoldingCopies(ms?: number) {
      if (ms === undefined) delete process.env.HOPLODEX_E2E_COPY_DELAY_MS;
      else process.env.HOPLODEX_E2E_COPY_DELAY_MS = String(ms);
      await relaunchApp();
    }

    after(async () => {
      if (process.env.HOPLODEX_E2E_COPY_DELAY_MS !== undefined) await relaunchHoldingCopies();
    });

    /** The names in `dir` that `match`, sorted; none when it isn't there. */
    function filesIn(dir: string, match: (name: string) => boolean = () => true): string[] {
      return fs.existsSync(dir) ? fs.readdirSync(dir).filter(match).sort() : [];
    }

    const isBackup = (name: string) => name.endsWith(".hoplodex");
    const isPartial = (name: string) => name.endsWith(".partial");

    async function waitUntilStarted(started: () => boolean, what: string) {
      await browser.waitUntil(async () => started(), {
        timeout: 20000,
        interval: 50,
        timeoutMsg: `${what} never started`,
      });
    }

    /** Skips where no sleep can be sent: it runs on Linux (logind's stand-in)
     * and Windows (the window message), not on macOS, where a sleep can't be
     * posted from outside the app (systemNotices.ts). */
    function skipWithoutSleep(context: Mocha.Context) {
      if (process.platform !== "linux") skipWithoutSystemNotices(context, "sleep", "wake");
    }

    /** Sends the sleep, or the wake after it, as the OS does. */
    function sendSleep(asleep: boolean) {
      if (process.platform === "linux") emitPrepareForSleep(asleep);
      else sendSystemNotice(asleep ? "sleep" : "wake");
    }

    /** Sends the sleep, waits for the chooser to say what it stopped, and
     * sends the wake. */
    async function sleepStops(says: string) {
      sendSleep(true);
      try {
        await browser.waitUntil(async () => chooserSays(says), { timeout: 15000 });
      } catch {
        const shown = await browser.execute(() => document.body.innerText);
        throw new Error(`the chooser never said "${says}"; the page shows:\n${shown}`);
      }
      sendSleep(false);
    }

    /** Restores the backup listed first, through its confirmation. */
    async function restoreNewestBackup() {
      await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
      await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
      await settle();
      answerPassphrase(E2E_PASSPHRASE);
      await clickEl('[role="dialog"] button[type="submit"]');
      await $('[role="alertdialog"]').waitForExist({ timeout: 20000 });
      await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
    }

    it("003 US6-4c, 003 FR-037, 003 FR-027: a sleep during a close's backup stops it, leaves no partial backup and keeps the changes waiting for the next close (Linux, Windows)", async function () {
      skipWithoutSleep(this);
      await relaunchHoldingCopies(UNTIL_STOPPED_MS);
      await createDatabase({ folder: stoppedFolder, name: STOPPED });
      await addFirearm(kept);

      await chooseMenuItem("button.hd-db-menu", "Lock now", { settles: false });
      await waitUntilStarted(() => filesIn(stoppedBackups, isPartial).length > 0, "the backup");
      await sleepStops(
        `The computer went to sleep while a backup was running, so it was stopped. “${STOPPED}” is as it was before it started.`,
      );
      expect(filesIn(stoppedBackups)).toEqual([]);

      // The changes still wait: the next close backs them up.
      await relaunchHoldingCopies();
      await unlock(E2E_PASSPHRASE);
      await switchDatabase();
      expect(filesIn(stoppedBackups, isBackup)).toHaveLength(1);
    });

    it("003 US6-4c, 003 FR-037, 003 FR-028: a sleep during a restore stops it and leaves the database as it was (Linux, Windows)", async function () {
      skipWithoutSleep(this);
      // Closed, with one backup: the journey above.
      await relaunchHoldingCopies(UNTIL_STOPPED_MS);
      await unlock(E2E_PASSPHRASE);
      await addFirearm({ ...kept, make: "After", serial: "ST-2" });

      await restoreNewestBackup();
      await waitUntilStarted(() => fs.existsSync(newCopy), "the restore");
      await sleepStops(
        `The computer went to sleep while a restore was running, so it was stopped. “${STOPPED}” is as it was before it started.`,
      );
      expect(fs.existsSync(newCopy)).toBe(false);
      expect(filesIn(stoppedBackups, isBackup)).toHaveLength(1);

      await unlock(E2E_PASSPHRASE);
      await goTo("Collection");
      expect((await listedNames()).some((name) => name.includes("After"))).toBe(true);
    });

    it("003 US6-4c, 003 FR-037, 003 FR-016: a sleep during a passphrase change stops it, and the old passphrase still opens the database (Linux, Windows)", async function () {
      skipWithoutSleep(this);
      // Open, its copies still held: the journey above.
      answerPassphrase({
        current: E2E_PASSPHRASE,
        passphrase: "a different end to end passphrase",
      });
      await chooseMenuItem("button.hd-db-menu", "Change passphrase…", { settles: false });
      await waitUntilStarted(() => fs.existsSync(newCopy), "the passphrase change");
      await sleepStops(
        `The computer went to sleep while the passphrase change was running, so it was stopped. “${STOPPED}” is as it was before it started.`,
      );
      expect(fs.existsSync(newCopy)).toBe(false);
      await unlock(E2E_PASSPHRASE);
    });

    it("003 US6-4c, 003 FR-037, 003 FR-026: a sleep during a move of backups stops it between files, each backup whole at one location, and keeps the new location (Linux, Windows)", async function () {
      skipWithoutSleep(this);
      // A second backup: the "before restoring" one of a restore that finishes.
      await relaunchHoldingCopies();
      await unlock(E2E_PASSPHRASE);
      await restoreNewestBackup();
      await $('section[aria-label="Restored from a backup"]').waitForExist({ timeout: 20000 });
      const made = filesIn(stoppedBackups, isBackup);
      expect(made).toHaveLength(2);

      // Each file held long enough to send the sleep once the first has moved.
      await relaunchHoldingCopies(4000);
      await unlock(E2E_PASSPHRASE);
      fs.mkdirSync(elsewhere, { recursive: true });
      await chooseMenuItem("button.hd-db-menu", "Database settings…");
      await $('[role="dialog"]').waitForExist();
      await chooseFolder(elsewhere, "Change…");
      await clickButton("Save");
      await $("h2=Backups at the old location").waitForExist();
      await choose("Move them to the new location");
      await clickButton("Change location", { settles: false });
      await waitUntilStarted(() => filesIn(elsewhere, isBackup).length > 0, "the move");
      await sleepStops(
        `The computer went to sleep while the backups of “${STOPPED}” were being moved, so it was stopped. 1 is still in `,
      );
      // Oldest first: the first moved, the second still where it was.
      expect(filesIn(elsewhere)).toEqual([made[0]]);
      expect(filesIn(stoppedBackups)).toEqual([made[1]]);
      expect(await chooserSays("The new backup location is kept.")).toBe(true);
    });
  });
});

// 008 US4: changes a form this build doesn't know can't be resumed, but the
// database can be closed with them kept (008 contracts/ui.md §1). Each test
// seeds the human-testing collection afresh, whose "Shared collection" holds
// pending changes for the Beretta 92FS edit and is marked open on another
// computer.
const SHARED = "Shared collection";
const BERETTA_LABEL = "Beretta 92FS — edit";

/** The time limit of a test that reseeds: the seed alone has taken 110 s on a
 * slow CI runner. */
const SEED_TIMEOUT = 240000;

/** Replaces the sandbox's databases with a new seed, the pending changes of
 * "Shared collection" kept by `pendingFrom` when given (else by this build),
 * and starts the app on them. The app is stopped and the earlier seed's folder
 * removed first, since the seed won't write into one that exists. */
async function reseed(pendingFrom?: string) {
  await killApp();
  fs.rmSync(path.join(sandboxPath()!, "seed"), { recursive: true, force: true });
  seedCollection({ pendingFrom, linked: false });
  await relaunchApp();
}

/** Opens "Shared collection", taking it over from the other computer when
 * asked, and waits for the pending changes question. */
async function openSharedToPending(): Promise<string> {
  await waitForChooser();
  if ((await selectedChooserRow()) !== SHARED) await selectChooserRow(SHARED);
  await submitPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
  const takeOver = await $("button=Take over…");
  if (await takeOver.waitForExist({ timeout: 2000 }).catch(() => false)) {
    await confirmTakeOver(SHARED, process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
  }
  return dialogTitled(`Unsaved changes to ${BERETTA_LABEL}`);
}

/** The labels of the buttons in the open dialog's footer, in order. */
async function footerButtons(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[role="dialog"] .hd-dialog__footer button')].map(
      (button) => button.textContent?.trim() ?? "",
    ),
  );
}

describe("008 US4 - Pending Changes Kept by Another Version (was us9-locking)", () => {
  it("pending changes from another version: close, then reopen", async function () {
    // Reseeding takes a minute or two on a CI runner (the seed's linked
    // collection runs real key derivations), so the shared 60 s isn't enough.
    this.timeout(SEED_TIMEOUT);
    await reseed("1.2.0");

    const text = await openSharedToPending();
    expect(text).toContain("They were kept by HoploDex 1.2.0.");
    expect(await footerButtons()).toEqual(["Discard changes", "Close the database"]);

    await clickButton("Close the database");
    await waitForChooser();
    expect(await selectedChooserRow()).toBe(SHARED);
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);

    // The changes were kept: the next open asks about them again.
    await submitPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    const again = await dialogTitled(`Unsaved changes to ${BERETTA_LABEL}`);
    expect(again).toContain("They were kept by HoploDex 1.2.0.");
    expect(await footerButtons()).toEqual(["Discard changes", "Close the database"]);
  });
});

// 014 US5 with 014 FR-020: the seeded pending edit of the Beretta keeps a
// Mounted list from when the collection was otherwise. It adds the Aimpoint
// under its old name, "Micro T-1", as moving from the Mossberg, though it is
// now the "Micro T-2" on the Tikka; and it unmounts the Surefire, which is no
// longer on the Beretta.
describe("014 US5 - Change What Is Mounted, and Save It with the Record", () => {
  it("a resumed Mounted list names records as they are now, and keeps no change that no longer applies (014 FR-020, FR-025)", async function () {
    // Reseeding takes a minute or two on a CI runner (the seed's linked
    // collection runs real key derivations), so the shared 60 s isn't enough.
    this.timeout(SEED_TIMEOUT);
    await reseed();
    await openSharedToPending();
    await clickButton("Resume editing");
    const form = await dialogTitled("Edit Beretta 92FS");

    expect(form).toContain("Aimpoint Micro T-2");
    expect(form).toContain(
      "Will be mounted here, moving from Tikka T3x Lite with everything mounted on it.",
    );
    expect(form).not.toContain("Micro T-1");
    expect(form).not.toContain("Mossberg");
    expect(form).not.toContain("Will be unmounted.");

    // With Notes and the Aimpoint reverted nothing differs from what is saved:
    // no change is left that the form doesn't show.
    await browser.execute(() => {
      for (const name of ["Revert Notes to", "Revert Aimpoint Micro T-2"]) {
        document.querySelector<HTMLElement>(`[aria-label^="${name}"]`)?.click();
      }
    });
    const save = await $('[role="dialog"] button[type="submit"]');
    await browser.waitUntil(async () => (await save.getAttribute("aria-disabled")) === "true", {
      timeout: 5000,
      timeoutMsg: "Save still had something to save",
    });
    expect((await dialogTitled("Edit Beretta 92FS")).match(/Changed/g)).toBeNull();
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });
  });
});

describe("029 US1 - Say Where Each Firearm and Accessory Is Kept", () => {
  /** Stages the draft now, as the window losing focus does, then locks. */
  async function lockAndReopen() {
    await browser.execute(() => window.dispatchEvent(new Event("blur")));
    await settle();
    await pressLockShortcut();
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);
  }

  it("keeps a storage location typed on its own page, and one typed over a new firearm, through a lock (#491)", async () => {
    // The stories before leave a database open. Waiting for the idle lock
    // instead takes as long as the chooser is waited for.
    await chooseMenuItem("button.hd-db-menu", "Lock now");
    await waitForChooser();
    await createDatabase({ folder, name: "Places" });
    await answerPhotoStorage();
    await goTo("Locations");
    await clickButton("Add storage location");
    await dialogTitled("Add storage location");
    await fill("Name", "Safe room");
    await fill("Notes", "Behind the stairs");
    await lockAndReopen();

    await dialogTitled("Unsaved changes to New storage location");
    await clickButton("Resume editing");
    await dialogTitled("Add storage location");
    expect(await $("h1=Storage locations").isExisting()).toBe(true);
    expect(await fieldValue("Name")).toBe("Safe room");
    expect(await fieldValue("Notes")).toBe("Behind the stairs");
    await clickButton("Add storage location");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 30000 });

    await goTo("Collection");
    await clickButton("Add firearm");
    await dialogTitled("Add firearm");
    await selectOption("Storage location", "New storage location…");
    await dialogTitled("Add storage location");
    await fill("Name", "Cabin");
    await lockAndReopen();

    await dialogTitled("Unsaved changes to New firearm");
    await clickButton("Resume editing");
    await dialogTitled("Add storage location");
    expect(await fieldValue("Name")).toBe("Cabin");
    await clickButton("Add storage location");
    // The box itself: its closed list already puts every name in the dialog's text.
    await browser.waitUntil(
      async () =>
        (await browser.execute(() => {
          const dialogs = document.querySelectorAll('[role="dialog"]');
          if (dialogs.length !== 1) return "";
          const label = [...dialogs[0].querySelectorAll("label")].find(
            (l) => l.textContent?.trim() === "Storage location",
          );
          return (label && document.getElementById(label.htmlFor)?.textContent?.trim()) ?? "";
        })) === "Cabin",
      { timeout: 30000, timeoutMsg: "the new location was never chosen in the firearm form" },
    );
    // The form holds unsaved input, so Cancel asks first.
    await clickButton("Cancel");
    await $('[role="alertdialog"]*=Discard changes?').waitForExist({ timeout: 30000 });
    await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 30000 });
  });
});
// #496: what is typed in the bulk edit, and the records it was chosen for, are
// kept through a lock.
describe("035 US1 - Set the Same Details on Many Records at Once", () => {
  const first = { ...firearm, model: "Bulk A", serial: "BK-1" };
  const second = { ...firearm, model: "Bulk B", serial: "BK-2" };

  it("resumes a bulk edit kept by a lock, with its records selected, and applies it (#496)", async () => {
    // The stories before leave a database open; run alone, none is.
    if (await $("button.hd-db-menu").isExisting()) {
      await chooseMenuItem("button.hd-db-menu", "Lock now");
    }
    await waitForChooser();
    await createDatabase({ folder, name: "Bulk" });
    await answerPhotoStorage();
    await addFirearm(first);
    await goTo("Collection");
    await addFirearm(second);
    await goTo("Collection");
    await (await selectionBox("Lockable Bulk A")).click();
    await (await selectionBox("Lockable Bulk B")).click();
    await clickButton("Edit…");
    await dialogTitled("Edit 2 firearms");
    await toggle("Change finish");
    await fill("Finish", "Kept Cerakote");

    await browser.execute(() => window.dispatchEvent(new Event("blur")));
    await settle();
    await pressLockShortcut();
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);

    await dialogTitled("Unsaved changes to 2 firearms (edit)");
    await clickButton("Resume editing");
    await dialogTitled("Edit 2 firearms");
    expect(await $("h1=Collection").isExisting()).toBe(true);
    expect(await selectionStatus()).toBe("2 selected");
    expect(await fieldValue("Finish")).toBe("Kept Cerakote");
    await clickButton("Apply to 2 firearms");
    await browser.waitUntil(
      async () => (await selectionStatus()) === "Changed Finish on 2 records.",
      { timeout: 30000, timeoutMsg: "the resumed edit was never applied" },
    );
    const listed = (await invokeCommand("list_firearms", { input: {} })) as {
      groups: { firearms: { id: number }[] }[];
    };
    const finishes: (string | null)[] = [];
    for (const { id } of listed.groups.flatMap((g) => g.firearms)) {
      const record = (await invokeCommand("get_firearm", { id })) as { finish: string | null };
      finishes.push(record.finish);
    }
    expect(finishes).toEqual(["Kept Cerakote", "Kept Cerakote"]);
  });
});
// 032 FR-005, FR-016: a lock while the other database's records are being
// chosen closes the source and the dialog, and nothing is imported.
describe("032 US1 - Copy records from another database", () => {
  it("leaves no import window and no source, and imports nothing (032 FR-005, FR-016)", async () => {
    // The stories before leave a database open.
    await chooseMenuItem("button.hd-db-menu", "Lock now");
    await waitForChooser();
    await createDatabase({ folder, name: "Import from" });
    await addFirearm(firearm);
    await chooseMenuItem("button.hd-db-menu", "Lock now");
    await waitForChooser();
    await createDatabase({ folder, name: "Import into" });

    await clickButton("Import");
    await clickEl('input[type="radio"][value="database"]');
    await $(".hd-restore-backups").waitForExist();
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Open");
    await $(".hd-checklist").waitForExist({
      timeout: 15000,
      timeoutMsg: "the source never opened",
    });

    await pressLockShortcut();
    await waitForChooser();
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
    expect(await browser.execute(() => document.body.textContent ?? "")).not.toContain("LK-1");

    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
    expect(await $$(".hd-row__name")).toHaveLength(0);
  });
});

// 031 US3-5: a lock while backups are open closes them all.
describe("031 US3 - Look further back", () => {
  const home = `${scratchDocuments()}/Looked back`;

  /** The files of the database's backups the app holds open (Linux). */
  function heldBackups(): string[] {
    const fds = `/proc/${appPid()}/fd`;
    return fs
      .readdirSync(fds)
      .flatMap((fd) => {
        try {
          return [fs.readlinkSync(`${fds}/${fd}`)];
        } catch {
          return []; // Closed since it was listed.
        }
      })
      .filter((target) => target.includes("/Looked back/HoploDex backups/"));
  }

  async function waitForHeld(count: number) {
    if (process.platform !== "linux") return;
    await browser.waitUntil(async () => new Set(heldBackups()).size === count, {
      timeout: HANG,
      timeoutMsg: `the app never held ${count} backup files open`,
    });
  }

  it("leaves none of two open backups open after a lock and an unlock (031 US3-5)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Lock now");
    await waitForChooser();
    await createDatabase({ folder: home, name: "Looked" });
    await invokeCommand("update_lock_settings", { idleMinutes: 30, onScreenLock: false });
    await addFirearm(firearm);
    await pressLockShortcut();
    await waitForChooser();
    backdateBackup(`${home}/HoploDex backups`);
    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    // A change, so that this lock makes a second backup.
    await addFirearm({ ...firearm, model: "Two", serial: "LK-2" });
    await pressLockShortcut();
    await waitForChooser();
    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();

    await openFirearm("Lockable One");
    await clickButton("Restore from backup\u2026");
    await openListedBackup(1, E2E_PASSPHRASE, ".hd-restore-compare__head");
    await clickButton("Choose another backup");
    await openListedBackup(2, E2E_PASSPHRASE, ".hd-restore-compare__head");
    await waitForHeld(2);

    await pressLockShortcut();
    await waitForChooser();
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
    await waitForHeld(0);

    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
    await openFirearm("Lockable One");
    await clickButton("Restore from backup\u2026");
    await $$(".hd-restore-backups label")[0].waitForExist({ timeout: HANG });
    expect(await $(".hd-restore-backups").getText()).not.toContain("(open)");
    const asked = passphraseLog().length;
    await openListedBackup(1, E2E_PASSPHRASE, ".hd-restore-compare__head");
    expect(passphraseLog().length).toBeGreaterThan(asked);
  });
});

// Issue #44: the app's Enter rule, with real key presses in the real app.
// Enter in a confirmation's field confirms it, and Enter on a radio only
// operates the radio: WebKitGTK would otherwise submit the radio's form.
describe("Issue #44 - Enter on a radio", () => {
  // Enter in the take-over's passphrase field is the native dialog's now
  // (amended 2026-11-04 to 003 FR-007); passphrase-dialog.e2e.ts presses
  // Enter in the create, open and change dialogs.
  it("takes over, then Enter on a radio submits nothing", async function () {
    skipWithoutRealInput(this);
    // Reseeding takes a minute or two on a CI runner (the seed's linked
    // collection runs real key derivations), so the shared 60 s isn't enough.
    this.timeout(SEED_TIMEOUT);
    await reseed();
    await waitForChooser();
    if ((await selectedChooserRow()) !== SHARED) await selectChooserRow(SHARED);
    const passphrase = process.env.HOPLODEX_E2E_SEED_PASSPHRASE!;
    await submitPassphrase(passphrase);
    await confirmTakeOver(SHARED, passphrase);

    expect(await dialogTitled(`Unsaved changes to ${BERETTA_LABEL}`)).toContain(
      "Your changes were kept.",
    );

    // The pending edit resumes in a form with radios (the firearm's type).
    await clickButton("Resume editing");
    await browser.waitUntil(
      async () => (await $$('[role="dialog"] input[type="radio"]')).length > 0,
      {
        timeout: 10000,
        timeoutMsg: "the edit form never showed its radios",
      },
    );
    await browser.execute(() => {
      const seen = window as unknown as { __submits?: number };
      seen.__submits = 0;
      document.addEventListener("submit", () => (seen.__submits = (seen.__submits ?? 0) + 1), true);
      document.querySelector<HTMLInputElement>('[role="dialog"] input[type="radio"]')!.focus();
    });

    await realKey("Return");

    expect(
      await browser.execute(() => (window as unknown as { __submits?: number }).__submits),
    ).toBe(0);
    expect(await $('[role="dialog"]').isExisting()).toBe(true);
  });
});

// #36: the OS's own notices, sent to the running app's listener as the OS sends
// them (systemNotices.ts): on Windows every one, to its hidden window; on macOS
// the screen lock's, under their real names, on CI and the macOS VM only.
// Linux's come over D-Bus from stand-ins of their own.
describe("003 US6 - Lock the Application When I Step Away", () => {
  const NAME = "System notices";
  const EDIT = `Edit ${firearm.make} ${firearm.model}`;

  const lockSettings = (onScreenLock: boolean) =>
    invokeCommand("update_lock_settings", { idleMinutes: 30, onScreenLock });

  /** Leaves the edit form without saving it, back on the record. */
  async function discardEdit() {
    await clickButton("Cancel");
    await $('[role="alertdialog"]*=Discard changes?').waitForExist({ timeout: 5000 });
    await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });
  }

  /** Opens the locked database again, resumes the edit the lock kept and
   * checks its input, then discards it. */
  async function resumeKept(notes: string) {
    await submitPassphrase(E2E_PASSPHRASE);
    expect(await pendingQuestion()).toContain("Your changes were kept.");
    await clickButton("Resume editing");
    await dialogTitled(EDIT);
    expect(await fieldValue("Notes")).toBe(notes);
    await discardEdit();
  }

  /** Checks, a moment after a notice nothing waits on, that the edit form is
   * still open with `notes`, and discards it. */
  async function stillEditing(notes: string) {
    // Nothing shows that a notice which locks nothing was handled, so this
    // waits a moment for a lock that shouldn't come.
    await browser.pause(1000);
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(true);
    await dialogTitled(EDIT);
    expect(await fieldValue("Notes")).toBe(notes);
    await discardEdit();
  }

  before(async function () {
    skipWithoutSystemNotices(this, "screenLocked", "screenUnlocked");
    // The stories before leave a database open, and perhaps a form.
    await pressLockShortcut();
    await waitForChooser();
    await createDatabase({ folder, name: NAME });
    await addFirearm(firearm);
  });

  it("locks when the screen locks only with the option on, keeping unsaved input, and the unlock opens nothing (003 US6-4d, FR-038)", async function () {
    skipWithoutSystemNotices(this, "screenLocked", "screenUnlocked");
    await lockSettings(false);
    await editNotes("typed before a screen lock that locks nothing");
    sendSystemNotice("screenLocked");
    sendSystemNotice("screenUnlocked");
    await stillEditing("typed before a screen lock that locks nothing");

    await lockSettings(true);
    await editNotes("typed before the screen lock");
    sendSystemNotice("screenLocked");
    await waitForChooser();
    expect(await chooserSays(`HoploDex locked “${NAME}”.`)).toBe(true);
    sendSystemNotice("screenUnlocked");
    // As above: nothing to wait for but an open that shouldn't come.
    await browser.pause(1000);
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
    await resumeKept("typed before the screen lock");
  });

  it("locks at a sleep, keeping unsaved input (003 US6-4a; 043 FR-005)", async function () {
    skipWithoutSystemNotices(this, "sleep", "wake");
    await lockSettings(false);
    await editNotes("typed before the sleep");
    // Windows waits for the app's answer to the suspend, so the lock is done.
    sendSystemNotice("sleep");
    sendSystemNotice("wake");
    await waitForChooser();
    expect(await chooserSays(`HoploDex locked “${NAME}”.`)).toBe(true);
    await resumeKept("typed before the sleep");
  });

  it("quits at once when the session ends, keeping unsaved input as pending changes (003 US6-6a, FR-039)", async function () {
    skipWithoutSystemNotices(this, "sessionEnd");
    await editNotes("typed before the sign-out");

    sendSystemNotice("sessionEnd");
    // The process ends without the unsaved-changes question being answered.
    await waitForAppToQuit(15000);

    await relaunchApp();
    await browser.waitUntil(
      async () => (await browser.execute(() => document.readyState)) === "complete",
      { timeout: 10000, timeoutMsg: "the relaunched app never finished loading" },
    );
    await waitForChooser();
    expect(await selectedChooserRow()).toBe(NAME);
    await resumeKept("typed before the sign-out");
  });
});

/** This computer's settings file, which the app reads when it starts. */
function machineFile(): string {
  const { identifier } = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8"),
  ) as { identifier: string };
  return path.join(process.env.HOPLODEX_E2E_CONFIG_HOME!, identifier, "machine.json");
}

type Machine = {
  recentDatabases?: Record<string, unknown>[];
  lock?: unknown;
  lockNoticeShown?: unknown;
  passphrasePeriod?: { days: number; since: string };
};

/** Ends the app, lets `edit` change its settings file, and starts it again. */
async function restartWithMachine(edit: (machine: Machine) => void) {
  await killApp();
  const file = machineFile();
  const machine = JSON.parse(fs.readFileSync(file, "utf8")) as Machine;
  edit(machine);
  fs.writeFileSync(file, JSON.stringify(machine, null, 2));
  await relaunchApp();
  await waitForChooser();
}

describe("043 US3 - Be Told Once That Locking Moved", () => {
  const NOTICE = ".hd-chooser__notice*=Locking is now a setting of this computer";

  it("shows the notice once for a computer whose settings an earlier version wrote, dismisses it, and shows none to a new one (043 US3-1 to US3-3)", async () => {
    // A settings file from before this version has no lock settings and no
    // mark that the notice was shown.
    await restartWithMachine((machine) => {
      delete machine.lock;
      delete machine.lockNoticeShown;
    });
    await $(NOTICE).waitForExist();

    // The notice stays on the chooser until it is dismissed; one queued and not
    // shown before a quit is shown at the next start (043 US3-4, Rust:
    // machine_settings_test.rs), which no journey can quit in time to show.
    await $('.hd-chooser__notice [aria-label="Dismiss"]').click();
    await $(NOTICE).waitForExist({ reverse: true });

    await relaunchApp();
    await waitForChooser();
    expect(await $(NOTICE).isExisting()).toBe(false);
    expect((JSON.parse(fs.readFileSync(machineFile(), "utf8")) as Machine).lockNoticeShown).toBe(
      true,
    );

    // A new installation has no settings file, and nothing changed for it.
    await killApp();
    fs.rmSync(machineFile());
    await relaunchApp();
    await waitForChooser();
    expect(await $(NOTICE).isExisting()).toBe(false);
    expect((JSON.parse(fs.readFileSync(machineFile(), "utf8")) as Machine).lockNoticeShown).toBe(
      true,
    );
  });
});

// The database an earlier release made is stored in the repository
// (src-tauri/tests/fixtures/releases/0.1.0.hoplodex); 009 US3 upgrades a copy.
describe("043 US4 - The Database No Longer Holds Lock Settings", () => {
  const FIXTURE_PASSPHRASE = "release fixture 0.1.0";
  const NAME = "Older locks";

  it("upgrades a database from an earlier release, and it then locks by this computer's setting, which it has no say in (043 US4-1, US4-4)", async () => {
    const copy = copyReleaseFixture(`${scratchDocuments()}/Older`, NAME);
    // The computer chooses 5 minutes (15 s here); the database, from before,
    // stored 15. Less would withdraw the upgrade question, unanswered, before
    // a slow runner looks for it (009 FR-010).
    await restartWithMachine((machine) => {
      machine.lock = { idleMinutes: 5, onScreenLock: true };
      machine.recentDatabases = [
        {
          path: copy.path,
          name: NAME,
          lastOpenedAt: new Date().toISOString(),
          databaseId: null,
          backupFolder: null,
          passphraseSaved: false,
          leftModifiedAt: null,
          located: false,
        },
        ...(machine.recentDatabases ?? []),
      ];
    });
    if ((await selectedChooserRow()) !== NAME) await selectChooserRow(NAME);
    await submitPassphrase(FIXTURE_PASSPHRASE);
    await $('[role="alertdialog"]').waitForExist({ timeout: 10000 });
    await settle();
    await clickButton("Upgrade");

    // The copy was locked mid-edit by the earlier version: its pending change
    // is offered first (009 FR-015), and discarded to reach the collection.
    await $('[role="dialog"]').waitForExist({ timeout: 20000 });
    await settle();
    await clickButton("Discard changes");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard changes");
    await waitForCollection();

    await browser.waitUntil(async () => $(".hd-chooser__title").isExisting(), {
      timeout: 60000,
      interval: 500,
      timeoutMsg: "the upgraded database never locked",
    });
    expect(await chooserSays(idleLock(NAME, 5))).toBe(true);
  });
});

// 044: the period for a saved passphrase. These come last: they age dates in
// the settings file, and need the default idle lock back, which 043 US4 changes.
const PERIOD = "Ask for a saved passphrase again after";

/** Creates `name` and saves its passphrase from its card, leaving it open. */
async function createWithSavedPassphrase(name: string) {
  await createDatabase({ folder, name });
  await pressLockShortcut();
  await waitForChooser();
  if ((await selectedChooserRow()) !== name) await selectChooserRow(name);
  await toggle("Remember on this computer");
  await unlock(E2E_PASSPHRASE);
}

/** Opens Database settings, runs `look` on it and closes it. */
async function inDatabaseSettings(look: () => Promise<void>) {
  await chooseMenuItem("button.hd-db-menu", "Database settings…");
  await $('[role="dialog"]').waitForExist();
  try {
    await look();
  } finally {
    // Closed after a failure too, so the next journey fails for its own reason.
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });
  }
}

const choosePeriod = (label: string) => inDatabaseSettings(() => selectOption(PERIOD, label));

const dialogText = () =>
  browser.execute(() => document.querySelector('[role="dialog"]')?.textContent ?? "");

/** What the period's dropdown in the open dialog reads. */
const shownPeriod = () =>
  browser.execute((label: string) => {
    const found = [...document.querySelectorAll<HTMLLabelElement>('[role="dialog"] label')].find(
      (l) => l.textContent?.trim() === label,
    );
    return (found && document.getElementById(found.htmlFor)?.textContent?.trim()) ?? null;
  }, PERIOD);

/** Starts again with the period turned on, and every saved passphrase typed,
 * `days` ago. Returns that moment. */
async function restartAged(days: number): Promise<string> {
  const then = new Date(Date.now() - days * 86_400_000).toISOString().replace(/\.\d+Z$/, "Z");
  await restartWithMachine((machine) => {
    machine.passphrasePeriod!.since = then;
    for (const entry of machine.recentDatabases ?? []) {
      if (entry.passphraseSaved) entry.passphraseSavedAt = then;
    }
  });
  return then;
}

async function lockAndSelect(name: string) {
  await pressLockShortcut();
  await waitForChooser();
  if ((await selectedChooserRow()) !== name) await selectChooserRow(name);
}

const selectedCard = () => $(".hd-db-row--selected").getText();
const openLabel = () => $(".hd-db-row--selected button[type=submit]").getText();

/** Presses the card's Open with nothing queued for a dialog, which would
 * cancel: the collection shows only if nothing asked. */
async function opensUnasked() {
  const asked = passphraseLog().length;
  await $(".hd-db-row--selected button[type=submit]").click();
  await waitForCollection();
  expect(passphraseLog().length).toBe(asked);
}

const RUN_OUT = "This computer asks for a saved passphrase again after 1 week.";

describe("044 US1 - Be Asked for the Passphrase Again Once the Period Has Run Out", () => {
  const NAME = "Period A";

  it("asks once the period has run out, and not again after it is typed (044 US1-1 to US1-3)", async () => {
    await restartWithMachine((machine) => {
      delete machine.lock;
    });
    await createWithSavedPassphrase(NAME);
    await choosePeriod("1 week");
    await pressLockShortcut();
    await waitForChooser();

    await restartAged(8);
    if ((await selectedChooserRow()) !== NAME) await selectChooserRow(NAME);
    expect(await selectedCard()).toContain(RUN_OUT);
    expect(await openLabel()).toBe("Open…");
    await unlock(E2E_PASSPHRASE);

    await lockAndSelect(NAME);
    expect(await openLabel()).toBe("Open");
    await opensUnasked();

    // What the run-out card's dialog said, checked last so the next journey
    // finds the database as this one leaves it.
    const asked = passphraseLog()
      .filter((line) => "asked" in line)
      .at(-1)?.asked as { message: string };
    expect(asked.message.startsWith(RUN_OUT)).toBe(true);
  });
});

describe("044 US2 - Choose the Period", () => {
  const OTHER = "Period B";

  it("keeps the choice over a restart, and Never chosen from another database lets a run-out one open (044 US2-1, US2-2, US2-4)", async () => {
    await pressLockShortcut();
    await waitForChooser();
    await createDatabase({ folder, name: OTHER });
    await choosePeriod("2 weeks");
    await pressLockShortcut();
    await waitForChooser();

    await restartAged(15);
    if ((await selectedChooserRow()) !== "Period A") await selectChooserRow("Period A");
    expect(await openLabel()).toBe("Open…");
    await selectChooserRow(OTHER);
    await unlock(E2E_PASSPHRASE);
    await inDatabaseSettings(async () => {
      expect(await shownPeriod()).toBe("2 weeks");
      await selectOption(PERIOD, "Never");
    });

    await lockAndSelect("Period A");
    expect(await openLabel()).toBe("Open");
    await opensUnasked();
  });
});

describe("044 US3 - Know Beforehand", () => {
  it("shows the same date and time on the card and in Database settings (044 US3-1, US3-2)", async () => {
    await inDatabaseSettings(async () => {
      await selectOption(PERIOD, "1 week");
      // The statement follows the choice, in the dialog where it was made.
      await browser.waitUntil(
        async () => (await dialogText()).includes("HoploDex asks for the passphrase again from "),
        { timeout: 5000, timeoutMsg: "no date after choosing a period" },
      );
    });
    await pressLockShortcut();
    await waitForChooser();

    const typed = await restartAged(2);
    if ((await selectedChooserRow()) !== "Period A") await selectChooserRow("Period A");
    const until = await browser.execute(
      (iso: string) =>
        new Intl.DateTimeFormat(undefined, { dateStyle: "long", timeStyle: "medium" }).format(
          new Date(iso),
        ),
      new Date(Date.parse(typed) + 7 * 86_400_000).toISOString(),
    );
    expect(await selectedCard()).toContain(`The saved passphrase works until ${until}.`);

    await opensUnasked();
    await inDatabaseSettings(async () => {
      expect(await dialogText()).toContain(`HoploDex asks for the passphrase again from ${until}.`);
    });
    // Leave the option off, as the file found it.
    await choosePeriod("Never");
  });
});
