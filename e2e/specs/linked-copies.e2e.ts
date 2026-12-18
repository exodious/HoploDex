import fs from "node:fs";
import {
  $,
  E2E_PASSPHRASE,
  answerChooser,
  answerPassphrase,
  browser,
  chooseMenuItem,
  clickButton,
  createDatabase,
  expect,
  fill,
  pressEscape,
  scratchDocuments,
  settle,
  waitForCollection,
} from "../support/ui";

/**
 * End-to-end coverage of 042 against the real built app. The cycle, its
 * timers, the settle and the notices are tested in Rust over real files; this
 * is the journey of making a linked copy through the screens, the exchange
 * folder and the native passphrase dialog, which only the real app shows.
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

describe("042 US1 - Work on a linked copy of a collection on a second computer", () => {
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
    await $("h2=Make a linked copy").waitForExist({ reverse: true });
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
