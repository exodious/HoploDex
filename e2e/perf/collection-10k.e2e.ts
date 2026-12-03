import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execSync } from "node:child_process";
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
  search,
  settle,
} from "../support/ui";
import { chooseImportFiles, tally } from "../support/importExport";
import { writeTableWorkbook } from "../support/spreadsheets";

/**
 * Measures the collection list, or its tiles, at 10,000 firearms (issue #109):
 * how many rows are drawn and how much memory the web view holds, how long a jump
 * takes until a row is in view, the frames of a step scroll through the whole
 * list, a regrouping, a search, and going back to the list from its middle.
 *
 * Opt-in: it lives outside e2e/specs/, so `npm run test:e2e` and CI never run
 * it. Run it with `npm run perf:ui` after `npm run build` (docs/development/
 * testing.md). It asserts nothing about time, since CI skips timing assertions;
 * it prints the numbers, as a table and as JSON in PERF_OUT, for the pull
 * request of a change to the list. What it does assert isn't timing: every row
 * is reachable, a few hundred rows at most are ever drawn, and a regrouping or
 * a search leaves the list with rows.
 *
 *   PERF_ROWS   the number of firearms (default 10000)
 *   PERF_VIEW   "tile" for the tiles (default the list)
 *   PERF_OUT    where the JSON goes (default /tmp/perf-collection-10k.json)
 */
const ROWS = Number(process.env.PERF_ROWS ?? 10000);
const TILES = process.env.PERF_VIEW === "tile";
const OUT = process.env.PERF_OUT ?? path.join(os.tmpdir(), "perf-collection-10k.json");
/** More than a window of rows or tiles ever is; the list isn't drawn whole. */
const MOST_DRAWN = 400;
const ROW = "tr.hd-row, .hd-tile-card";

/** The web view's memory in MB: the resident set of its processes (Linux, macOS),
 * or the working set and private bytes of the WebView2 processes (Windows). */
function webViewMemory(): string {
  try {
    if (process.platform === "win32") {
      const out = execSync(
        'powershell -NoProfile -Command "$p = Get-Process msedgewebview2 -ErrorAction SilentlyContinue; ' +
          "'{0}/{1}' -f [int](($p | Measure-Object WorkingSet64 -Sum).Sum/1MB), [int](($p | Measure-Object PrivateMemorySize64 -Sum).Sum/1MB)\"",
        { encoding: "utf-8" },
      ).trim();
      return `${out} MB (working set/private)`;
    }
    if (process.platform === "darwin") {
      let kb = 0;
      for (const line of execSync("ps -axo rss=,command=", { encoding: "utf-8" }).split("\n")) {
        if (line.includes("com.apple.WebKit.WebContent")) kb += Number(line.trim().split(/\s+/)[0]);
      }
      return `${Math.round(kb / 1024)} MB`;
    }
    let kb = 0;
    for (const entry of fs.readdirSync("/proc")) {
      if (!/^\d+$/.test(entry)) continue;
      try {
        if (!/WebKitWebProces/.test(fs.readFileSync(`/proc/${entry}/comm`, "utf-8"))) continue;
        const rss = /VmRSS:\s+(\d+) kB/.exec(fs.readFileSync(`/proc/${entry}/status`, "utf-8"));
        if (rss) kb += Number(rss[1]);
      } catch {
        // the process is gone
      }
    }
    return `${Math.round(kb / 1024)} MB`;
  } catch {
    return "unknown";
  }
}

const drawn = () => browser.execute((sel: string) => document.querySelectorAll(sel).length, ROW);

/** Waits for the page's own work, then times `action` to a row in view. */
async function timed(action: () => Promise<unknown>): Promise<number> {
  const start = Date.now();
  await action();
  await browser.waitUntil(
    () =>
      browser.execute((sel: string) => {
        return [...document.querySelectorAll(sel)].some((row) => {
          const box = row.getBoundingClientRect();
          return box.bottom > 0 && box.top < window.innerHeight;
        });
      }, ROW),
    { timeout: 60000, timeoutMsg: "no row came into view" },
  );
  await settle(60000);
  return Date.now() - start;
}

const jump = (fraction: number) =>
  browser.execute((f: number) => {
    window.scrollTo(0, (document.documentElement.scrollHeight - window.innerHeight) * f);
  }, fraction);

describe(`Collection list at ${ROWS} firearms, ${TILES ? "tiles" : "list"} (issue #109, opt-in)`, () => {
  const result: Record<string, unknown> = { rows: ROWS, view: TILES ? "tiles" : "list" };

  before(async function () {
    this.timeout(60 * 60 * 1000);
    await createDatabase();
    const makes = ["Ruger", "Smith & Wesson", "Glock", "Sig Sauer", "Remington", "Winchester"];
    const calibers = ["9mm", ".308 Winchester", ".22 LR", ".45 ACP", "12 gauge", ".223 Remington"];
    const types = ["Handgun", "Rifle", "Shotgun"];
    const rows = [
      [
        "make",
        "model",
        "serial_number",
        "no_serial_attested",
        "caliber",
        "firearm_type",
        "estimated_value",
        "notes",
      ],
    ];
    for (let i = 0; i < ROWS; i += 1) {
      rows.push([
        makes[i % makes.length]!,
        `Model ${i % 997}`,
        `PERF-${String(i).padStart(6, "0")}`,
        "FALSE",
        calibers[i % calibers.length]!,
        types[i % types.length]!,
        String(100 + (i % 5000)),
        i % 7 === 0 ? "A note about this firearm for the search to look through." : "",
      ]);
    }
    const file = path.join(os.tmpdir(), `perf-collection-${process.pid}.xlsx`);
    writeTableWorkbook(file, rows);
    const start = Date.now();
    await clickButton("Import");
    await chooseImportFiles(file);
    await clickButton("Import", { settles: false });
    await $(".hd-tally").waitForExist({
      timeout: 30 * 60 * 1000,
      timeoutMsg: "import never ended",
    });
    result.imported = await tally("added");
    result.importMs = Date.now() - start;
    await clickButton("Done");
    fs.rmSync(file, { force: true });
    expect(result.imported).toBe(ROWS);
  });

  after(() => {
    fs.writeFileSync(OUT, JSON.stringify(result, null, 2));
    console.log(`\nPerf numbers (${OUT}):`);
    console.table(
      Object.entries(result).map(([name, value]) => ({
        name,
        value: typeof value === "object" ? JSON.stringify(value) : String(value),
      })),
    );
  });

  it("opens the list, and every row is reachable", async function () {
    this.timeout(30 * 60 * 1000);
    await browser.setTimeout({ script: 30 * 60 * 1000 });
    await goTo("Accessories");
    const start = Date.now();
    await goTo("Collection");
    // The page's list is fetched when it opens, which takes a while at this size.
    await browser.waitUntil(
      async () => {
        try {
          await choose(TILES ? "Tiles" : "List");
          return true;
        } catch {
          return false;
        }
      },
      { timeout: 120000, timeoutMsg: "the collection page never opened" },
    );
    await groupBy("None");
    await $$(ROW)[0]!.waitForExist({ timeout: 120000 });
    await settle(60000);
    result.openMs = Date.now() - start;
    result.drawnAtTop = await drawn();
    result.memoryAtTop = webViewMemory();
    result.domElements = await browser.execute(() => document.querySelectorAll("*").length);
    expect(result.drawnAtTop).toBeLessThan(MOST_DRAWN);

    result.jumpToEndMs = await timed(() => jump(1));
    // The last row is drawn, numbered as the last: all ROWS can be reached.
    await browser.waitUntil(
      () =>
        browser.execute((rows: number) => {
          const last = [...document.querySelectorAll("tr.hd-row, li[aria-posinset]")].at(-1);
          return (
            Number(last?.getAttribute("aria-rowindex") ?? last?.getAttribute("aria-posinset")) ===
            rows + (last?.tagName === "TR" ? 1 : 0)
          );
        }, ROWS),
      { timeout: 30000, timeoutMsg: "the last firearm was never drawn" },
    );
    result.jumpToMiddleMs = await timed(() => jump(0.5));
    result.jumpToTopMs = await timed(() => jump(0));
    result.drawnAfterJumps = await drawn();
    expect(result.drawnAfterJumps).toBeLessThan(MOST_DRAWN);
  });

  it("scrolls through the whole list a screen and a half at a time", async function () {
    this.timeout(30 * 60 * 1000);
    result.step = await browser.execute(async () => {
      const frame = () => new Promise<number>((resolve) => requestAnimationFrame(resolve));
      window.scrollTo(0, 0);
      await frame();
      await frame();
      const gaps: number[] = [];
      let last = await frame();
      let most = 0;
      const start = performance.now();
      for (let y = 0; y < document.documentElement.scrollHeight; y += 1500) {
        window.scrollTo(0, y);
        const now = await frame();
        gaps.push(now - last);
        last = now;
        most = Math.max(most, document.querySelectorAll("tr.hd-row, .hd-tile-card").length);
        if (performance.now() - start > 5 * 60 * 1000) break;
      }
      gaps.sort((a, b) => a - b);
      return {
        frames: gaps.length,
        p50Ms: Math.round(gaps[Math.floor(gaps.length / 2)] ?? 0),
        p95Ms: Math.round(gaps[Math.floor(gaps.length * 0.95)] ?? 0),
        worstMs: Math.round(gaps[gaps.length - 1] ?? 0),
        mostDrawn: most,
      };
    });
    result.memoryAfterScroll = webViewMemory();
    expect((result.step as { mostDrawn: number }).mostDrawn).toBeLessThan(MOST_DRAWN);
  });

  it("regroups, searches and goes back to the list", async function () {
    this.timeout(30 * 60 * 1000);
    await jump(0.3);
    result.groupByTypeMs = await timed(() => groupBy("Type"));
    expect(await drawn()).toBeGreaterThan(0);
    result.groupByNoneMs = await timed(() => groupBy("None"));
    expect(await drawn()).toBeGreaterThan(0);
    result.memoryAfterRegroup = webViewMemory();

    result.searchNarrowMs = await timed(() => search("PERF-000042"));
    expect(await drawn()).toBeGreaterThan(0);
    result.searchBroadMs = await timed(() => search("Ruger"));
    expect(await drawn()).toBeGreaterThan(0);
    result.searchClearMs = await timed(() => search(""));
    expect(await drawn()).toBeLessThan(MOST_DRAWN);

    if (!TILES) {
      // Open a record from the middle of the list and come back (#270).
      await jump(0.5);
      await settle();
      // The row opened, and where it was in the view: restoration goes back to
      // the row, so the page's own scroll position may differ once re-measured.
      const opened = await browser.execute(() => {
        const head = document.querySelector("thead th")!.getBoundingClientRect().bottom;
        const name = [...document.querySelectorAll<HTMLElement>(".hd-row__name")].find(
          (n) => n.getBoundingClientRect().top > head + 20,
        )!;
        const row = name.closest("tr")!;
        name.click();
        return { index: row.getAttribute("aria-rowindex"), top: row.getBoundingClientRect().top };
      });
      await $("#record-name").waitForExist({ timeout: 30000 });
      const start = Date.now();
      await back();
      await browser.waitUntil(
        () =>
          browser.execute((want: { index: string | null; top: number }) => {
            const row = document.querySelector(`tr[aria-rowindex="${want.index}"]`);
            return row !== null && Math.abs(row.getBoundingClientRect().top - want.top) <= 4;
          }, opened),
        { timeout: 60000, timeoutMsg: "the list was not scrolled back to the row opened" },
      );
      result.backToMiddleMs = Date.now() - start;
    }
    expect((await $$(ROW)).length).toBeGreaterThan(0);
  });
});
