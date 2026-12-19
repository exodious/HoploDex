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
  openFirearm,
  pressEscape,
  scratchDocuments,
  settle,
  switchDatabase,
  unlock,
  waitForChooser,
  waitForCollection,
} from "../support/ui";
import { killApp, relaunchApp } from "../support/app";
import { sandboxPath, seedCollection } from "../support/sandbox";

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

async function openOnSecond() {
  await switchComputer(second);
  answerPassphrase(E2E_PASSPHRASE);
  await clickButton("Open…");
  await waitForCollection();
}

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
    first = process.env.HOPLODEX_E2E_CONFIG_HOME!;
    second = path.join(sandboxPath()!, "second-computer");
    fs.mkdirSync(second, { recursive: true });
    await addFirearm({
      make: "Marigold",
      model: "Anvil",
      type: "Rifle",
      caliber: ".22 LR",
      serial: "E2E-1",
    });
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
    answerChooser(path.join(seed, "other-computers", "Workshop PC", "Linked collection.hoplodex"));
    await clickButton("Choose file…");
    answerPassphrase(passphrase);
    await clickButton("Next");
    await $$('[role="dialog"] [role="radiogroup"]')[0].waitForExist({ timeout: 30000 });
    await browser.execute(() =>
      document
        .querySelectorAll<HTMLInputElement>('[role="radiogroup"] label:first-child input')
        .forEach((radio) => radio.click()),
    );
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
