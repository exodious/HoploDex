import { appPid, relaunchApp } from "../support/app";
import {
  type DialogView,
  canClickScreen,
  clickScreen,
  logMark,
  mainWindowEdge,
  pressCancelButton,
  pressInDialog,
  tickAcknowledgment,
  typeInDialog,
  waitForLog,
  waitForRetry,
  waitForView,
} from "../support/dialogInput";
import { HAS_MEMORY_SCAN, copiesIn, webProcesses } from "../support/memoryScan";
import { emitActiveChanged, emitPrepareForSleep } from "../support/osEvents";
import { HANG, changePassphrase, openListedBackup } from "../support/restore";
import { shotScreen } from "../support/screenshots";
import { type SystemNotice, canSendSystemNotice, sendSystemNotice } from "../support/systemNotices";
import {
  $,
  browser,
  chooseFolder,
  chooseMenuItem,
  clickButton,
  createDatabase,
  expect,
  fill,
  openMenu,
  passphraseLog,
  pressEscape,
  scratchDocuments,
  selectChooserRow,
  selectedChooserRow,
  settle,
  switchDatabase,
  toggle,
  unlock,
  waitForChooser,
  waitForCollection,
  addFirearm,
} from "../support/ui";

/**
 * The native passphrase dialog itself, typed into with real keys on every OS
 * (amended 2026-11-04 to 003 FR-007, 003 contracts/ui-databases.md §0): the
 * app is launched with `HOPLODEX_E2E_PASSPHRASE_DIALOG=native`, so no queue
 * answers for it, and what it shows comes back through its log (never a
 * passphrase). Every other spec answers it from the queue. The rules it checks
 * as it is typed are Rust's (`passphrase_dialog::checks`); this file shows that
 * each OS's dialog applies them, takes the keys a person presses, and keeps the
 * passphrase out of the web view.
 */

const folder = `${scratchDocuments()}/Native dialog`;
const NAME = "Native";
const QUOTED = `“${NAME}”`;
// Lowercase letters and spaces: what every OS's input helper types.
const PASSPHRASE = "quartz lantern meadow rivet";
const WRONG = "not the passphrase at all";
const NEW = "copper heron tablet violin";

const disabled = (view: DialogView) => !view.ready;

/** Clicks the button labeled `label` without waiting for the app to settle:
 * the command it sends waits for the dialog, so it is busy until answered. */
async function pressButton(label: string) {
  const button = await $(`button=${label}`);
  await button.waitForClickable();
  await button.click();
}

/** Chooses `item` from the database menu, as `chooseMenuItem` does, without
 * waiting for the command it sends to finish. */
async function pressMenuItem(item: string) {
  await openMenu("button.hd-db-menu");
  const found = await $(`[role="menuitem"]*=${item}`);
  await found.waitForExist({ timeout: 5000 });
  await found.click();
}

/** Presses Open… on the selected row and waits for the dialog to ask. */
async function openDialogFromChooser(): Promise<number> {
  await waitForChooser();
  const mark = logMark();
  await $(".hd-db-row--selected button[type=submit]").click();
  const asked = await waitForLog(mark, (l) => "asked" in l, "the open dialog");
  expect(asked.asked).toMatchObject({ title: `Open ${QUOTED}`, primary: "Open" });
  await waitForLog(mark, (l) => "shown" in l, "the open dialog's field taking the focus");
  return mark;
}

/** Waits for the dialog opened at `mark` to close and the row to be back to
 * Open…, with nothing opened and nothing said. */
async function waitBackAtOpen(mark: number) {
  await waitForLog(mark, (l) => "closed" in l, "the dialog closing");
  await browser.waitUntil(
    async () => (await $(".hd-db-row--selected button[type=submit]").getText()).trim() === "Open…",
    { timeout: 10000, timeoutMsg: "the row never came back to Open…" },
  );
  expect(await $(".hd-db-row--selected [role=alert]").isExisting()).toBe(false);
  expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
}

/** Has the page count the mouse presses that reach it and swallow every
 * pointer and mouse event, so a test's clicks do nothing there, until the
 * returned function is called; the count goes on from the last time. It
 * swallows WebDriver's clicks too, so stop it before one. Each OS's main
 * window takes WebDriver's own commands while the dialog is up. */
async function swallowPagePresses(): Promise<() => Promise<void>> {
  await browser.execute(() => {
    const w = window as unknown as { __hdPresses?: number; __hdSwallow?: AbortController };
    w.__hdPresses ??= 0;
    w.__hdSwallow = new AbortController();
    for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"]) {
      window.addEventListener(
        type,
        (event) => {
          if (type === "mousedown") w.__hdPresses! += 1;
          // Not on pointerdown, which would hold back the mousedown counted.
          if (type === "mousedown" || type === "click") event.preventDefault();
          event.stopImmediatePropagation();
        },
        { capture: true, signal: w.__hdSwallow.signal },
      );
    }
  });
  return async () => {
    await browser.execute(() =>
      (window as unknown as { __hdSwallow?: AbortController }).__hdSwallow?.abort(),
    );
  };
}

function pagePresses(): Promise<number> {
  return browser.execute(() => (window as unknown as { __hdPresses?: number }).__hdPresses ?? 0);
}

async function waitForPagePresses(count: number, what: string) {
  await browser.waitUntil(async () => (await pagePresses()) >= count, {
    timeout: 5000,
    timeoutMsg: `the page never saw ${what}`,
  });
}

type Notice = "screen lock" | "sleep";

/** The notice and its end, on Windows and macOS (support/systemNotices.ts). */
const SYSTEM_NOTICE: Record<Notice, [SystemNotice, SystemNotice]> = {
  "screen lock": ["screenLocked", "screenUnlocked"],
  sleep: ["sleep", "wake"],
};

/** Whether the OS's `notice` can be sent to the app here: on Linux from the
 * stand-ins wdio.conf.ts starts for this spec (support/osEvents.ts); on
 * Windows and macOS as support/systemNotices.ts allows (macOS: the screen
 * lock only, when opted in). */
function canSendNotice(notice: Notice): boolean {
  return process.platform === "linux" || canSendSystemNotice(SYSTEM_NOTICE[notice][0]);
}

/** The OS's `notice` (a screen lock or a sleep), or with `ended` its end (the
 * unlock or the wake), sent to the app's own listener. */
function sendNotice(notice: Notice, ended = false) {
  if (process.platform !== "linux") sendSystemNotice(SYSTEM_NOTICE[notice][ended ? 1 : 0]);
  else if (notice === "screen lock") emitActiveChanged(!ended);
  else emitPrepareForSleep(!ended);
}

/** Presses Return on a passphrase that opens the database, and waits for the
 * collection. The dialog closes only once the open has finished, which a
 * stalled runner can hold up past `waitForCollection`'s own wait; if it never
 * closes, the failure shows what the dialog last said. */
async function submitAndWaitForCollection() {
  const step = logMark();
  await pressInDialog("Return");
  await waitForLog(step, (l) => "closed" in l, "the dialog closing", 30000);
  await waitForCollection();
}

describe("003 US1 - Protect My Collection With My Own Passphrase", () => {
  before(async () => {
    process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG = "native";
    await relaunchApp();
    await waitForChooser();
  });

  after(() => {
    delete process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG;
  });

  it("creates a database with a passphrase typed twice in the native dialog, which waits for the rules and the acknowledgment (003 FR-003, FR-004)", async () => {
    await clickButton("Create a new database…");
    await $('[role="dialog"]').waitForExist();
    await fill("Name", NAME);
    await chooseFolder(folder);
    const mark = logMark();
    await pressButton("Create database…");

    const asked = await waitForLog(mark, (l) => "asked" in l, "the create dialog");
    expect(asked.asked).toMatchObject({
      title: "Choose a passphrase",
      primary: "Create database",
      fields: ["Passphrase", "Confirm passphrase"],
    });
    await waitForLog(mark, (l) => "shown" in l, "the create dialog's field taking the focus");
    // Disabled from the start: nothing typed, and nothing ticked.
    await waitForView(mark, disabled, "a disabled button");

    // The strength hint as it is typed (003 FR-003): an estimate of the
    // passphrase in the field, worked out outside the web view.
    await typeInDialog(PASSPHRASE);
    await waitForView(mark, (v) => v.strength === "Very weak", "the first letter's estimate");
    await waitForView(
      mark,
      (v) => v.strength === "Strong" || v.strength === "Very strong",
      "the whole passphrase's estimate",
    );

    // A confirmation a character short doesn't match, once the typing pauses.
    let step = logMark();
    await pressInDialog("Tab");
    await typeInDialog(PASSPHRASE.slice(0, -1));
    await waitForView(
      step,
      (v) => v.confirmation === "The passphrases don't match." && !v.ready,
      "the mismatch after the pause",
    );
    await shotScreen("dialog-create-mismatch");
    // Put right, the problem goes at once; the acknowledgment is still due.
    step = logMark();
    await typeInDialog(PASSPHRASE.slice(-1));
    await waitForView(
      step,
      (v) => v.confirmation === null && v.passphrase === null && !v.ready,
      "the match, with the acknowledgment still unticked",
    );
    // The One Enter rule (#44): Enter does nothing while the button is
    // disabled. (Last, as on macOS it also selects the field's text, so a key
    // after it would replace what was typed: the platform's own behavior.)
    step = logMark();
    await pressInDialog("Return");
    await browser.pause(700);
    expect(
      passphraseLog()
        .slice(step)
        .some((l) => "closed" in l),
    ).toBe(false);

    step = logMark();
    await tickAcknowledgment();
    await waitForView(step, (v) => v.ready, "the button enabled by the acknowledgment");

    await submitAndWaitForCollection();
  });

  it("asks again under its field for a wrong passphrase, then opens with the right one (003 FR-005, FR-006)", async () => {
    await switchDatabase();
    const mark = await openDialogFromChooser();

    await typeInDialog(WRONG);
    await pressInDialog("Return");
    const retry = await waitForRetry(mark);
    expect(retry.field).toBe("passphrase");
    expect(retry.message).toMatch(new RegExp(`^That passphrase didn't open ${QUOTED}\\.`));
    // Asked again in place: one dialog, its field emptied.
    expect(
      passphraseLog()
        .slice(mark)
        .filter((l) => "asked" in l),
    ).toHaveLength(1);
    await shotScreen("dialog-open-retry");

    await typeInDialog(PASSPHRASE);
    await submitAndWaitForCollection();
  });

  // Amended 2026-11-04 to 003 FR-007: the reason for the native dialog. The
  // web view's processes keep copies of what is typed into the page, which
  // nothing in it can wipe (the passphrase-copies investigation); typed in the
  // dialog, the passphrase never reaches them.
  it("leaves no copy of the passphrase in the web view's processes", async function () {
    if (!HAS_MEMORY_SCAN) this.skip();
    this.timeout(180000);
    const web = webProcesses(appPid());
    expect(web.length).toBeGreaterThan(0);
    // The control: the folder typed into the page's own field is found, so
    // the scan reads the heap where a page's strings are.
    expect(web.reduce((sum, pid) => sum + copiesIn(pid, folder), 0)).toBeGreaterThan(0);
    for (const pid of web) {
      expect({ pid, copies: copiesIn(pid, PASSPHRASE) }).toEqual({ pid, copies: 0 });
      expect({ pid, copies: copiesIn(pid, WRONG) }).toEqual({ pid, copies: 0 });
    }
  });

  it("goes back to Open… on Escape, with nothing opened and nothing said", async () => {
    await switchDatabase();
    const mark = await openDialogFromChooser();

    await pressInDialog("Escape");

    await waitBackAtOpen(mark);
  });

  it("goes back to Open… on its Cancel button, with nothing opened and nothing said", async () => {
    const mark = await openDialogFromChooser();

    await pressCancelButton();

    await waitBackAtOpen(mark);
  });

  // Modal to the main window (amended 2026-11-04 to 003 FR-007, 003
  // contracts/ui-databases.md §0): a real click on it while the dialog is up
  // never reaches the page, and the same click does once the dialog is gone.
  it("keeps a real click on the main window from the page while it is up", async function () {
    if (!canClickScreen()) this.skip();
    await waitForChooser();
    const edge = await mainWindowEdge();
    await browser.execute(() => {
      (window as unknown as { __hdPresses?: number }).__hdPresses = 0;
    });
    let stop = await swallowPagePresses();
    try {
      // The point is the page's: a click there reaches it with no dialog up.
      await clickScreen(edge);
      await waitForPagePresses(1, "the click before the dialog");

      await stop();
      const mark = await openDialogFromChooser();
      stop = await swallowPagePresses();
      await clickScreen(edge);
      await clickScreen(edge);
      // Nothing to wait for but a press that shouldn't come.
      await browser.pause(1000);
      expect(await pagePresses()).toBe(1);
      expect(
        passphraseLog()
          .slice(mark)
          .some((l) => "closed" in l),
      ).toBe(false);

      await pressInDialog("Escape");
      await waitBackAtOpen(mark);
      await clickScreen(edge);
      await waitForPagePresses(2, "the click after the dialog");
      // The two clicks made while it was up mustn't arrive late either.
      await browser.pause(1000);
      expect(await pagePresses()).toBe(2);
    } finally {
      await stop();
    }
  });

  // 003 FR-007: a screen lock or a sleep empties every passphrase field and
  // takes the dialog down, whether or not a database is open.
  for (const notice of ["screen lock", "sleep"] as const) {
    it(`is emptied and taken down by a ${notice}, with nothing opened (003 FR-007)`, async function () {
      if (!canSendNotice(notice)) this.skip();
      const mark = await openDialogFromChooser();
      await typeInDialog("partly typed");
      await waitForView(mark, (v) => v.ready, "the typing reaching the field");

      sendNotice(notice);
      await waitBackAtOpen(mark);
      sendNotice(notice, true);
    });
  }
});

describe("003 US4 - Change My Passphrase Safely", () => {
  before(async () => {
    process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG = "native";
  });

  after(() => {
    delete process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG;
  });

  it("changes it in the native dialog's three fields, asking again for a wrong current one (003 FR-015)", async () => {
    await openDialogFromChooser();
    await typeInDialog(PASSPHRASE);
    await submitAndWaitForCollection();

    const mark = logMark();
    await pressMenuItem("Change passphrase…");
    const asked = await waitForLog(mark, (l) => "asked" in l, "the change dialog");
    expect(asked.asked).toMatchObject({
      title: "Change passphrase",
      primary: "Change passphrase",
      fields: ["Current passphrase", "New passphrase", "Confirm new passphrase"],
    });
    await waitForLog(mark, (l) => "shown" in l, "the change dialog's field taking the focus");
    // The page shows nothing while the passphrases are asked for.
    expect(await $('[role="dialog"]').isExisting()).toBe(false);

    await typeInDialog(WRONG);
    await pressInDialog("Tab");
    await typeInDialog(NEW);
    await pressInDialog("Tab");
    await typeInDialog(NEW);
    await waitForView(mark, (v) => v.ready, "the button enabled");
    await shotScreen("dialog-change");
    await pressInDialog("Return");
    expect(await waitForRetry(mark)).toEqual({
      field: "current",
      message: "That isn't the current passphrase.",
    });

    // Only the current passphrase was emptied, and it has the focus.
    const step = logMark();
    await typeInDialog(PASSPHRASE);
    await waitForView(step, (v) => v.ready && v.current === null, "the refusal cleared");
    await pressInDialog("Return");

    await $('[role="dialog"] [role="status"]').waitForExist({
      timeout: 60000,
      timeoutMsg: "the passphrase change never finished",
    });
    await expect($('[role="dialog"] [role="status"]')).toHaveText(
      expect.stringContaining("The passphrase has been changed."),
    );
    await clickButton("Done");
    await settle();

    // The new passphrase opens it.
    await switchDatabase();
    await openDialogFromChooser();
    await typeInDialog(NEW);
    await submitAndWaitForCollection();
  });
});

// 031 US3-4, US3-6: opening a backup with a saved passphrase. The setup is
// answered from the queue; only the wrong entry needs the native dialog.
describe("031 US3 - Look further back", () => {
  const RECORDS = "Restore records from a backup\u2026";

  async function relaunch(native: boolean) {
    if (native) process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG = "native";
    else delete process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG;
    await relaunchApp();
    await waitForChooser();
  }

  async function openSavedDatabase() {
    if ((await selectedChooserRow()) !== "Saved") await selectChooserRow("Saved");
    await $(".hd-db-row--selected button[type=submit]").click();
    await waitForCollection();
  }

  after(() => {
    delete process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG;
  });

  it("opens a backup with the saved passphrase without asking, and asks again for a wrong one once that no longer opens it (031 US3-4, US3-6)", async () => {
    await relaunch(false);
    await createDatabase({ folder, name: "Saved", passphrase: PASSPHRASE });
    await addFirearm({
      make: "Saved",
      model: "One",
      caliber: "9mm",
      type: "Handgun",
      serial: "SV-1",
    });
    await chooseMenuItem("button.hd-db-menu", "Lock now");
    await waitForChooser();
    if ((await selectedChooserRow()) !== "Saved") await selectChooserRow("Saved");
    await toggle("Remember on this computer");
    await unlock(PASSPHRASE);
    await waitForCollection();

    await chooseMenuItem("button.hd-db-menu", RECORDS);
    const asked = passphraseLog().length;
    await openListedBackup(1, null, "p*=Nothing was deleted since this backup.");
    expect(passphraseLog()).toHaveLength(asked);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: HANG });

    // The saved passphrase becomes the new one; the backup keeps the old.
    await changePassphrase(PASSPHRASE, NEW);
    await relaunch(true);
    await openSavedDatabase();
    await chooseMenuItem("button.hd-db-menu", RECORDS);
    await $(".hd-restore-backups input").waitForExist({ timeout: HANG });
    await settle();
    const mark = logMark();
    await pressButton("Open");
    await waitForLog(mark, (l) => "shown" in l, "the backup's dialog taking the focus", HANG);
    await typeInDialog(WRONG);
    await pressInDialog("Return");
    const retry = await waitForRetry(mark);
    expect(retry.message).toMatch(/^That passphrase didn't open the backup from /);

    await typeInDialog(PASSPHRASE);
    const step = logMark();
    await pressInDialog("Return");
    await waitForLog(step, (l) => "closed" in l, "the dialog closing", HANG);
    await $("p*=Nothing was deleted since this backup.").waitForExist({ timeout: HANG });
  });
});
