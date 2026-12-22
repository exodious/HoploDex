import fs from "node:fs";
import path from "node:path";
import {
  $,
  $$,
  E2E_PASSPHRASE,
  addFirearm,
  answerChooser,
  answerPassphrase,
  back,
  browser,
  chooseMenuItem,
  clickButton,
  clickEl,
  createDatabase,
  expect,
  fill,
  isButtonDisabled,
  openFirearm,
  pressEscape,
  scratchDocuments,
  settle,
  switchDatabase,
  toggle,
  unlock,
  waitForChooser,
  waitForCollection,
} from "../support/ui";
import { killApp, relaunchApp } from "../support/app";
import { sandboxPath, seedCollection } from "../support/sandbox";
import { resizeWindow } from "../support/screenshots";
import { sidewaysOverflow, zoomTo } from "../support/zoom";

/**
 * End-to-end coverage of 042 against the real built app. The cycle, its
 * timers, the settle and the notices are tested in Rust over real files; these
 * are the journeys through the screens, the exchange folder and the native
 * passphrase dialog, which only the real app shows. The second computer is a
 * second launch with its own configuration directory (042 research.md §14).
 */

const base = `${scratchDocuments()}/Linked E2E`;
const mine = `${base}/Mine`;
const exchange = `${base}/Exchange`;
const theirs = `${base}/Second computer`;

async function pickPath(button: string, shown: string, path = theirs) {
  answerChooser(path);
  await clickButton(button);
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string) =>
          [...document.querySelectorAll('[role="dialog"] *')].some(
            (el) => el.children.length === 0 && (el.textContent ?? "").includes(wanted),
          ),
        shown,
      ),
    { timeout: 10000, timeoutMsg: `the dialog never showed ${shown}` },
  );
}

describe("042 US1 - Make a Linked Copy and Start Exchanging", () => {
  before(() => {
    for (const folder of [mine, exchange, theirs]) fs.mkdirSync(folder, { recursive: true });
  });

  it("makes a linked copy through the screens and lists both copies (042 FR-013, FR-017)", async () => {
    await createDatabase({ folder: mine, name: "Linked E2E" });
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $('[role="dialog"]').waitForExist();
    await clickButton("Make a linked copy…");
    await $("h2=Make a linked copy").waitForExist();

    await fill("Name of this copy", "First computer");
    await fill("Name of the new copy", "Second computer");
    // The exchange folder is kept as soon as it is picked, and its row goes.
    answerChooser(exchange);
    await clickButton("Choose folder…");
    await $("button=Choose folder…").waitForExist({ reverse: true });
    await pickPath("Choose where to save it…", "Second computer");
    // The passphrase is asked in the native dialog, never in the page.
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Make a linked copy");
    await settle();

    expect(fs.existsSync(`${theirs}/Second computer.hoplodex`)).toBe(true);
    // What to do on the other computer (042 US1-1).
    await $("button=Done").waitForExist();
    expect(await $('[role="dialog"]').getText()).toContain("choose the same exchange folder");
    await clickButton("Done");
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $("h2=Linked copies").waitForExist();
    const listed = await $('[role="dialog"]').getText();
    expect(listed).toContain("First computer");
    expect(listed).toContain("Second computer");
    await pressEscape();
    await waitForCollection();
  });

  it("lists this copy with its exchange folder (042 FR-003)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $("h3=This copy").waitForExist();
    await $(`span=${exchange}`).waitForExist();
    await pressEscape();
  });

  it("lists what is known of each copy, in a narrow window too (042 FR-001)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $("h3=This copy").waitForExist();
    const table = await $('[role="dialog"] table').getText();
    for (const column of ["Made", "First opened", "Last moved", "Last heard from"]) {
      expect(table).toContain(column);
    }
    // The narrowest window the app allows (800px), and 200% zoom: each copy is
    // a block and each value is labelled. The page's
    // own size is what is restored: getWindowSize reports no height here.
    const [width, height] = await browser.execute(() => [window.innerWidth, window.innerHeight]);
    await resizeWindow(800, height);
    try {
      await expect($$("span.hd-link-cell-label")[0]).toBeDisplayed();
      expect(await sidewaysOverflow()).toEqual([]);
      await zoomTo(200);
      await expect($$("span.hd-link-cell-label")[0]).toBeDisplayed();
      expect(await sidewaysOverflow()).toEqual([]);
    } finally {
      await zoomTo(100);
      await resizeWindow(width, height);
    }
    await pressEscape();
  });

  it("tells the first computer that the second opened its copy (042 FR-012)", async function () {
    this.timeout(180000);
    first = process.env.HOPLODEX_E2E_CONFIG_HOME!;
    second = path.join(sandboxPath()!, "second-computer");
    fs.mkdirSync(second, { recursive: true });
    await switchDatabase();

    await switchComputer(second);
    answerChooser(`${theirs}/Second computer.hoplodex`);
    await clickButton("Open another database file…");
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Open…");
    await waitForCollection();
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $("h3=This copy").waitForExist();
    answerChooser(exchange);
    await clickButton("Change…");
    await $(`span=${exchange}`).waitForExist();
    await pressEscape();
    await switchDatabase();

    await openOnFirst();
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $("button=Notices…").waitForExist({ timeout: 20000 });
    await clickButton("Notices…");
    await $("h2=Notices").waitForExist();
    const notices = await $$('[role="dialog"]').map((dialog) => dialog.getText());
    expect(notices.join()).toContain("Second computer was opened for the first time");
    // It is only read: nothing to answer (042 FR-012).
    await expect($("button=Accept")).not.toExist();
    await pressEscape();
    await $("h2=Notices").waitForExist({ reverse: true });
    await pressEscape();
    await $("h2=Linked copies").waitForExist({ reverse: true });
  });
});

/** The first computer's configuration, and the second's. */
let first: string;
let second: string;

/** Ends the app and starts it as the computer with `config`. */
async function switchComputer(config: string) {
  await killApp();
  process.env.HOPLODEX_E2E_CONFIG_HOME = config;
  await relaunchApp();
  await waitForChooser();
}

/** Opens the collection on a computer that already has it in its list. */
async function openOn(config: string) {
  await switchComputer(config);
  answerPassphrase(E2E_PASSPHRASE);
  await clickButton("Open…");
  await waitForCollection();
}

const openOnSecond = () => openOn(second);

async function openOnFirst() {
  await switchComputer(first);
  await unlock(E2E_PASSPHRASE);
  await waitForCollection();
}

async function exchangeNow() {
  await chooseMenuItem("button.hd-db-menu", "Linked copies…");
  await $("h3=This copy").waitForExist();
  await clickButton("Exchange now");
  await pressEscape();
  await $("h2=Linked copies").waitForExist({ reverse: true });
}

async function listed(model: string) {
  await browser.waitUntil(async () => (await $("main").getText()).includes(model), {
    timeout: 20000,
    timeoutMsg: `${model} was never listed`,
  });
}

async function setNotes(model: string, notes: string) {
  await openFirearm(`Marigold ${model}`);
  await clickButton("Edit");
  await fill("Notes", notes);
  await clickButton("Save changes");
  await $("button=Save changes").waitForExist({ reverse: true });
  await back();
}

describe("042 US2 - Changes Flow Both Ways Without Asking", () => {
  it("brings both copies to the same records, each edited and closed in turn", async function () {
    this.timeout(180000);
    await addFirearm({
      make: "Marigold",
      model: "Anvil",
      type: "Rifle",
      caliber: ".22 LR",
      serial: "E2E-1",
    });
    await switchDatabase();

    await openOnSecond();
    await listed("Anvil");
    await addFirearm({
      make: "Marigold",
      model: "Beacon",
      type: "Rifle",
      caliber: ".22 LR",
      serial: "E2E-2",
    });
    await switchDatabase();

    // The read at the open applies the second computer's change unasked.
    await openOnFirst();
    await listed("Beacon");
    await $("button=What changed").waitForExist({ timeout: 20000 });
    await clickButton("What changed");
    await $("h2=What changed").waitForExist();
    expect(await $('[role="dialog"]').getText()).toContain("Beacon");
    await clickButton("Dismiss");
    await switchDatabase();
  });
});

describe("042 US3 - Settle a Conflict", () => {
  it("settles one field changed differently on each, and both match", async function () {
    this.timeout(180000);
    await openOnFirst();
    await setNotes("Anvil", "from the first");
    await setNotes("Beacon", "also from the first");
    await addFirearm({
      make: "Marigold",
      model: "Cedar",
      type: "Rifle",
      caliber: ".22 LR",
      serial: "E2E-3",
    });
    await switchDatabase();

    // The second computer edits before it can read the first's change.
    fs.renameSync(exchange, `${exchange}.away`);
    await openOnSecond();
    await setNotes("Anvil", "from the second");
    await setNotes("Beacon", "only the second wrote this");
    fs.renameSync(`${exchange}.away`, exchange);
    await exchangeNow();
    await $("button=Settle…").waitForExist({ timeout: 20000 });
    await clickButton("Settle…");
    // What applies with the choices is shown on request (042 FR-009).
    await $("button=Show it").waitForExist();
    expect(await $('[role="dialog"]').getText()).toContain(
      "1 other change from other copies applies with these.",
    );
    await clickButton("Show it");
    await $("button=Hide it").waitForExist();
    expect(await $('[role="dialog"]').getText()).toContain("Cedar");
    await clickButton("Take everything theirs");
    await browser.execute(() =>
      [...document.querySelectorAll(".hd-link-record")]
        .find((record) => record.querySelector("h3")?.textContent?.includes("Beacon"))
        ?.querySelector("button")
        ?.click(),
    );
    await clickButton("Apply choices");
    await $("h2=Settle conflicts").waitForExist({ reverse: true, timeout: 20000 });
    await openFirearm("Marigold Anvil");
    await browser.waitUntil(async () => (await $("main").getText()).includes("from the first"));
    await back();
    await switchDatabase();

    await openOnFirst();
    // Only the second computer wrote this, so showing it means its settled
    // file was read and the read at the open is done.
    await openFirearm("Marigold Beacon");
    await browser.waitUntil(
      async () => (await $("main").getText()).includes("only the second wrote this"),
      { timeout: 20000, timeoutMsg: "the second computer's settled file never showed" },
    );
    await back();
    await openFirearm("Marigold Anvil");
    expect(await $("main").getText()).toContain("from the first");
    expect(await $("button=Settle…").isExisting()).toBe(false);
  });
});

/** The names of the files in the exchange folder. */
const exchanged = () => fs.readdirSync(exchange).sort();

async function openLinkedCopies() {
  await chooseMenuItem("button.hd-db-menu", "Linked copies…");
  await $("h3=This copy").waitForExist();
}

/** Clicks the button in the Copies table's row for `name`. */
async function clickOnCopy(name: string) {
  const clicked = await browser.execute((wanted: string) => {
    const row = [...document.querySelectorAll('[role="dialog"] tbody tr')].find(
      (tr) => tr.querySelector("th")?.textContent === wanted,
    );
    const button = row?.querySelector("button");
    button?.click();
    return Boolean(button);
  }, name);
  expect(clicked).toBe(true);
}

async function review() {
  await $("button=Review…").waitForExist({ timeout: 20000 });
  await clickButton("Review…");
  await $("h2=Notices").waitForExist();
  return $('[role="dialog"]').getText();
}

const focused = () => browser.execute(() => document.activeElement?.textContent ?? "");

describe("042 US4 - Answer a Notice and Remove a Lost Copy", () => {
  it("holds the exchange until a new copy is accepted, then removes it", async function () {
    this.timeout(180000);
    await openOnFirst();
    await openLinkedCopies();
    await clickButton("Make a linked copy…");
    await $("h2=Make a linked copy").waitForExist();
    await fill("Name of the new copy", "Third computer");
    const destination = `${base}/Third computer`;
    fs.mkdirSync(destination, { recursive: true });
    await pickPath("Choose where to save it…", "Third computer", destination);
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Make a linked copy");
    await $("button=Done").waitForExist({ timeout: 20000 });
    await clickButton("Done");
    await switchDatabase();

    // Nothing is written while the report is unanswered (042 US4-1).
    await openOnSecond();
    await $("button=Review…").waitForExist({ timeout: 20000 });
    expect(await $("main").parentElement().getText()).toContain(
      "A new copy, “Third computer”, wants to join this collection.",
    );
    expect(await $("main").parentElement().getText()).toContain(
      "Nothing is sent or applied until you answer.",
    );
    const before = exchanged();
    await setNotes("Anvil", "held until answered");
    await exchangeNow();
    expect(exchanged()).toEqual(before);

    // The name and the time are what that copy wrote, as text (042 US4-3).
    const notices = await review();
    expect(notices).toContain("Third computer is a new copy");
    expect(notices).toContain("First computer says this was");
    expect(notices).toContain("Names and dates here are only what that copy claims.");
    expect(await $$('[role="dialog"] a')).toBeElementsArrayOfSize(0);
    await clickButton("Accept");
    await browser.waitUntil(() => exchanged().join() !== before.join(), {
      timeout: 20000,
      timeoutMsg: "nothing was sent after the copy was accepted",
    });
    await pressEscape();
    await $("button=Review…").waitForExist({ reverse: true, timeout: 20000 });

    // Removal says what it can't take back first (042 US4-2).
    await openLinkedCopies();
    await clickOnCopy("Third computer");
    const question = $('[role="alertdialog"]');
    await question.waitForExist();
    expect(await question.getText()).toContain("can't take back");
    await browser.waitUntil(async () => (await focused()) === "Cancel");
    await clickButton("Remove");
    await question.waitForExist({ reverse: true, timeout: 20000 });
    await browser.waitUntil(async () => (await $$('[role="dialog"] tbody button')).length === 1, {
      timeout: 20000,
      timeoutMsg: "the removed copy was still offered for removal",
    });
    await pressEscape();
    await switchDatabase();

    // An accepted removal brings the offer of a new passphrase (042 FR-012).
    await openOnFirst();
    expect(await review()).toContain("Third computer was removed");
    await clickButton("Accept");
    await browser.waitUntil(
      async () => (await $("body").getText()).includes("Consider changing the passphrase"),
      { timeout: 20000, timeoutMsg: "no passphrase change was offered" },
    );
    await pressEscape();
    await switchDatabase();
  });
});

/** The second computer's replacement: the same copy, moved to it. */
let replacement: string;

describe("042 US5 - Move a Copy to a New Computer", () => {
  it("refuses the copy of another computer, moves it here and has it accepted", async function () {
    this.timeout(180000);
    replacement = path.join(sandboxPath()!, "replacement-computer");
    fs.mkdirSync(replacement, { recursive: true });
    await switchComputer(replacement);
    answerChooser(`${theirs}/Second computer.hoplodex`);
    await clickButton("Open another database file…");
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Open…");

    // Refused, with no way to open it anyway (042 US5-1).
    await $("button=Move this copy here…").waitForExist({ timeout: 20000 });
    const row = await $('[role="alert"]').getText();
    expect(row).toContain("belongs to another computer");
    expect(row).not.toMatch(/anyway|take over/i);

    await clickButton("Move this copy here…");
    await $("h2=Move this copy here?").waitForExist();
    expect(await isButtonDisabled("Move")).toBe(true);
    await toggle("This copy is no longer used on any other computer");
    expect(await isButtonDisabled("Move")).toBe(false);
    // The move asks for the passphrase, and the open after it asks again.
    answerPassphrase(E2E_PASSPHRASE, E2E_PASSPHRASE);
    await clickButton("Move");
    await waitForCollection();
    await $("button=Choose folder…").waitForExist({ timeout: 20000 });
    answerChooser(exchange);
    await clickButton("Choose folder…");
    await $("button=Choose folder…").waitForExist({ reverse: true, timeout: 20000 });
    // Until the other copy accepts, the strip says so (042 US5-3).
    const waiting = "Waiting for the other copies to accept this one.";
    await browser.waitUntil(async () => (await $("body").getText()).includes(waiting), {
      timeout: 20000,
      timeoutMsg: "the move never showed as waiting",
    });
    await switchDatabase();

    // The other copy is asked to accept the move.
    await openOnFirst();
    await $("button=Review…").waitForExist({ timeout: 20000 });
    expect(await $("body").getText()).toContain("“Second computer” moved to another computer.");
    expect(await review()).toContain("Second computer moved to another computer");
    await clickButton("Accept");
    await pressEscape();
    await $("button=Review…").waitForExist({ reverse: true, timeout: 20000 });
    await switchDatabase();

    // Its acceptance reaches the moved copy, and the strip clears.
    await openOn(replacement);
    await exchangeNow();
    await browser.waitUntil(async () => !(await $("body").getText()).includes(waiting), {
      timeout: 20000,
      timeoutMsg: "the accepted move still shows as waiting",
    });
    await switchDatabase();
  });
});

describe("042 US6 - Unlink, and See What Has Gone Wrong", () => {
  it("refuses to unlink without the folder, then sends first and leaves no file", async function () {
    this.timeout(180000);
    await openOnFirst();
    await setNotes("Anvil", "sent before unlinking");
    fs.renameSync(exchange, `${exchange}.away`);
    await exchangeNow();
    await browser.waitUntil(
      async () =>
        (await $("body").getText()).includes("Can't reach the exchange folder; your changes wait."),
      { timeout: 20000, timeoutMsg: "the unreachable folder never showed" },
    );

    // Refused and nothing changes; another folder can be chosen (042 US6-1). An
    // absent copy shows when it was last heard from, and can be removed.
    await openLinkedCopies();
    await expect($("button=Change…")).toExist();
    const table = await $('[role="dialog"] tbody').getText();
    expect(table).toMatch(/Second computer.*\d/);
    await expect($("button=Remove…")).toExist();
    await clickButton("Unlink this copy…");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Unlink");
    await $('[role="alertdialog"]').waitForExist({ reverse: true, timeout: 20000 });
    await expect($("h3=This copy")).toExist();
    await expect($("button=Unlink this copy…")).toExist();
    await pressEscape();
    fs.renameSync(`${exchange}.away`, exchange);

    // Sends the unsent change first.
    const before = exchanged();
    await openLinkedCopies();
    await clickButton("Unlink this copy…");
    const question = $('[role="alertdialog"]');
    await question.waitForExist();
    expect(await question.getText()).toContain("Other copies keep working");
    await clickButton("Unlink");
    await $("button=Make a linked copy…").waitForExist({ timeout: 20000 });
    expect(exchanged().filter((name) => !before.includes(name))).not.toEqual([]);
    await pressEscape();
    await switchDatabase();

    // What was sent arrives; the last copy's unlink leaves nothing behind.
    await openOn(replacement);
    await openFirearm("Marigold Anvil");
    await browser.waitUntil(
      async () => (await $("main").getText()).includes("sent before unlinking"),
      { timeout: 20000, timeoutMsg: "the change sent before unlinking never arrived" },
    );
    await back();
    await openLinkedCopies();
    await clickButton("Unlink this copy…");
    await $('[role="alertdialog"]').waitForExist();
    expect(await $('[role="alertdialog"]').getText()).toContain(
      "every file of the link in the folder is securely deleted",
    );
    await clickButton("Unlink");
    await $("button=Make a linked copy…").waitForExist({ timeout: 20000 });
    expect(exchanged()).toEqual([]);
    await pressEscape();
  });
});

// The seeded "Linked collection" lists a copy that no longer matches.
describe("042 US7 - Compare with Another Copy When Copies No Longer Match", () => {
  it("compares, takes what is chosen and makes a new linked copy", async function () {
    this.timeout(240000);
    await killApp();
    const passphrase = seedCollection();
    await relaunchApp();
    await waitForChooser();
    await clickEl('button.hd-db-row__select[aria-label^="Linked collection, "]');
    await unlock(passphrase);
    await waitForCollection();
    await $("button=Review…").waitForExist({ timeout: 20000 });
    await clickButton("Review…");
    await clickButton("Accept");
    await pressEscape();
    await $("button=Settle…").waitForExist({ timeout: 20000 });
    await clickButton("Settle…");
    await clickButton("Take everything theirs");
    await clickButton("Apply choices");
    await $("h2=Settle conflicts").waitForExist({ reverse: true, timeout: 20000 });

    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await clickButton("Compare with another copy…");
    await $("h2=Compare with another copy").waitForExist();
    await clickButton("Next");
    const seed = path.join(sandboxPath()!, "seed", "Linked");
    // This copy's own file is refused as it is chosen, before any passphrase
    // is asked (042 FR-022).
    answerChooser(path.join(seed, "Linked collection.hoplodex"));
    await clickButton("Choose file…");
    await $("p*=That is this collection's own file.").waitForExist();
    expect(await isButtonDisabled("Next")).toBe(true);
    answerChooser(path.join(seed, "other-computers", "Workshop PC", "Linked collection.hoplodex"));
    await clickButton("Choose file…");
    answerPassphrase(passphrase);
    await clickButton("Next");
    await $$('[role="dialog"] [role="radiogroup"]')[0].waitForExist({ timeout: 30000 });
    await clickButton("Keep all mine");
    await clickButton("Apply choices");
    await $("button=Finish").waitForExist({ timeout: 20000 });
    // The scratch copy is gone once the dialog closes.
    await clickButton("Make a linked copy…");
    await $("h2=Make a linked copy").waitForExist();
    await fill("Name of the new copy", "Replacement");
    const destination = path.join(seed, "replacement");
    fs.mkdirSync(destination, { recursive: true });
    await pickPath("Choose where to save it…", "replacement", destination);
    answerPassphrase(passphrase);
    await clickButton("Make a linked copy");
    await $("button=Done").waitForExist({ timeout: 20000 });
    expect(fs.existsSync(path.join(destination, "Replacement.hoplodex"))).toBe(true);
    expect(fs.readdirSync(seed).filter((name) => name.startsWith(".compare-"))).toEqual([]);
    await clickButton("Done");
  });
});
