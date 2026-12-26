import fs from "node:fs";
import {
  $,
  $$,
  E2E_PASSPHRASE,
  answerPassphrase,
  addFirearm,
  browser,
  choose,
  chooseFolder,
  chooseMenuItem,
  clickButton,
  clickEl,
  createDatabase,
  dialogHeightWhenOpened,
  editNotes,
  expect,
  goTo,
  isButtonDisabled,
  listedNames,
  openFirearm,
  pressEscape,
  scratchDocuments,
  unlock,
  waitForChooser,
  waitForCollection,
  settle,
  passphraseLog,
} from "../support/ui";
import { realClick, skipWithoutRealInput } from "../support/realInput";
import {
  HANG,
  backdateBackup,
  changePassphrase,
  listedBackups,
  openListedBackup,
} from "../support/restore";

/**
 * End-to-end coverage of 003 US3 against the real built app: a backup when a
 * changed database is closed, restoring from one, and moving them when the
 * backup location changes. The rules (once a day, the chooser's facts, leaving
 * them, and the return from a canceled restore) are tested in Rust and
 * Vitest.
 */

const folder = `${scratchDocuments()}/Backed up`;
const backups = `${folder}/HoploDex backups`;

/** Where the backups are moved to, and left, in the location flows. */
const elsewhere = `${scratchDocuments()}/Elsewhere`;

/** The backups of "Kept" in its default folder, or in `folder`. */
function backupFiles(folder = backups): string[] {
  if (!fs.existsSync(folder)) return [];
  return fs
    .readdirSync(folder)
    .filter((name) => /^Kept \d{4}-\d{2}-\d{2} \d{6} [0-9a-f]{8}\.hoplodex$/.test(name))
    .sort();
}

/** Locking is the database menu's close: it makes the backup a close makes. */
async function closeDatabase() {
  await chooseMenuItem("button.hd-db-menu", "Lock now");
  await waitForChooser();
}

/** The backups the restore dialog offers: those at the current location. */
async function restorable(): Promise<number> {
  await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
  await $('[role="dialog"] .hd-dialog__body').waitForExist();
  await settle();
  const count = (await $$('[role="dialog"] input[type="radio"]')).length;
  await clickButton("Cancel");
  await $('[role="dialog"]').waitForExist({ reverse: true });
  return count;
}

/** Makes `elsewhere` the backup location in the database settings, picked
 * in the chooser the backend opens, moving the backups at the old one there;
 * a lock and an unlock then show the settings as saved. */
async function moveToElsewhere() {
  await chooseMenuItem("button.hd-db-menu", "Database settings…");
  await $('[role="dialog"]').waitForExist();
  await chooseFolder(elsewhere, "Change…");
  await clickButton("Save");
  await $("h2=Backups at the old location").waitForExist();
  await choose("Move them to the new location");
  await clickButton("Change location");
  await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });
  await closeDatabase();
  await unlock(E2E_PASSPHRASE);
}

/** Goes back to the default backup location in the database settings,
 * answering "Backups at the old location" with `choice`. */
async function backToTheDefault(choice: string) {
  await chooseMenuItem("button.hd-db-menu", "Database settings…");
  await $('[role="dialog"]').waitForExist();
  await clickButton("Use the default");
  await clickButton("Save");
  await $("h2=Backups at the old location").waitForExist();
  await choose(choice);
  await clickButton("Change location");
  await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });
}

async function listed(make: string): Promise<boolean> {
  await goTo("Collection");
  return (await listedNames()).some((name) => name.includes(make));
}

describe("003 US3 - Automatic Backups and Restoring From One (was us8-backups)", () => {
  it("backs up a changed database when it is closed and restores that backup with its passphrase (003 FR-025, FR-028)", async () => {
    await createDatabase({ folder, name: "Kept" });
    await addFirearm({
      make: "BackedUp",
      model: "One",
      caliber: "9mm",
      type: "Handgun",
      serial: "BK-1",
    });

    await closeDatabase();

    expect(backupFiles()).toHaveLength(1);

    await unlock(E2E_PASSPHRASE);
    await addFirearm({
      make: "AfterBackup",
      model: "Two",
      caliber: ".45 ACP",
      type: "Handgun",
      serial: "BK-2",
    });
    expect(await listed("AfterBackup")).toBe(true);

    await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
    await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
    await settle();
    // A wrong passphrase: the check before the confirmation asks again in the
    // native dialog, under its field, and nothing is restored; the right one
    // then brings the confirmation (003 US3-5, 003 contracts/ui-databases.md
    // §9; 009 FR-019, 009 contracts/ui.md §6; amended 2026-11-04 to 003 FR-007;
    // the page's side is in RestoreBackupDialog.test.tsx).
    const mark = passphraseLog().length;
    answerPassphrase("not the backup's passphrase", E2E_PASSPHRASE);
    await clickEl('[role="dialog"] button[type="submit"]');
    await $('[role="alertdialog"]').waitForExist({ timeout: 20000 });
    const retries = passphraseLog()
      .slice(mark)
      .filter((line) => "retry" in line);
    expect((retries.at(-1)?.retry as { message: string }).message).toMatch(
      /^That passphrase didn't open the backup from /,
    );
    expect(backupFiles()).toHaveLength(1);
    await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });
    await waitForCollection();

    await expect($('section[aria-label="Restored from a backup"]')).toExist();
    expect(await listed("BackedUp")).toBe(true);
    expect(await listed("AfterBackup")).toBe(false);
    // The "before restoring" backup holds the change the restore undid.
    await browser.waitUntil(async () => backupFiles().length === 2, {
      timeout: 5000,
      timeoutMsg: "no before-restoring backup appeared",
    });
  });

  it("opens the restore dialog from a real click with no focus ring, sized to its content", async function () {
    // Both regressions were WebKitGTK's, and need a real click, as a person
    // makes, to show: WebDriver's own clicks don't bring them out.
    skipWithoutRealInput(this);
    await realClick("button.hd-db-menu");
    await realClick('[role="menuitem"]*=Restore from a backup');
    await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
    // Regression: the backup it starts on showed the keyboard focus ring,
    // after a mouse click, as though already chosen.
    expect(
      await browser.execute(() => {
        const focused = document.activeElement;
        return focused?.matches('input[type="radio"]') && !focused.matches(":focus-visible");
      }),
    ).toBe(true);
    // Regression: WebKitGTK counted the backup list's <fieldset> legend twice
    // when the dialog first sized itself, leaving it too tall until focus
    // moved. The body fits its content exactly once the entrance is over.
    await settle();
    const slack = await browser.execute(() => {
      const body = document.querySelector<HTMLElement>('[role="dialog"] .hd-dialog__body')!;
      const style = getComputedStyle(body);
      const parts = [...body.children];
      const content =
        parts[parts.length - 1].getBoundingClientRect().bottom -
        parts[0].getBoundingClientRect().top;
      return (
        body.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom) - content
      );
    });
    expect(Math.abs(slack)).toBeLessThan(1);
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("opens Restore records from a backup as tall as it stays once they are listed (#400)", async () => {
    const { first, settled } = await dialogHeightWhenOpened(
      () =>
        chooseMenuItem("button.hd-db-menu", "Restore records from a backup\u2026", {
          settles: false,
        }),
      { slow: "list_backups" },
    );
    expect(first).toBe(settled);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("moves the backups to the new location (003 FR-026, US3-4a)", async () => {
    // Open, with both backups in the default folder: the journey above.
    expect(backupFiles()).toHaveLength(2);
    // The new location is picked in the chooser the backend opens, which the
    // E2E build answers from its queue.
    fs.mkdirSync(elsewhere, { recursive: true });
    await moveToElsewhere();
    const made = backupFiles(elsewhere);
    expect(made.length).toBeGreaterThanOrEqual(2);
    expect(backupFiles()).toEqual([]);
    expect(await restorable()).toBe(made.length);

    await backToTheDefault("Move them to the new location");

    expect(backupFiles()).toEqual(made);
    expect(backupFiles(elsewhere)).toEqual([]);
    expect(await restorable()).toBe(made.length);
  });
});

/** The record page's text, which holds its notes. */
async function recordText(): Promise<string> {
  return $(".hd-record").getText();
}

/** Opens the backup listed first in the restore dialog, typing its passphrase
 * in the native dialog (the E2E build answers it from its queue), and waits for
 * `ready`. */
async function openNewestBackup(ready: string) {
  await $('[role="dialog"] input[type="radio"]').waitForExist();
  await settle();
  answerPassphrase(E2E_PASSPHRASE);
  await clickEl('[role="dialog"] button[type="submit"]');
  await $(ready).waitForExist({ timeout: 30000 });
}

describe("031 US1 - Put a changed record back", () => {
  it("restores chosen notes from a listed backup, after the destructive confirmation (031 FR-001, FR-015)", async () => {
    await closeDatabase();
    await createDatabase({ folder: `${scratchDocuments()}/Record restore`, name: "Mine" });
    await addFirearm({
      make: "Colt",
      model: "Python",
      caliber: ".357 Magnum",
      type: "Handgun",
      serial: "RR-1",
      notes: "original notes",
    });
    await closeDatabase();
    await unlock(E2E_PASSPHRASE);
    await waitForCollection();
    await openFirearm("Colt Python");
    await editNotes("overwritten notes");
    await clickButton("Save changes");
    await browser.waitUntil(async () => (await recordText()).includes("overwritten notes"));

    await clickButton("Restore from backup\u2026");
    await openNewestBackup(".hd-restore-table");
    // A field's name is its row's header: it reads like the cells beside it,
    // not like a column heading, and the last row leaves no line under the table.
    expect(
      await browser.execute(() => {
        const last = getComputedStyle(
          document.querySelector(".hd-restore-table tbody tr:last-child th")!,
        );
        return [last.textTransform, last.borderBottomWidth];
      }),
    ).toEqual(["none", "0px"]);
    // Nothing is chosen at first, and Restore waits for a choice.
    expect(await isButtonDisabled("Restore")).toBe(true);
    await clickEl('.hd-restore-table [role="checkbox"]');
    await clickButton("Restore");
    await $('[role="alertdialog"]').waitForExist();
    await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });

    await browser.waitUntil(async () => (await recordText()).includes("original notes"), {
      timeout: 10000,
      timeoutMsg: "the notes were not restored",
    });
  });
});

describe("031 US2 - Bring back a deleted record", () => {
  it("restores a deleted firearm from the Database menu (031 FR-001, FR-009, FR-016)", async () => {
    await closeDatabase();
    await createDatabase({ folder: `${scratchDocuments()}/Deleted restore`, name: "Mine again" });
    await addFirearm({
      make: "Ruger",
      model: "Mk IV",
      caliber: ".22 LR",
      type: "Handgun",
      serial: "DR-1",
    });
    await closeDatabase();
    await unlock(E2E_PASSPHRASE);
    await waitForCollection();
    await openFirearm("Ruger Mk IV");
    await clickButton("Delete");
    await $('[role="alertdialog"]').waitForExist();
    await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
    await waitForCollection();
    expect(await listed("Ruger")).toBe(false);

    // One height in every view, so the window never moves or resizes (#400).
    const heights: number[] = [];
    const measure = async () => {
      await settle();
      heights.push(
        await browser.execute(
          () => document.querySelector<HTMLElement>('[role="dialog"]')!.offsetHeight,
        ),
      );
    };
    await chooseMenuItem("button.hd-db-menu", "Restore records from a backup\u2026");
    await $('[role="dialog"] input[type="radio"]').waitForExist();
    await measure();
    await openNewestBackup(".hd-restore-list");
    await measure();
    await clickButton("Restore\u2026");
    await $(".hd-restore-compare").waitForExist();
    await measure();
    expect(heights).toEqual([heights[0], heights[0], heights[0]]);
    await clickButton("Restore");
    await browser.waitUntil(async () => (await $(".hd-restore-compare").isExisting()) === false, {
      timeout: 10000,
    });
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });

    expect(await listed("Ruger")).toBe(true);
  });
});

describe("031 US3 - Look further back", () => {
  const home = `${scratchDocuments()}/Further back`;
  const later = "a different end to end passphrase";

  async function saveNotes(notes: string) {
    await openFirearm("Colt Python");
    await editNotes(notes);
    await clickButton("Save changes");
  }

  async function waitForRow(notes: string) {
    await browser.waitUntil(
      async () => (await $(".hd-restore-table tbody").getText()).includes(notes),
      { timeout: HANG, timeoutMsg: `the backup's "${notes}" never showed` },
    );
  }

  it("opens an older backup from before a passphrase change, keeps the first open, and restores from it (031 US3-1 to US3-3)", async () => {
    await closeDatabase();
    await createDatabase({ folder: home, name: "Further" });
    await addFirearm({
      make: "Colt",
      model: "Python",
      caliber: ".357 Magnum",
      type: "Handgun",
      serial: "FB-1",
      notes: "oldest notes",
    });
    await closeDatabase();
    backdateBackup(`${home}/HoploDex backups`);
    await unlock(E2E_PASSPHRASE);
    await waitForCollection();
    await changePassphrase(E2E_PASSPHRASE, later);
    await saveNotes("newer notes");
    await closeDatabase();
    await unlock(later);
    await waitForCollection();
    await saveNotes("current notes");

    await clickButton("Restore from backup\u2026");
    expect(await listedBackups()).toHaveLength(2);
    await openListedBackup(1, later, ".hd-restore-table");
    await waitForRow("newer notes");
    await clickButton("Choose another backup");
    expect((await listedBackups()).map((line) => line.includes("(open)"))).toEqual([true, false]);
    await openListedBackup(2, E2E_PASSPHRASE, ".hd-restore-table");
    await waitForRow("oldest notes");
    // Going back to the first asks nothing.
    await clickButton("Choose another backup");
    const asked = passphraseLog().length;
    await openListedBackup(1, null, ".hd-restore-table");
    await waitForRow("newer notes");
    expect(passphraseLog()).toHaveLength(asked);
    await clickButton("Choose another backup");
    await openListedBackup(2, null, ".hd-restore-table");
    await waitForRow("oldest notes");

    await clickEl('.hd-restore-table [role="checkbox"]');
    await clickButton("Restore");
    await $('[role="alertdialog"]').waitForExist({ timeout: HANG });
    await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: HANG });
    await browser.waitUntil(async () => (await recordText()).includes("oldest notes"), {
      timeout: HANG,
      timeoutMsg: "the notes were not restored",
    });

    // The database keeps its own passphrase.
    await closeDatabase();
    await unlock(later);
    await waitForCollection();
  });
});
