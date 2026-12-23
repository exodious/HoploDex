import { randomBytes } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { expectWithinBudget } from "../support/budgets";
import {
  $,
  E2E_PASSPHRASE,
  addFirearm,
  answerChooser,
  answerPassphrase,
  attachFile,
  browser,
  chooseMenuItem,
  chooseFolder,
  clickButton,
  createDatabase,
  dialogFieldError,
  expect,
  fill,
  goTo,
  listedNames,
  passphraseLog,
  passphraseTitles,
  pressEscape,
  requestQuit,
  scratchDocuments,
  selectChooserRow,
  selectedChooserRow,
  settle,
  settleChooserPlate,
  submitPassphrase,
  switchDatabase,
  toggle,
  unlock,
  waitForChooser,
  waitForCollection,
  dialogHeightWhenOpened,
} from "../support/ui";
import { appPid, killApp, launchApp, relaunchApp, waitForAppToQuit } from "../support/app";
import { logOnByDefault, repoRoot } from "../support/build";
import { chooseRowAction, logLines } from "../support/documentPreview";
import { copyReleaseFixture, sha256Of } from "../support/sandbox";
import {
  chooseMenuBarItem,
  pressCommandQ,
  quitMenuItemTitle,
  sendQuitEvent,
  skipWithoutMacInput,
} from "../support/macInput";
import { HAS_REAL_INPUT, realClick, realKey, skipWithoutRealInput } from "../support/realInput";

/**
 * End-to-end coverage of specs/003-database-protection-management's
 * databases stories, against the real built app: the session starts in a
 * sandbox with no databases (wdio.conf.ts), so the first screen is a first
 * run.
 */

/** Ends the app and starts it again against the same sandbox, as quitting
 * and relaunching would. */
async function relaunch() {
  await relaunchApp();
  await browser.waitUntil(
    async () => (await browser.execute(() => document.readyState)) === "complete",
    { timeout: 10000, timeoutMsg: "the relaunched app never finished loading" },
  );
  await waitForChooser();
}

describe("003 US1 - Protect My Collection With My Own Passphrase (was us7-databases)", () => {
  const folder = `${scratchDocuments()}/Typed folder`;

  it("fits the first-run chooser in the window, with no scrollbar, and its plate animates", async () => {
    await waitForChooser();
    // The plate is as tall as the window less the top bar; a 1px miss made
    // the page always scroll.
    const overflow = await browser.execute(
      () => document.documentElement.scrollHeight - document.documentElement.clientHeight,
    );
    expect(overflow).toBeLessThanOrEqual(0);

    // Smoke check of the catalog plate (#23) in the app's own engine: the
    // draw-in's CSS animations and the cycle's Web Animations, which repeat
    // until a database is opened. Its structure and timing are in
    // CatalogPlate.test.tsx.
    const plate = await browser.execute(() => {
      const all = document.querySelector(".hd-catalog")?.getAnimations({ subtree: true }) ?? [];
      const forever = all.filter((a) => a.effect?.getComputedTiming().iterations === Infinity);
      return { drawing: all.length - forever.length, cycling: forever.length };
    });
    expect(plate.drawing).toBeGreaterThan(0);
    expect(plate.cycling).toBeGreaterThan(0);
  });

  it("blinks the owl when its beak is clicked, once its pupils are in", async function () {
    skipWithoutRealInput(this);
    await settleChooserPlate();
    // A real pointer click: it also shows the beak is what the pointer hits
    // there. (WebDriver's own click is `element.click()`, which an SVG
    // element doesn't have.)
    await realClick(".hd-catalog .device .beak");
    const blinks = await browser.execute(() =>
      [...document.querySelectorAll(".hd-catalog .device .pf")].map(
        (pupil) => pupil.getAnimations().filter((a) => !("animationName" in a)).length,
      ),
    );
    expect(blinks).toEqual([1, 1]);
  });

  // The create dialog to the collection, M2 (the backend's refusal lands on the
  // name field, before any passphrase is asked for) and the relaunch that
  // shows nothing before the passphrase. The passphrase is typed in the native
  // dialog (amended 2026-11-04 to 003 FR-007), which the E2E build's stand-in
  // answers here; its own rules (12 characters, matching, the acknowledgment,
  // the strength hint) are Rust's `passphrase_dialog::checks` and the real
  // dialog's, in passphrase-dialog.e2e.ts.
  it("creates a database only in a folder picked in the chooser, and opens a server's path only from it", async () => {
    await waitForChooser();
    // Nothing is open, so no session is named (`invokeFailure` needs one).
    const invokeFailure = (cmd: string, args: Record<string, unknown>) =>
      browser.execute(
        async (name: string, data: Record<string, unknown>) => {
          const internals = (
            window as unknown as {
              __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
            }
          ).__TAURI_INTERNALS__;
          try {
            await internals.invoke(name, data);
            return null;
          } catch (error) {
            return error as { code: string };
          }
        },
        cmd,
        args,
      );
    const notPicked = path.join(scratchDocuments(), "Not picked");
    const created = await invokeFailure("create_database", {
      folderToken: notPicked,
      name: "Unpicked",
    });
    expect(created).toMatchObject({ code: "VALIDATION_ERROR" });
    expect(fs.existsSync(notPicked)).toBe(false);
    const asked = passphraseTitles().length;
    for (const server of ["\\\\server\\share\\Club.hoplodex", "//server/share/Club.hoplodex"]) {
      const opened = await invokeFailure("open_database", { path: server });
      expect(opened).toMatchObject({ code: "VALIDATION_ERROR" });
    }
    // Refused before anything was asked.
    expect(passphraseTitles()).toHaveLength(asked);
  });

  it("creates a database, keeps a firearm that only the right passphrase shows again (003 FR-003, FR-005, FR-006)", async () => {
    // A file already at the name asked for; the backend refuses the create.
    fs.mkdirSync(folder, { recursive: true });
    fs.writeFileSync(`${folder}/Taken.hoplodex`, "");

    await clickButton("Create a new database…");
    await $('[role="dialog"]').waitForExist();
    await fill("Name", "Taken");
    await chooseFolder(folder);
    const asked = passphraseTitles().length;
    await clickButton("Create database…");
    await browser.waitUntil(async () => (await dialogFieldError("Name")) !== null, {
      timeout: 10000,
      timeoutMsg: "the refusal never landed on the Name field",
    });
    expect(await dialogFieldError("Name")).toBe(
      "A file with this name already exists in that folder.",
    );
    expect(await dialogFieldError("Folder")).toBeNull();
    // Nothing was created, and the file that was there is untouched.
    expect(fs.readFileSync(`${folder}/Taken.hoplodex`, "utf8")).toBe("");
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
    // The name was refused before the passphrase was asked for.
    expect(passphraseTitles()).toHaveLength(asked);

    // Another name creates it, with the passphrase chosen in the dialog.
    await fill("Name", "Test");
    expect(await dialogFieldError("Name")).toBeNull();
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Create database…");
    await waitForCollection();
    expect(fs.existsSync(`${folder}/Test.hoplodex`)).toBe(true);

    await addFirearm({
      make: "LockedE2E",
      model: "Model 1",
      caliber: ".38 Special",
      type: "Handgun",
      serial: "LK-001",
    });

    await relaunch();
    // Nothing from the collection shows before the passphrase.
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
    expect(await $("body").getText()).not.toContain("LockedE2E");

    // The dialog asks again under its field, and Cancel then brings the
    // refusal to the row.
    const mark = passphraseLog().length;
    await submitPassphrase("not the right passphrase");
    await browser.waitUntil(
      () =>
        passphraseLog()
          .slice(mark)
          .some((line) => "retry" in line),
      {
        timeout: 10000,
        timeoutMsg: "the dialog never asked again",
      },
    );
    await expect(
      $(
        "p=That passphrase didn't open “Test”. Either the passphrase is wrong, or the file isn't a HoploDex database or is damaged.",
      ),
    ).toExist();
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);

    await unlock(E2E_PASSPHRASE);
    await goTo("Collection");
    await browser.waitUntil(
      async () => (await listedNames()).some((n) => n.includes("LockedE2E")),
      {
        timeout: 5000,
        timeoutMsg: "the firearm isn't listed after reopening",
      },
    );
  });
});

const club = {
  folder: `${scratchDocuments()}/Club`,
  name: "Club",
  passphrase: "club armory passphrase",
};
const home = {
  folder: `${scratchDocuments()}/Home`,
  name: "Home",
  passphrase: "home safe passphrase",
};

async function showsFirearm(make: string): Promise<boolean> {
  await goTo("Collection");
  return (await listedNames()).some((name) => name.includes(make));
}

/** The selected chooser row asks for a passphrase (Open…, which shows the
 * native dialog), rather than opening with the saved one (Open). */
async function asksForPassphrase(): Promise<boolean> {
  return (await $(".hd-db-row--selected button[type=submit]").getText()).trim() === "Open…";
}

describe("003 US2 - Keep Several Databases, Anywhere, and Take Them to Another Computer (was us7-databases)", () => {
  it("keeps two databases with their own passphrases in two folders, and switches between them (003 US2-1, US2-4)", async () => {
    await switchDatabase();
    await createDatabase(club);
    await addFirearm({
      make: "ClubGun",
      model: "M1",
      caliber: ".30-06",
      type: "Rifle",
      serial: "CL-1",
    });

    await switchDatabase();
    await createDatabase(home);
    await addFirearm({
      make: "HomeGun",
      model: "P1",
      caliber: "9mm",
      type: "Handgun",
      serial: "HM-1",
    });

    expect(fs.existsSync(`${club.folder}/Club.hoplodex`)).toBe(true);
    expect(fs.existsSync(`${home.folder}/Home.hoplodex`)).toBe(true);

    // Switching to the first: only its own firearms show.
    await switchDatabase();
    await selectChooserRow("Club");
    await unlock(club.passphrase);
    expect(await showsFirearm("ClubGun")).toBe(true);
    expect(await showsFirearm("HomeGun")).toBe(false);
  });

  it("asks the same question for ⌘Q, the macOS menu's Quit and the Dock's Quit, and Cancel keeps the form as it was (003 FR-010, #107)", async function () {
    skipWithoutMacInput(this);
    // macOS's own Quit (`terminate:`: ⌘Q, the menu, the Dock, an Apple
    // Event) used to end the process without a request, so unsaved input
    // was lost. "Club" is open from the switch above.
    await clickButton("Add firearm");
    await $('[role="dialog"]').waitForExist();
    await fill("Make", "Unsaved make");

    const prompt = '[role="alertdialog"]';
    for (const quit of [
      () => pressCommandQ(appPid()),
      () => chooseMenuBarItem(appPid(), quitMenuItemTitle(appPid())),
      () => sendQuitEvent(appPid()),
    ]) {
      quit();
      await $(prompt).waitForExist();
      await expect($(prompt)).toHaveText(expect.stringContaining("Save changes to New firearm?"));
      await clickButton("Cancel");
      await $(prompt).waitForExist({ reverse: true });
      // Still running, with the form and what was typed in it.
      await expect($('[role="dialog"]')).toExist();
      expect(
        await browser.execute(
          () => (document.querySelector('[role="dialog"] input') as HTMLInputElement).value,
        ),
      ).toBe("Unsaved make");
    }

    // Quitting for real, through the Dock's route and the question's Discard
    // (`quit_application` must still end the process), so the next test starts
    // from a clean open of "Club".
    sendQuitEvent(appPid());
    await $(prompt).waitForExist();
    await browser.execute(() => {
      const discard = [...document.querySelectorAll('[role="alertdialog"] button')].find(
        (button) => button.textContent?.trim() === "Discard changes",
      ) as HTMLElement | undefined;
      setTimeout(() => discard?.click(), 100);
    });
    await waitForAppToQuit(15000);
    await relaunch();
    expect(await selectedChooserRow()).toBe("Club");
    await unlock(club.passphrase);
    expect(await showsFirearm("Unsaved make")).toBe(false);
  });

  it("asks save, discard or cancel when quitting with an unsaved firearm form, and Discard quits (003 FR-010)", async () => {
    // "Club" is open from the switch above. The prompt's buttons, Cancel and a
    // Save that fails validation are in SessionProvider.test.tsx; here the
    // real quit request, the process ending and the relaunch.
    await clickButton("Add firearm");
    await $('[role="dialog"]').waitForExist();
    await fill("Make", "Unsaved make");

    const prompt = '[role="alertdialog"]';
    await requestQuit();
    await $(prompt).waitForExist();
    await expect($(prompt)).toHaveText(expect.stringContaining("Save changes to New firearm?"));
    // The click quits the app, so it is scheduled for after this script has
    // answered: a click made inside it would take the session down unanswered.
    await browser.execute(() => {
      const discard = [...document.querySelectorAll('[role="alertdialog"] button')].find(
        (button) => button.textContent?.trim() === "Discard changes",
      ) as HTMLElement | undefined;
      setTimeout(() => discard?.click(), 100);
    });
    // Once the app's process has ended, its close (with the automatic
    // backup) is done.
    await waitForAppToQuit(15000);
    await relaunch();
    expect(await selectedChooserRow()).toBe("Club");
    await unlock(club.passphrase);
    expect(await showsFirearm("Unsaved make")).toBe(false);
    expect(await showsFirearm("ClubGun")).toBe(true);
  });
});

describe("003 US5 - Optionally Let This Computer Remember My Passphrase (was us7-databases)", () => {
  const SAVED_NOTE = "Opens without a passphrase on this computer";

  it("remembers a passphrase at open, saying in the native dialog what that gives away (003 FR-017)", async () => {
    await switchDatabase();
    await selectChooserRow("Home");
    expect(await asksForPassphrase()).toBe(true);

    await toggle("Remember on this computer");
    await unlock(home.passphrase);

    const asked = passphraseLog()
      .filter((line) => "asked" in line)
      .at(-1)?.asked as { primary: string; message: string };
    expect(asked.primary).toBe("Open and remember");
    expect(asked.message).toContain(
      "will be able to open the database without knowing the passphrase",
    );
    expect(await showsFirearm("HomeGun")).toBe(true);
  });

  it("opens it with Open alone after a relaunch, while another database still asks", async () => {
    await relaunch();
    expect(await selectedChooserRow()).toBe("Home");
    await expect($(".hd-db-row--selected .hd-db-row__saved")).toHaveText(SAVED_NOTE);
    expect(await asksForPassphrase()).toBe(false);

    await selectChooserRow("Club");
    expect(await asksForPassphrase()).toBe(true);

    await selectChooserRow("Home");
    await clickButton("Open");
    await waitForCollection();
    expect(await showsFirearm("HomeGun")).toBe(true);
  });

  it("only stages forgetting it in the database settings: Cancel leaves it saved (003 FR-018, #34)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await expect($('//fieldset[legend="This computer"]')).toHaveText(
      expect.stringContaining("The passphrase is remembered on this computer"),
    );
    // Nothing differs yet, so there is nothing to save (014 FR-016: it says
    // so, and stays focusable).
    await expect($('[role="dialog"] button[type="submit"]')).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await toggle("Remember the passphrase on this computer");
    await expect($('//fieldset[legend="This computer"]')).toHaveText(
      expect.stringContaining("The saved passphrase will be forgotten when you click Save."),
    );
    await expect($('[role="dialog"] button[type="submit"]')).not.toHaveAttribute("aria-disabled");
    // The staged choice is unsaved, so Cancel asks first (014 FR-021a).
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ timeout: 5000 });
    await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    await relaunch();
    expect(await selectedChooserRow()).toBe("Home");
    await expect($(".hd-db-row--selected .hd-db-row__saved")).toHaveText(SAVED_NOTE);
    expect(await asksForPassphrase()).toBe(false);
    await clickButton("Open");
    await waitForCollection();
  });

  it("forgets it with Save, and the prompt returns (003 FR-018, #34)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await toggle("Remember the passphrase on this computer");
    await clickButton("Save");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    await relaunch();
    expect(await selectedChooserRow()).toBe("Home");
    expect(await asksForPassphrase()).toBe(true);
    expect(await $(".hd-db-row__saved").isExisting()).toBe(false);
    await unlock(home.passphrase);
  });

  it("remembers it again from the database settings, asking for the passphrase only at Save (003 FR-017, #34)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await toggle("Remember the passphrase on this computer");
    // Ticking asks for nothing: the passphrase is asked for at Save.
    expect(await $('[role="alertdialog"]').isExisting()).toBe(false);
    // Save asks in the native dialog, which says what remembering gives away;
    // with nothing queued its stand-in cancels.
    const asked = passphraseTitles().length;
    await clickButton("Save");
    await browser.waitUntil(() => passphraseTitles().length > asked, {
      timeout: 10000,
      timeoutMsg: "Save never asked for the passphrase",
    });
    expect(passphraseTitles().at(-1)).toBe("Remember this database's passphrase?");
    // Canceled: back in the form with nothing saved and the choice still staged.
    await expect($('[role="dialog"]')).toExist();
    await expect($('[role="dialog"] button[type="submit"]')).toBeEnabled();

    answerPassphrase(home.passphrase);
    await clickButton("Save");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    await relaunch();
    expect(await selectedChooserRow()).toBe("Home");
    expect(await asksForPassphrase()).toBe(false);
    await clickButton("Open");
    await waitForCollection();
  });
});

// 009 US3: a database the previous release made is stored in the repository
// (src-tauri/tests/fixtures/releases/0.1.0.hoplodex), and an E2E build has one
// more step than it (009 research.md §12), so opening a copy asks the question.
// The dialogs' texts, roles and keys are in 009 contracts/ui.md §1, §3, §5 and
// §7; their parts are in UpgradeDialogs.test.tsx.
describe("009 US3 - A Beta Tester's Database Survives an Upgrade", () => {
  const FIXTURE_PASSPHRASE = "release fixture 0.1.0";
  const version = (
    JSON.parse(fs.readFileSync(path.join(repoRoot, "package.json"), "utf8")) as {
      version: string;
    }
  ).version;
  const identifier = (
    JSON.parse(fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8")) as {
      identifier: string;
    }
  ).identifier;
  const olderName = "Older collection";
  const strandedName = "Older no backups";
  let older: { path: string; sha256: string; folder: string };
  let stranded: { path: string; sha256: string; folder: string };

  /** The text of the open dialog or alert dialog, whitespace collapsed. */
  async function dialogText(selector: string): Promise<string> {
    return browser.execute(
      (selector: string) =>
        (document.querySelector(selector)?.textContent ?? "").replace(/\s+/g, " ").trim(),
      selector,
    );
  }

  /** The text of the button that has focus, or "" when it isn't a button. */
  async function focusedButton(): Promise<string> {
    return browser.execute(() => {
      const active = document.activeElement;
      return active instanceof HTMLButtonElement ? (active.textContent ?? "").trim() : "";
    });
  }

  /** Whether the chooser is up with `name` selected and says nothing about
   * a failure. */
  async function chooserIsQuiet(name: string): Promise<boolean> {
    await waitForChooser();
    return (
      (await selectedChooserRow()) === name &&
      !(await $('nav[aria-label="Sections"]').isExisting()) &&
      !(await $('.hd-db-row--selected [role="alert"]').isExisting()) &&
      !(await $("body").getText()).includes("HoploDex couldn't")
    );
  }

  /** Puts the two copies on the recent list, which the app reads at start:
   * the native file picker that would add them can't be driven. */
  function registerRecent(entries: { path: string; name: string }[]) {
    const dir = path.join(process.env.HOPLODEX_E2E_CONFIG_HOME!, identifier);
    const file = path.join(dir, "machine.json");
    fs.mkdirSync(dir, { recursive: true });
    const machine = fs.existsSync(file)
      ? (JSON.parse(fs.readFileSync(file, "utf8")) as { recentDatabases?: unknown[] })
      : { version: 1, machineId: randomBytes(16).toString("hex"), recentDatabases: [] };
    machine.recentDatabases = [
      ...entries.map((entry) => ({
        ...entry,
        lastOpenedAt: new Date().toISOString(),
        databaseId: null,
        backupFolder: null,
        passphraseSaved: false,
        leftModifiedAt: null,
        located: false,
      })),
      ...(machine.recentDatabases ?? []),
    ];
    fs.writeFileSync(file, JSON.stringify(machine, null, 2));
  }

  /** Opens the selected chooser row with the fixture's passphrase, and waits
   * for the upgrade question. */
  async function openUntilQuestion() {
    await submitPassphrase(FIXTURE_PASSPHRASE);
    await $('[role="alertdialog"]').waitForExist({ timeout: 10000 });
    await settle();
  }

  before(async () => {
    // Leave a database an earlier test left open, as the menu does.
    if (await $('nav[aria-label="Sections"]').isExisting()) await switchDatabase();

    const documents = scratchDocuments();
    const first = copyReleaseFixture(path.join(documents, "Older"), olderName);
    older = { ...first, folder: path.join(documents, "Older") };
    // Where this copy's "HoploDex backups" folder would be there is a file.
    const second = copyReleaseFixture(path.join(documents, "Stranded"), strandedName);
    stranded = { ...second, folder: path.join(documents, "Stranded") };
    fs.writeFileSync(path.join(stranded.folder, "HoploDex backups"), "not a folder");

    // The app reads machine.json when it starts: end it, add the two
    // copies to the list, and start it again.
    await killApp();
    registerRecent([
      { path: older.path, name: olderName },
      { path: stranded.path, name: strandedName },
    ]);
    await launchApp();
    await browser.reloadSession();
    await browser.waitUntil(
      async () => (await browser.execute(() => document.readyState)) === "complete",
      { timeout: 10000, timeoutMsg: "the restarted app never finished loading" },
    );
    await waitForChooser();
  });

  it("asks before upgrading, with Upgrade focused, and Cancel leaves the file as it was (009 FR-010)", async () => {
    // The first row is selected when the chooser opens, and a selected row has
    // no button to select it with.
    if ((await selectedChooserRow()) !== olderName) await selectChooserRow(olderName);
    await openUntilQuestion();

    const question = await dialogText('[role="alertdialog"]');
    expect(question).toContain(`Upgrade “${olderName}” for HoploDex ${version}?`);
    expect(question).toContain(
      `“${olderName}” was made by an earlier version of HoploDex. To open it, this version needs to upgrade it.`,
    );
    expect(question).toContain(
      `First, HoploDex saves a backup of it as it is now, in ${path.join(older.folder, "HoploDex backups")}.`,
    );
    expect(question).toContain(
      `After the upgrade, earlier versions of HoploDex can open that backup, but not “${olderName}” itself.`,
    );
    expect(await focusedButton()).toBe("Upgrade");

    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
    expect(await chooserIsQuiet(olderName)).toBe(true);
    expect(sha256Of(older.path)).toBe(older.sha256);
  });

  it("upgrades on Enter, opens the collection with the note, and lists the backup made first (009 FR-017, FR-013)", async () => {
    await openUntilQuestion();
    expect(await focusedButton()).toBe("Upgrade");
    // Enter submits the question's form. The embedded WebDriver's key presses
    // are synthetic and submit nothing, so where real input exists it is used
    // (docs/development/real-input.md); elsewhere the button
    // stands in for it.
    if (HAS_REAL_INPUT) await realKey("Return");
    else await clickButton("Upgrade");

    // The copy was locked mid-edit by the earlier version (a policy form half
    // typed): that change survived the upgrade (009 FR-015) and is offered
    // before the collection, as 003 FR-039 has it for any open. Discard it
    // to reach the collection.
    await $('[role="dialog"]').waitForExist({ timeout: 20000 });
    await settle();
    expect(await dialogText('[role="dialog"]')).toContain("Unsaved changes to Range Rider (add)");
    await clickButton("Discard changes");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard changes");
    await waitForCollection();

    // The note, once, in the notes area (009 contracts/ui.md §5).
    const note = await browser.execute(
      () =>
        [...document.querySelectorAll(".hd-db-note")]
          .map((n) => (n.textContent ?? "").replace(/\s+/g, " ").trim())
          .find((text) => text.includes("was upgraded for HoploDex")) ?? "",
    );
    expect(note).toContain(`“${olderName}” was upgraded for HoploDex ${version}.`);
    const named = note.match(
      /A backup of it from before the upgrade is (.+\.hoplodex)\. Earlier versions of HoploDex can open that backup, but not the upgraded database\./,
    );
    expect(named).not.toBeNull();
    const backup = named![1];
    // It is the backup the question promised, made before the file changed.
    expect(path.resolve(path.dirname(backup))).toBe(
      path.resolve(path.join(older.folder, "HoploDex backups")),
    );
    expect(path.basename(backup)).toMatch(
      new RegExp(`^${olderName} .* before ${version}\\.hoplodex$`),
    );
    expect(fs.existsSync(backup)).toBe(true);
    // The folder is the backup location, so the extra sentence is absent.
    expect(note).not.toContain("isn't your backup location");

    // The collection is there.
    await goTo("Collection");
    expect((await listedNames()).length).toBeGreaterThan(0);

    // The restore dialog lists the backup as one made before the upgrade
    // (009 contracts/ui.md §7).
    await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
    await $('[role="dialog"] input[type="radio"]').waitForExist();
    await settle();
    const listed = await browser.execute(() =>
      [...document.querySelectorAll<HTMLInputElement>('[role="dialog"] input[type="radio"]')].map(
        (radio) => (radio.labels?.[0]?.textContent ?? "").replace(/\s+/g, " ").trim(),
      ),
    );
    expect(
      listed.some((label) => label.endsWith(` — before upgrading to HoploDex ${version}`)),
    ).toBe(true);
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    // The upgrade changed the file.
    await switchDatabase();
    expect(sha256Of(older.path)).not.toBe(older.sha256);
  });

  it("offers another folder when the backup can't be saved, and Cancel leaves the file as it was (009 FR-012)", async () => {
    await selectChooserRow(strandedName);
    await openUntilQuestion();
    expect(await focusedButton()).toBe("Upgrade");
    await clickButton("Upgrade");

    await $('[role="dialog"]').waitForExist({ timeout: 10000 });
    await settle();
    const refusal = await dialogText('[role="dialog"]');
    expect(refusal).toContain("Save the backup somewhere else?");
    expect(refusal).toContain(
      `HoploDex couldn't save the backup it makes before upgrading “${strandedName}” in ${path.join(stranded.folder, "HoploDex backups")}:`,
    );
    expect(refusal).toContain(
      `You can save this one backup in a folder you choose instead, or cancel. “${strandedName}” isn't upgraded without a backup.`,
    );
    expect(await focusedButton()).toBe("Choose a folder…");

    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(await chooserIsQuiet(strandedName)).toBe(true);
    expect(sha256Of(stranded.path)).toBe(stranded.sha256);
    expect(fs.readFileSync(path.join(stranded.folder, "HoploDex backups"), "utf8")).toBe(
      "not a folder",
    );
  });

  it("saves the backup in a folder picked in the chooser the backend opens, then upgrades (009 FR-012)", async () => {
    const picked = path.join(scratchDocuments(), "Picked for the upgrade");
    fs.mkdirSync(picked, { recursive: true });
    // Cancel above left it selected, and a selected row has no button to select it with.
    if ((await selectedChooserRow()) !== strandedName) await selectChooserRow(strandedName);
    await openUntilQuestion();
    await clickButton("Upgrade");
    await $('[role="dialog"]').waitForExist({ timeout: 10000 });
    await settle();

    answerChooser(picked);
    await clickButton("Choose a folder…");

    // The fixture's half-typed form is offered before the collection, as above.
    await browser.waitUntil(
      async () => (await dialogText('[role="dialog"]')).includes("Unsaved changes to"),
      { timeout: 20000, timeoutMsg: "the upgrade never opened the database" },
    );
    await clickButton("Discard changes");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard changes");
    await waitForCollection();

    const made = fs.readdirSync(picked).filter((name) => name.includes(" before "));
    expect(made).toHaveLength(1);
    expect(sha256Of(stranded.path)).not.toBe(stranded.sha256);
    await switchDatabase();
  });
});

// 010 US1: About HoploDex, from the chooser and from an open database. It reads
// no database or setting (010 SC-005), so the journey takes the SHA-256 of a
// database file and of machine.json around it. The notices are the
// `dist/notices.json` the E2E build embedded (the generator writes it for this
// build's own target), so the component counts and the per-OS components are
// checked against what this OS ships (010 SC-001, 010 FR-009).
describe("010 US1 - Anyone Running HoploDex Can See Its License and What It Is Built From", () => {
  const SOURCE_URL = "https://github.com/exodious/HoploDex";
  const FILTER = "Find a component";
  const DATABASE = "About";
  const version = (
    JSON.parse(fs.readFileSync(path.join(repoRoot, "package.json"), "utf8")) as {
      version: string;
    }
  ).version;
  const identifier = (
    JSON.parse(fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8")) as {
      identifier: string;
    }
  ).identifier;
  // Read in `before`, so a build without notices fails this journey alone.
  let notices: { components: { name: string }[] };
  let total = 0;
  const lockKeys = {
    key: "l",
    ctrlKey: process.platform !== "darwin",
    metaKey: process.platform === "darwin",
  };

  /** The count line the dialog shows when `query` leaves `shown` of the
   * components (010 contracts/ui.md §2). */
  function countLine(query: string): string {
    const needle = query.trim().toLowerCase();
    const shown = notices.components.filter((c) => c.name.toLowerCase().includes(needle)).length;
    const noun = total === 1 ? "component" : "components";
    return shown === total ? `${total} ${noun}` : `${shown} of ${total} ${noun}`;
  }

  /** The visible text of the open dialog, whitespace collapsed. */
  async function aboutText(): Promise<string> {
    return browser.execute(() =>
      (document.querySelector('[role="dialog"]')?.textContent ?? "").replace(/\s+/g, " ").trim(),
    );
  }

  /** Waits for About's component list: the notices have loaded. */
  async function waitForAbout() {
    await $('[role="dialog"] .hd-about__list').waitForExist({ timeout: 10000 });
    await settle();
  }

  /** The listed components' titles and summaries, in order. */
  async function listed(): Promise<{ name: string; summary: string }[]> {
    return browser.execute(() =>
      [...document.querySelectorAll('[role="dialog"] .hd-about__list .hd-disclosure')].map(
        (row) => ({
          name: row.querySelector(".hd-disclosure__title")?.textContent?.trim() ?? "",
          summary: row.querySelector(".hd-disclosure__summary")?.textContent?.trim() ?? "",
        }),
      ),
    );
  }

  /** The text of the button that has focus, or "" when it isn't a button. */
  async function focusedButton(): Promise<string> {
    return browser.execute(() => {
      const active = document.activeElement;
      return active instanceof HTMLButtonElement ? (active.textContent ?? "").trim() : "";
    });
  }

  /** Types `query` into the filter in one input event, as a paste would, and
   * returns the milliseconds until the count line shows the result, measured
   * in the page. */
  async function typeFilter(query: string): Promise<number> {
    const elapsed = await browser.execute(
      async (query: string, expected: string, field: string) => {
        const label = [...document.querySelectorAll('[role="dialog"] label')].find(
          (l) => l.textContent?.trim() === field,
        ) as HTMLLabelElement;
        const input = document.getElementById(label.htmlFor) as HTMLInputElement;
        const started = performance.now();
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(
          input,
          query,
        );
        input.dispatchEvent(new Event("input", { bubbles: true }));
        return new Promise<number>((resolve) => {
          const check = () => {
            const shown = document.querySelector(".hd-about__count")?.textContent?.trim();
            if (shown === expected) resolve(performance.now() - started);
            else if (performance.now() - started > 5000) resolve(-1);
            else requestAnimationFrame(check);
          };
          check();
        });
      },
      query,
      countLine(query),
      FILTER,
    );
    await settle();
    expect(elapsed).toBeGreaterThanOrEqual(0);
    return elapsed;
  }

  /** Filters by `query`, the result shown within 500 ms of typing (010
   * SC-004). A retry filters by something else first, so that `query` is a
   * change again. */
  async function filterBy(query: string): Promise<number> {
    const elapsed = await expectWithinBudget(`010 SC-004: filter "${query}"`, 500, async (n) => {
      if (n > 0) await typeFilter(query === "" ? "zzzz" : "");
      return typeFilter(query);
    });
    console.log(`010 SC-004: filter "${query}" shown ${elapsed.toFixed(0)} ms after typing`);
    return elapsed;
  }

  /** Opens or closes the disclosure titled `title` in the open dialog, with
   * one click on its button. */
  async function toggleDisclosure(title: string) {
    const clicked = await browser.execute((wanted: string) => {
      const trigger = [
        ...document.querySelectorAll<HTMLElement>('[role="dialog"] .hd-disclosure__trigger'),
      ].find((t) => t.querySelector(".hd-disclosure__title")?.textContent?.trim() === wanted);
      trigger?.click();
      return Boolean(trigger);
    }, title);
    if (!clicked) throw new Error(`no disclosure "${title}"`);
    await settle();
  }

  /** Presses Ctrl/⌘+L on whatever has focus, as the user would. */
  async function pressLockShortcut() {
    await browser.execute((keys) => {
      (document.activeElement ?? document.body).dispatchEvent(
        new KeyboardEvent("keydown", { ...keys, bubbles: true, cancelable: true }),
      );
    }, lockKeys);
  }

  before(async () => {
    // The notices the E2E build embedded (the build writes them for its own
    // target), as they are in the repository's dist/.
    notices = JSON.parse(fs.readFileSync(path.join(repoRoot, "dist", "notices.json"), "utf8"));
    total = notices.components.length;
    // The chooser, whatever an earlier journey left.
    if (await $('nav[aria-label="Sections"]').isExisting()) await switchDatabase();
    await waitForChooser();
  });

  it("opens from the chooser in one action, with the statements, the version, the source address and every component (010 US1-1, US1-6, SC-001, SC-003, SC-004)", async () => {
    // One action: the chooser's button. The list is timed from the click to
    // the first frame that holds it, the notices' first load included.
    const opened = await browser.execute(async () => {
      const button = [...document.querySelectorAll("button")].find(
        (b) => b.textContent?.trim() === "About HoploDex",
      );
      if (!button) return -2;
      // A real click focuses the button where the OS focuses buttons on a
      // click (not macOS); the dialog gives focus back to it on close.
      button.focus();
      const started = performance.now();
      button.click();
      return new Promise<number>((resolve) => {
        const check = () => {
          if (document.querySelector('[role="dialog"] .hd-about__list .hd-disclosure')) {
            resolve(performance.now() - started);
          } else if (performance.now() - started > 5000) resolve(-1);
          else requestAnimationFrame(check);
        };
        check();
      });
    });
    expect(opened).toBeGreaterThanOrEqual(0);
    // 010 SC-004. Measured once, not best of three (docs/development/ci.md):
    // the first open loads the notices, and a second would find them loaded.
    expect(opened).toBeLessThan(1000);
    console.log(`010 SC-004: About's list shown ${opened.toFixed(0)} ms after the click`);
    await waitForAbout();
    await expect($('[role="dialog"] .hd-dialog__title')).toHaveText("About HoploDex");

    // Focus lands on the license disclosure's button once the notices load.
    expect(await focusedButton()).toContain("GNU General Public License, version 3");

    const text = await aboutText();
    expect(text).toContain("HoploDex");
    expect(text).toContain(`Version ${version}`);
    expect(text).toMatch(/Copyright © 2026(–\d{4})? exodious and the HoploDex contributors/);
    expect(text).toContain(
      "HoploDex is free software: you can share it and change it under the terms of the GNU General Public License, version 3 only, as published by the Free Software Foundation.",
    );
    expect(text).toContain(
      "It comes with no warranty, to the extent permitted by law. See the license for details.",
    );
    expect(text).toContain("Additional permission under GNU GPL version 3 section 7");

    // The source and the latest release are links (#256). A click hands the
    // fixed address to the OS's handler (here the E2E opener's log), and the
    // window stays on About.
    const links = await $$('[role="dialog"] a.hd-about__link');
    expect(await links.map((link) => link.getAttribute("href"))).toEqual([
      SOURCE_URL,
      `${SOURCE_URL}/releases/latest`,
    ]);
    const handedOn = logLines("HOPLODEX_E2E_OPENED_LOG").length;
    // One at a time: the backend hands each on from its own thread, so two
    // clicks at once can log out of order, or both on one line.
    for (let i = 0; i < links.length; i++) {
      await links[i]!.click();
      await browser.waitUntil(() => logLines("HOPLODEX_E2E_OPENED_LOG").length > handedOn + i, {
        timeoutMsg: "the project page was not handed to the opener",
      });
    }
    expect(logLines("HOPLODEX_E2E_OPENED_LOG").slice(handedOn)).toEqual([
      SOURCE_URL,
      `${SOURCE_URL}/releases/latest`,
    ]);
    await expect($('[role="dialog"] .hd-dialog__title')).toHaveText("About HoploDex");

    // Every component of the build's notices, and no more (010 SC-001).
    expect(await $(".hd-about__count").getText()).toBe(`${total} components`);
    expect((await listed()).map((row) => row.name)).toEqual(
      notices.components.map((component) => component.name),
    );
  });

  it("shows the license in a second action, and SQLCipher's notice with Zetetic's copyright (010 US1-3, US1-4, SC-003)", async () => {
    await toggleDisclosure("GNU General Public License, version 3");
    const gpl = await $('[role="region"][aria-label="GNU General Public License text"]');
    await gpl.waitForExist();
    expect((await gpl.getText()).trim().startsWith("GNU GENERAL PUBLIC LICENSE")).toBe(true);
    await toggleDisclosure("GNU General Public License, version 3");

    await filterBy("sqlcipher");
    const rows = await listed();
    expect(rows.length).toBeGreaterThan(0);
    const sqlcipher = rows.find((row) => row.name.toLowerCase() === "sqlcipher");
    expect(sqlcipher).toBeDefined();
    await toggleDisclosure(sqlcipher!.name);
    const region = await $(`[role="region"][aria-label="${sqlcipher!.name} license text"]`);
    await region.waitForExist();
    // SQLCipher 4.21.0's text spells it "ZETETIC LLC"; 4.14.0's "Zetetic LLC" would be a stale text.
    expect(await region.getText()).toContain("ZETETIC LLC");
    await toggleDisclosure(sqlcipher!.name);

    await filterBy("zzzz");
    expect(await $("[role='dialog']").getText()).toContain("No component matches “zzzz”.");
    expect(await $('[role="dialog"] .hd-about__list').isExisting()).toBe(false);

    await filterBy("");
    expect(await $(".hd-about__count").getText()).toBe(`${total} components`);
    expect((await listed()).length).toBe(total);
  });

  it("lists the components this OS ships, and not another's (010 SC-001, FR-009)", async () => {
    const none = async (query: string) => {
      await filterBy(query);
      expect(await aboutText()).toContain(`No component matches “${query}”.`);
    };
    const found = async (query: string) => {
      await filterBy(query);
      const rows = await listed();
      expect(rows.length).toBeGreaterThan(0);
      return rows;
    };

    if (process.platform === "linux") {
      expect((await found("webkit2gtk")).map((row) => row.name)).toContain("webkit2gtk");
      await none("objc2");
    } else if (process.platform === "darwin") {
      expect((await found("objc2")).map((row) => row.name)).toContain("objc2");
      await none("webkit2gtk");
    } else {
      const openssl = (await found("openssl")).find((row) => row.name.toLowerCase() === "openssl");
      expect(openssl).toBeDefined();
      expect(openssl!.summary).toMatch(/^3\./);
      expect(openssl!.summary).toContain("Apache-2.0");
      const loader = (await found("webview2")).find(
        (row) => row.name === "Microsoft WebView2 loader",
      );
      expect(loader).toBeDefined();
      expect(loader!.summary).toContain("BSD-3-Clause");
      await none("webkit2gtk");
    }
  });

  it("scrolls the whole list with no frame over 100 ms (010 SC-004)", async () => {
    await filterBy("");
    expect((await listed()).length).toBe(total);
    let frames = 0;
    const longest = await expectWithinBudget(
      "010 SC-004: the longest scroll frame",
      100,
      async () => {
        // One viewport height per animation frame, from the top to the bottom.
        const scrolled = await browser.execute(async () => {
          const body = document.querySelector<HTMLElement>(".hd-dialog__body")!;
          body.scrollTop = 0;
          return new Promise<{ longest: number; frames: number }>((resolve) => {
            let last = performance.now();
            let longest = 0;
            let frames = 0;
            const step = () => {
              const now = performance.now();
              longest = Math.max(longest, now - last);
              last = now;
              frames += 1;
              if (body.scrollTop + body.clientHeight >= body.scrollHeight - 1) {
                resolve({ longest, frames });
                return;
              }
              body.scrollTop += body.clientHeight;
              requestAnimationFrame(step);
            };
            requestAnimationFrame(step);
          });
        });
        frames = scrolled.frames;
        expect(frames).toBeGreaterThan(1);
        return scrolled.longest;
      },
      // Not checked in CI: a GitHub runner is over 100 ms in about one first try in five.
      { skipInCi: true },
    );
    console.log(`010 SC-004: longest of ${frames} scroll frames ${longest.toFixed(0)} ms`);
  });

  it("clears the filter with the first Escape, closes with the second, and returns focus to the button (010 contracts/ui.md §3)", async () => {
    await browser.execute((field: string) => {
      const label = [...document.querySelectorAll('[role="dialog"] label')].find(
        (l) => l.textContent?.trim() === field,
      ) as HTMLLabelElement;
      document.getElementById(label.htmlFor)!.focus();
    }, FILTER);
    await filterBy("zzzz");

    await pressEscape();
    await expect($(".hd-about__count")).toHaveText(`${total} components`);
    expect(await $('[role="dialog"]').isExisting()).toBe(true);

    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(await focusedButton()).toBe("About HoploDex");
  });

  it("opens as tall as it stays once its notices have loaded (#400)", async () => {
    const { first, settled } = await dialogHeightWhenOpened(
      () => clickButton("About HoploDex", { settles: false }),
      { slow: "notices.json" },
    );
    expect(first).toBe(settled);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("opens from the database menu without reading or writing the database or machine.json, and Ctrl/⌘+L locks with it open (010 US1-2, SC-005)", async () => {
    await createDatabase({ name: DATABASE });
    const database = path.join(scratchDocuments(), "HoploDex", `${DATABASE}.hoplodex`);
    const machine = path.join(process.env.HOPLODEX_E2E_CONFIG_HOME!, identifier, "machine.json");
    // Opening and locking a database write both files themselves, so the
    // hashes are taken just around About.
    const before = { database: sha256Of(database), machine: sha256Of(machine) };

    await chooseMenuItem("button.hd-db-menu", "About HoploDex");
    await waitForAbout();
    expect(await focusedButton()).toContain("GNU General Public License, version 3");
    expect(await $(".hd-about__count").getText()).toBe(`${total} components`);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });

    expect(sha256Of(database)).toBe(before.database);
    expect(sha256Of(machine)).toBe(before.machine);

    // Open again: a lock ends the session, and About with it, without asking.
    await chooseMenuItem("button.hd-db-menu", "About HoploDex");
    await waitForAbout();
    await pressLockShortcut();
    await waitForChooser();
    expect(await $('[role="dialog"]').isExisting()).toBe(false);
    expect(await $('[role="alertdialog"]').isExisting()).toBe(false);
  });

  it("opens from the macOS menu bar, from the chooser and with a database open, in HoploDex's own window (010 US1-7)", async function () {
    skipWithoutMacInput(this);
    chooseMenuBarItem(appPid(), "About HoploDex");
    await waitForAbout();
    // The app's own About, not the system's panel: the dialog is the page's,
    // and the app has no other window.
    expect(await $('[role="dialog"] .hd-dialog__title').getText()).toBe("About HoploDex");
    expect((await browser.getWindowHandles()).length).toBe(1);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });

    // A lock leaves the database's row selected, asking for its passphrase.
    if ((await selectedChooserRow()) !== DATABASE) await selectChooserRow(DATABASE);
    await unlock(E2E_PASSPHRASE);
    chooseMenuBarItem(appPid(), "About HoploDex");
    await waitForAbout();
    expect(await $('[role="dialog"] .hd-dialog__title').getText()).toBe("About HoploDex");
    expect((await browser.getWindowHandles()).length).toBe(1);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });
});

/** The troubleshooting log's folder in this run's sandbox (013 FR-006). */
function logFolder() {
  const config = fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8");
  const { identifier } = JSON.parse(config) as { identifier: string };
  return path.join(process.env.HOPLODEX_E2E_CACHE_HOME!, identifier, "logs");
}

function logText() {
  return fs.readFileSync(path.join(logFolder(), "hoplodex.log"), "utf8");
}

/** Starts the app again with `HOPLODEX_LOG` set to `value`, or unset. */
async function relaunchWithLog(value: "off" | "debug" | undefined) {
  if (value === undefined) delete process.env.HOPLODEX_LOG;
  else process.env.HOPLODEX_LOG = value;
  await relaunch();
  await waitForChooser();
}

async function openAboutOnTheChooser() {
  await clickButton("About HoploDex");
  await $(".hd-about__log").waitForExist();
}

// First: the journeys after it save a choice, and the notice is for someone with none.
describe("013 US3 - Told, and able to say no, while it is on by default", () => {
  after(async () => {
    process.env.HOPLODEX_LOG = "off";
    await relaunch();
  });

  it("tells a user once on a 0.x build, turns it off from the notice, and it stays off at the relaunch; tells no one and writes nothing from 1.0.0 (013 US3-1, US3-2, US3-3, US3-5)", async () => {
    await relaunchWithLog(undefined);
    if (!logOnByDefault()) {
      expect(await $(".hd-chooser__notice*=troubleshooting log").isExisting()).toBe(false);
      expect(fs.existsSync(path.join(logFolder(), "hoplodex.log"))).toBe(false);
      return;
    }
    const notice = $(".hd-chooser__notice*=troubleshooting log");
    await notice.waitForExist();
    await expect(notice).toHaveText(expect.stringContaining("designed to leave out"));
    expect(fs.existsSync(path.join(logFolder(), "hoplodex.log"))).toBe(true);

    await clickButton("Turn off");
    await $(".hd-chooser__notice*=its files are deleted").waitForExist();
    expect(fs.existsSync(path.join(logFolder(), "hoplodex.log"))).toBe(false);

    await relaunchWithLog(undefined);
    expect(await $(".hd-chooser__notice*=troubleshooting log").isExisting()).toBe(false);
    expect(fs.existsSync(path.join(logFolder(), "hoplodex.log"))).toBe(false);
  });
});

describe("013 US1 - Gather a log for a repeatable issue", () => {
  after(async () => {
    process.env.HOPLODEX_LOG = "off";
  });

  it("turns the log on from the chooser's About, raises it at once and finds it (013 US1-1, US1-3, US1-4, US1-5, US1-6)", async () => {
    await relaunchWithLog("off");
    await openAboutOnTheChooser();
    await expect($(".hd-about__log")).toHaveText(expect.stringContaining("Off."));

    await clickButton("Turn on");
    await $(".hd-about__log-path").waitForExist();
    const shown = await $(".hd-about__log-path").getText();
    expect(shown).toBe(path.join(logFolder(), "hoplodex.log"));
    expect(logText()).toMatch(/^--- HoploDex .* started \d{4}-\d{2}-\d{2} ---$/m);

    await clickButton("Detailed until you quit");
    await browser.waitUntil(async () =>
      (await $(".hd-about__log").getText()).includes("extra detail"),
    );

    const opened = logLines("HOPLODEX_E2E_OPENED_LOG").length;
    await clickButton("Show log file");
    await browser.waitUntil(() => logLines("HOPLODEX_E2E_OPENED_LOG").length > opened);
    expect(logLines("HOPLODEX_E2E_OPENED_LOG").at(-1)).toBe(shown);

    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });
});

describe("013 US2 - The log is designed to hold nothing sensitive", () => {
  after(async () => {
    process.env.HOPLODEX_LOG = "off";
  });

  it("holds none of a journey's planted text, in the real file of the real app (013 FR-029, SC-002, 013 US4-1)", async () => {
    await relaunchWithLog("debug");
    const planted = {
      database: "DBNAME-PLANTED",
      make: "MAKE-PLANTED",
      model: "MODEL-PLANTED",
      serial: "SERIAL-PLANTED",
      notes: "NOTES-PLANTED",
      document: "DOCUMENT-PLANTED",
    };
    await createDatabase({ name: planted.database });
    await addFirearm({
      make: planted.make,
      model: planted.model,
      serial: planted.serial,
      notes: planted.notes,
      caliber: "9mm",
      type: "Handgun",
    });
    await attachFile('input[aria-label="Attach documents"]', {
      name: `${planted.document}.pdf`,
      type: "application/pdf",
      base64: Buffer.from("%PDF-1.4 planted").toString("base64"),
    });
    await $(`.hd-doc__name=${planted.document}.pdf`).waitForExist();
    const opened = logLines("HOPLODEX_E2E_OPENED_LOG").length;
    await chooseRowAction(`${planted.document}.pdf`, "Open in another app…");
    await browser.waitUntil(() => logLines("HOPLODEX_E2E_OPENED_LOG").length > opened);
    expect(logLines("HOPLODEX_E2E_OPENED_LOG").at(-1)).toContain(planted.document);
    await switchDatabase();

    const text = logText();
    const places = [os.homedir(), process.env.HOPLODEX_E2E_HOME, scratchDocuments()];
    for (const value of [...Object.values(planted), E2E_PASSPHRASE, ...places]) {
      if (value) expect(text).not.toContain(value);
    }
    // Not vacuous: it says what was done, by the shape of where.
    expect(text).toMatch(/\[DEBUG\] creating a database at \S*\*\.hoplodex/);
    expect(text).toMatch(/\[DEBUG\] opening a document in another app/);
    expect(text).toMatch(/\[DEBUG\] closing the database/);
  });
});

// 003 US1's "nothing stored anywhere on the machine", for what the page holds. WebView2's
// general autofill kept what was typed into a record, serial numbers included,
// unencrypted in its profile's `Web Data` (code scanning alert plaintext-lifetime/cwe-312),
// and a page's localStorage and IndexedDB were files in the main web view's profile on every
// OS, past the lock, the close and the quit (code scanning alert plaintext-lifetime/cwe-922).
// The main web view is incognito now, and what an earlier version left in its folder, or on
// macOS in WebKit's persistent store, is deleted at start. At the end of the file, since it
// quits the app.
describe("003 US1 - Protect My Collection With My Own Passphrase", () => {
  /** The main web view's folder. macOS keeps an incognito web view's data nowhere, and kept
   * a persistent one's under ~/Library/WebKit, so there it is empty or missing. */
  const profile = path.join(
    process.env.HOPLODEX_E2E_CACHE_HOME!,
    "io.github.exodious.HoploDex",
    "main-webview",
  );

  /** The files under the main web view's folder, once nothing has changed in them for a
   * second: WebView2's browser process outlives the app a little, writing as it goes. */
  async function settledProfile(): Promise<string[]> {
    const list = () =>
      fs.existsSync(profile)
        ? fs
            .readdirSync(profile, { recursive: true, encoding: "utf-8" })
            .map((file) => path.join(profile, file))
            .filter((file) => fs.statSync(file, { throwIfNoEntry: false })?.isFile())
        : [];
    const shape = () =>
      list()
        .map((file) => `${file}:${fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs}`)
        .join("|");
    let last = shape();
    await browser.waitUntil(
      async () => {
        await new Promise((resolve) => setTimeout(resolve, 1000));
        const now = shape();
        const same = now === last;
        last = now;
        return same;
      },
      { timeout: 60000, interval: 1, timeoutMsg: "the main web view's folder never settled" },
    );
    return list();
  }

  /** Which of `files` hold `text`; one another process holds open counts as holding it. */
  function holding(files: string[], text: string): string[] {
    return files.filter((file) => {
      try {
        return fs.readFileSync(file).includes(text);
      } catch (err) {
        return (err as NodeJS.ErrnoException).code !== "ENOENT";
      }
    });
  }

  /** Quits the app as the user would, and waits for it to end. Nothing is unsaved, so it
   * quits at once: the request isn't followed by a settle, as `requestQuit`'s is, which
   * would find no app. A clean quit lets the web view write its profile. */
  async function quitCleanly() {
    // With nothing open the app may end before it answers; waitForAppToQuit is the check.
    await browser
      .execute(() => {
        const internals = (
          window as unknown as {
            __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
          }
        ).__TAURI_INTERNALS__;
        void internals.invoke("plugin:event|emit", { event: "app:quit-requested", payload: {} });
      })
      .catch(() => {});
    await waitForAppToQuit(30000);
  }

  it("leaves nothing the page typed or stored in the web view's profile after a clean quit", async () => {
    const serial = `PROFILE-${randomBytes(4).toString("hex").toUpperCase()}`;
    await createDatabase({ name: "Profile" });
    await addFirearm({
      make: "ProfileMake",
      model: "ProfileModel",
      serial,
      caliber: "9mm",
      type: "Handgun",
    });
    // What a compromised page could do with a record it reads.
    await browser.executeAsyncScript(
      `const [serial, done] = arguments;
      localStorage.setItem("hd-probe", serial);
      const open = indexedDB.open("hd-probe", 1);
      open.onupgradeneeded = () => open.result.createObjectStore("records");
      open.onsuccess = () => {
        const tx = open.result.transaction("records", "readwrite");
        tx.objectStore("records").put(serial, "serial");
        tx.oncomplete = () => { open.result.close(); done(); };
      };
      open.onerror = () => done();`,
      [serial],
    );
    await quitCleanly();
    const files = await settledProfile();
    console.log(`profile: ${files.length} files in the main web view's folder`);
    expect(holding(files, serial)).toEqual([]);

    // What an earlier version left there goes at the next start. Planted where no web view
    // writes: WebView2 still makes its regular profile's files, `Default/Local Storage`
    // included, when incognito, so a planted file of its own would be made again.
    const earlier = `EARLIER-${randomBytes(4).toString("hex").toUpperCase()}`;
    const planted = path.join(profile, "earlier version", "Local Storage", "leveldb", "000003.log");
    fs.mkdirSync(path.dirname(planted), { recursive: true });
    fs.writeFileSync(planted, earlier);
    await relaunch();
    expect(fs.existsSync(planted)).toBe(false);
    // And the page finds nothing of the last run's.
    expect(
      await browser.executeAsyncScript(
        `const done = arguments[0];
        const kept = localStorage.getItem("hd-probe");
        const open = indexedDB.open("hd-probe");
        open.onupgradeneeded = () => open.transaction.abort();
        open.onsuccess = () => { open.result.close(); done({ kept, indexedDb: true }); };
        open.onerror = () => done({ kept, indexedDb: false });`,
        [],
      ),
    ).toEqual({ kept: null, indexedDb: false });
    await quitCleanly();
    expect(holding(await settledProfile(), earlier)).toEqual([]);
    await relaunch();
  });

  // Before it went incognito, the window used WebKit's persistent default store on macOS,
  // outside its folder: 0.1.0 left the page's localStorage under ~/Library/WebKit/<bundle id>
  // and WebKit's network cache folders under ~/Library/Caches/<bundle id>/WebKit (the
  // layout below is what it left in the macOS VM).
  it("deletes what an earlier version's WebKit store kept, at the next start (macOS)", async function () {
    if (process.platform !== "darwin") return this.skip();
    const earlier = `EARLIER-${randomBytes(4).toString("hex").toUpperCase()}`;
    const origin = randomBytes(32).toString("base64url").slice(0, 43);
    const planted = [
      path.join(
        process.env.HOPLODEX_E2E_HOME!,
        "Library/WebKit/io.github.exodious.HoploDex/WebsiteData/Default",
        origin,
        origin,
        "LocalStorage/localstorage.sqlite3",
      ),
      path.join(
        process.env.HOPLODEX_E2E_CACHE_HOME!,
        "io.github.exodious.HoploDex/WebKit/NetworkCache/Version 17/salt",
      ),
    ];
    for (const file of planted) {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, earlier);
    }
    await relaunch();
    expect(planted.filter((file) => fs.existsSync(file))).toEqual([]);
  });
});
