import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  $,
  $$,
  back,
  browser,
  choose,
  clickButton,
  createDatabase,
  expect,
  goTo,
  groupBy,
  settle,
} from "../support/ui";
import { expectWithinBudget } from "../support/budgets";
import { auditBar } from "../support/review";
import { chooseImportFiles } from "../support/importExport";
import { resizeWindow } from "../support/screenshots";
import { writeTableWorkbook } from "../support/spreadsheets";
import { realKey, skipWithoutRealInput } from "../support/realInput";

/**
 * Browsing a collection of hundreds of firearms, in groups of three (001 US2):
 * what windowing the list and the tiles (#109) must still show. Seeded through the Import dialog,
 * the way a real collection arrives. The 10,000-item numbers are the opt-in
 * perf spec's (`npm run perf:ui`), not a test's.
 */
const ROWS = 900;
const MAKES = 300;
/** Drawn at once: a window of rows is a few dozen, so this is generous. */
const MOST_DRAWN = 300;

const makeName = (i: number) => `Make ${String(i % MAKES).padStart(3, "0")}`;
/** Every fifth model is long enough to wrap, so that rows and tiles differ in
 * height as a real collection's do (the first and the last are not among them). */
const modelName = (i: number) =>
  i % 5 === 2 ? `Model ${i} Competition Series Long Slide Target Edition Special` : `Model ${i}`;
/** Sorted by make and then model, as the list is by default, the last of them. */
const FIRST = "Make 000 Model 0";
const LAST = `Make ${MAKES - 1} Model ${ROWS - 1}`;

const drawn = () =>
  browser.execute(() => document.querySelectorAll("tr.hd-row, .hd-tile-card").length);

/** The top of the row or tile named `wanted`, from the top of the window, or null
 * when it isn't drawn. */
const topOf = (wanted: string) =>
  browser.execute((name: string) => {
    const el = [...document.querySelectorAll<HTMLElement>(".hd-row__name, .hd-tile__name")].find(
      (e) => e.textContent?.trim() === name,
    );
    return el ? Math.round(el.getBoundingClientRect().top) : null;
  }, wanted);

/** Opens the first record whose name is in the window, below the table's heading
 * (or the tiles' top bar), and reports its name and where its top was. */
const openFirstInView = () =>
  browser.execute(() => {
    const head = document.querySelector("thead th")?.getBoundingClientRect().bottom ?? 80;
    const name = [...document.querySelectorAll<HTMLElement>(".hd-row__name, .hd-tile__name")].find(
      (b) => b.getBoundingClientRect().top > head + 20,
    )!;
    const top = Math.round(name.getBoundingClientRect().top);
    name.click();
    return { name: name.textContent?.trim() ?? "", top };
  });

/** Scrolls to the end of the page until it stays there: the page's height is
 * settled as the rows that were never drawn are measured. Each poll checks
 * whether the last one's scroll is still at the end before scrolling again, since
 * the rows it drew are measured in the frames after it, so polls are a few frames
 * apart. */
async function scrollToEnd() {
  await browser.waitUntil(
    () =>
      browser.execute(() => {
        const stayed =
          window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 1;
        window.scrollTo(0, document.documentElement.scrollHeight);
        return stayed;
      }),
    { timeout: 10000, interval: 250, timeoutMsg: "the end of the list was never reached" },
  );
  await settle();
}

/** Whether a row's or tile's name `wanted` is drawn, and wholly in the window. */
async function inView(wanted: string): Promise<boolean> {
  return browser.execute((name: string) => {
    const el = [...document.querySelectorAll<HTMLElement>(".hd-row__name, .hd-tile__name")].find(
      (e) => e.textContent?.trim() === name,
    );
    if (!el) return false;
    const box = el.getBoundingClientRect();
    return box.top >= 0 && box.bottom <= window.innerHeight;
  }, wanted);
}

async function names(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll(".hd-row__name, .hd-tile__name")].map(
      (el) => el.textContent?.trim() ?? "",
    ),
  );
}

describe("001 US2 - Browse, Search, and Group the Collection", () => {
  before(async function () {
    this.timeout(180000);
    await createDatabase();
    const calibers = ["9mm", ".308 Winchester", ".22 LR", ".45 ACP", "12 gauge"];
    const types = ["Handgun", "Rifle", "Shotgun"];
    const rows = [
      ["make", "model", "serial_number", "no_serial_attested", "caliber", "firearm_type"],
    ];
    for (let i = 0; i < ROWS; i += 1) {
      rows.push([
        makeName(i),
        modelName(i),
        `LC-${String(i).padStart(6, "0")}`,
        "FALSE",
        calibers[i % calibers.length]!,
        types[i % types.length]!,
      ]);
    }
    const file = path.join(os.tmpdir(), `large-collection-${process.pid}.xlsx`);
    writeTableWorkbook(file, rows);
    await clickButton("Import");
    await chooseImportFiles(file);
    await clickButton("Import", { settles: false });
    await $(".hd-tally").waitForExist({ timeout: 120000, timeoutMsg: "import never finished" });
    await clickButton("Done");
    fs.rmSync(file, { force: true });
    await goTo("Accessories");
    await goTo("Collection");
    await choose("List");
    await groupBy("None");
  });

  // 036 SC-005, FR-019: starting an audit and moving a step are actions, within
  // the second at the collection's size (docs/development/ci.md, "Timing budgets").
  it("starts an audit and moves a step within a second, over every row (036 SC-005, FR-019)", async () => {
    await $(`.hd-row__name=${FIRST}`).waitForExist({ timeout: 30000 });
    await expectWithinBudget(
      "036 SC-005: Audit shows its first step over",
      1000,
      async (attempt) => {
        const started = Date.now();
        // The run a try leaves is held, so a later try starts over.
        await clickButton(attempt === 0 ? "Audit" : "Start over", { settles: false });
        await $("#record-name").waitForExist({ timeout: 10000 });
        const took = Date.now() - started;
        expect((await auditBar()).position).toBe(`1 of ${ROWS}`);
        await clickButton("Close", { settles: false });
        await $(".hd-audit-bar").waitForExist({ reverse: true });
        return took;
      },
    );
    await clickButton("Resume audit", { settles: false });
    await $("#record-name").waitForExist({ timeout: 10000 });
    await expectWithinBudget("036 SC-005: Next shows the next step over", 1000, async () => {
      const before = (await auditBar()).position;
      const started = Date.now();
      await clickButton("Next", { settles: false });
      await browser.waitUntil(async () => (await auditBar()).position !== before, {
        timeout: 10000,
      });
      return Date.now() - started;
    });
    await clickButton("Close", { settles: false });
    await $(".hd-audit-bar").waitForExist({ reverse: true });
  });

  it("draws a few hundred of the rows at most, reaches the last one, and comes back to the first (#109)", async () => {
    await $(`.hd-row__name=${FIRST}`).waitForExist({ timeout: 30000 });
    expect(await drawn()).toBeGreaterThan(0);
    expect(await drawn()).toBeLessThan(MOST_DRAWN);
    expect(await inView(LAST)).toBe(false);
    // The table says how many rows it has: its heading row and the firearms.
    expect(await $("table.hd-table").getAttribute("aria-rowcount")).toBe(String(1 + ROWS));

    await scrollToEnd();
    await $(`.hd-row__name=${LAST}`).waitForExist({ timeout: 10000 });
    expect(await inView(LAST)).toBe(true);
    expect(await drawn()).toBeLessThan(MOST_DRAWN);
    expect(await names()).not.toContain(FIRST);
    const lastRow = await browser.execute(
      () => document.querySelector("tr.hd-row:last-of-type")?.getAttribute("aria-rowindex") ?? null,
    );
    expect(lastRow).toBe(String(1 + ROWS));

    await browser.execute(() => window.scrollTo(0, 0));
    await $(`.hd-row__name=${FIRST}`).waitForExist({ timeout: 10000 });
    expect(await inView(FIRST)).toBe(true);
  });

  it("keeps each group's title stuck under the heading, with hundreds of groups, and in the narrow window (#109)", async () => {
    await groupBy("Make");
    await $$(".hd-group-row")[0]!.waitForExist();
    expect(await $("table.hd-table").getAttribute("aria-rowcount")).toBe(String(1 + MAKES + ROWS));
    // Every group is there, drawn or not, each a named row group.
    await expect($$(".hd-group-row")).toBeElementsArrayOfSize(MAKES);
    expect(await drawn()).toBeLessThan(MOST_DRAWN);

    /** Scrolls to `fraction` of the page and reports the title stuck under the
     * heading row, and the group of the first row below it. */
    const stuckAt = async (fraction: number) => {
      await browser.execute((f: number) => {
        window.scrollTo(0, (document.documentElement.scrollHeight - window.innerHeight) * f);
      }, fraction);
      await settle();
      return browser.execute(() => {
        const head = document.querySelector("thead th")!.getBoundingClientRect();
        const x = head.left + 10;
        const below = document.elementFromPoint(x, head.bottom + 4);
        const title = below?.closest(".hd-group-row");
        const rows = [...document.querySelectorAll<HTMLElement>("tr.hd-row")].filter(
          (r) => r.getBoundingClientRect().top >= head.bottom + 1,
        );
        return {
          title: title?.querySelector("span[id]")?.textContent ?? null,
          firstRow: rows[0]?.querySelector(".hd-row__name")?.textContent?.trim() ?? null,
          headCovered:
            document.elementFromPoint(x, head.top + head.height / 2)?.closest("th") === null,
        };
      });
    };

    for (const fraction of [0.1, 0.37, 0.5, 0.83, 1]) {
      const { title, firstRow, headCovered } = await stuckAt(fraction);
      expect(title).not.toBeNull();
      expect(headCovered).toBe(false);
      // Whichever group is at the top, its title is the one stuck, and the
      // rows under it are its own (or the next group's, where it ends).
      expect(
        firstRow?.startsWith(title!) || Number(title!.slice(5)) < Number(firstRow!.slice(5, 8)),
      ).toBe(true);
    }

    await resizeWindow(800, 700);
    try {
      expect(await $("table.hd-table").getAttribute("aria-rowcount")).toBe(
        String(1 + MAKES + ROWS),
      );
      expect(
        await browser.execute(
          () => getComputedStyle(document.querySelector("th.hd-col--type")!).display,
        ),
      ).toBe("none");
      for (const fraction of [0.3, 0.9]) {
        const { title, headCovered } = await stuckAt(fraction);
        expect(title).not.toBeNull();
        expect(headCovered).toBe(false);
      }
      // The table still fits the window: no column of its own in the title rows.
      expect(
        await browser.execute(
          () =>
            document.querySelector("table.hd-table")!.getBoundingClientRect().right <=
            window.innerWidth,
        ),
      ).toBe(true);
    } finally {
      await resizeWindow(1280, 900);
    }
  });

  it("keeps the focused row, and goes back to where the list was scrolled (#109)", async () => {
    await groupBy("None");
    await browser.execute(() => window.scrollTo(0, 0));
    await $(`.hd-row__name=${FIRST}`).waitForExist({ timeout: 10000 });

    // A row's name takes the focus, and the page is scrolled a long way off.
    await browser.execute(() => {
      document.querySelector<HTMLElement>(".hd-row__name")!.focus();
    });
    await browser.execute(() =>
      window.scrollTo(0, (document.documentElement.scrollHeight - window.innerHeight) * 0.6),
    );
    await settle();
    const kept = await browser.execute(() => {
      const active = document.activeElement as HTMLElement | null;
      return {
        onName: active?.classList.contains("hd-row__name") ?? false,
        text: active?.textContent?.trim(),
      };
    });
    expect(kept).toEqual({ onName: true, text: FIRST });
    expect(await drawn()).toBeLessThan(MOST_DRAWN);

    // Open a record from where the list is, and come back to the same place. The
    // rows are of different heights, and those above are not measured again, so
    // it is the row's key that finds the place, not the pixel.
    await browser.execute(
      () => document.activeElement instanceof HTMLElement && document.activeElement.blur(),
    );
    const opened = await openFirstInView();
    await $("#record-name").waitForExist({ timeout: 10000 });
    await back();
    await $(`.hd-row__name=${opened.name}`).waitForExist({ timeout: 10000 });
    await browser.waitUntil(
      async () => Math.abs(((await topOf(opened.name)) ?? Infinity) - opened.top) <= 4,
      { timeout: 10000, timeoutMsg: `${opened.name} was not back at ${opened.top}` },
    );
  });

  it("moves the focus from a row that has scrolled out of the window to the next one by Tab (#109)", async function () {
    skipWithoutRealInput(this);
    await browser.execute(() => window.scrollTo(0, 0));
    await $(`.hd-row__name=${FIRST}`).waitForExist({ timeout: 10000 });
    await browser.execute(() => {
      document.querySelector<HTMLElement>(".hd-row__name")!.focus();
      window.scrollTo(0, (document.documentElement.scrollHeight - window.innerHeight) * 0.5);
    });
    await settle();

    await realKey("Tab");
    await realKey("Tab");

    const focus = await browser.execute(() => {
      const active = document.activeElement as HTMLElement | null;
      return {
        inRow: active?.closest("tr.hd-row") !== null,
        drawn: active ? document.contains(active) : false,
        row: active?.closest("tr")?.getAttribute("aria-rowindex") ?? null,
      };
    });
    expect(focus.drawn).toBe(true);
    expect(focus.inRow).toBe(true);
    // The first row is row 2 (the heading is row 1): two Tabs reach the next row.
    expect(Number(focus.row)).toBeGreaterThanOrEqual(2);
    expect(Number(focus.row)).toBeLessThanOrEqual(4);
  });

  it("draws only the tiles near the viewport, and reaches the last one (#109)", async () => {
    await choose("Tiles");
    await $$(".hd-tile-card")[0]!.waitForExist({ timeout: 30000 });
    expect(await drawn()).toBeGreaterThan(0);
    expect(await drawn()).toBeLessThan(MOST_DRAWN);

    await scrollToEnd();
    await $(`.hd-tile__name=${LAST}`).waitForExist({ timeout: 10000 });
    expect(await inView(LAST)).toBe(true);
    expect(await drawn()).toBeLessThan(MOST_DRAWN);
    expect(await names()).not.toContain(FIRST);

    // Grouped, a heading for every group is there, drawn tiles or not.
    await groupBy("Make");
    await expect($$("section.hd-group h2.hd-group__title")).toBeElementsArrayOfSize(MAKES);
    expect(await drawn()).toBeLessThan(MOST_DRAWN);
    await scrollToEnd();
    await $(`.hd-tile__name=${LAST}`).waitForExist({ timeout: 10000 });
    expect(await inView(LAST)).toBe(true);
  });

  it("goes back to the same tile at the same place after opening a record from far down (#109)", async () => {
    for (const grouping of ["None", "Make"]) {
      await groupBy(grouping);
      await browser.execute(() => window.scrollTo(0, 0));
      await $$(".hd-tile-card")[0]!.waitForExist({ timeout: 10000 });
      await browser.execute(() =>
        window.scrollTo(0, (document.documentElement.scrollHeight - window.innerHeight) * 0.6),
      );
      await settle();

      const opened = await openFirstInView();
      await $("#record-name").waitForExist({ timeout: 10000 });
      await back();
      await $(`.hd-tile__name=${opened.name}`).waitForExist({ timeout: 10000 });
      await browser.waitUntil(
        async () => Math.abs(((await topOf(opened.name)) ?? Infinity) - opened.top) <= 4,
        { timeout: 10000, timeoutMsg: `${grouping}: ${opened.name} was not back at ${opened.top}` },
      );
    }
  });
});
