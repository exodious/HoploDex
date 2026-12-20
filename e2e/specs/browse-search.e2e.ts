import {
  $,
  $$,
  addFirearm,
  back,
  browser,
  choose,
  dialogFieldError,
  expect,
  filter,
  goTo,
  groupBy,
  listedNames,
  settle,
  sortBy,
  sortName,
  toggle,
} from "../support/ui";
import {
  E2E_PASSPHRASE,
  createDatabase,
  invokeCommand,
  search,
  switchDatabase,
  unlock,
} from "../support/ui";
import { chooseMenuItem, clickButton, fill, selectOption, titleBlock } from "../support/ui";
import {
  auditBar,
  changedTag,
  createDatedOptic,
  filterBy,
  isoDaysFromNow,
  listedLines,
  overdueLines,
  openRecordNamed,
  selectionBox,
  selectionStatus,
  shownDay,
} from "../support/review";
import {
  addLocation,
  clickRowButton,
  factValue,
  groupTitles,
  locationRow,
} from "../support/locations";
import { resizeWindow } from "../support/screenshots";
import { realClick, realKey, skipWithoutRealInput } from "../support/realInput";

/**
 * End-to-end coverage of 001 US2's acceptance scenarios (001 spec.md),
 * driven against the real built app through its embedded WebDriver server.
 * Seeds its own uniquely-named records rather than assuming an empty
 * collection. See e2e/support/ui.ts for why interactions go through page JS.
 */
describe("001 US2 - Browse, Search, and Group the Collection (was us2-browse-search)", () => {
  // Each spec's session starts at the chooser with no databases (wdio.conf.ts).
  before(async () => {
    await createDatabase();
  });

  before(async () => {
    await addFirearm({
      make: "BrowseSig",
      model: "P226",
      caliber: "9mm-Browse",
      type: "Handgun",
      serial: "BR-001",
    });
    await back();
    await addFirearm({
      make: "BrowseRuger",
      model: "10-22-Browse",
      caliber: ".22 LR",
      type: "Rifle",
      serial: "BR-002",
      notes: "distinctivenotecrackedhandle",
    });
    await back();
    await addFirearm({
      make: "BrowseMossberg",
      model: "500-Browse",
      caliber: "9mm-Browse",
      type: "Shotgun",
      serial: "BR-003",
    });
    await back();
  });

  it("shows the same firearms in both list and tile view, groups them by type and searches notes (001 US2-1 to US2-3 and US2-5)", async () => {
    await search("Browse");
    const inList = await listedNames();
    expect(inList).toEqual(
      expect.arrayContaining([
        "BrowseSig P226",
        "BrowseRuger 10-22-Browse",
        "BrowseMossberg 500-Browse",
      ]),
    );

    await choose("Tiles");
    await expect($$(".hd-tile")).toBeElementsArrayOfSize(3);
    expect((await listedNames()).sort()).toEqual([...inList].sort());

    await choose("List");
    await expect($(".hd-table")).toExist();

    // 001 US2-2: the type headings render (the grouping itself is a backend rule).
    await groupBy("Type");
    await expect($("h2.hd-group__title*=Handgun")).toExist();
    await expect($("h2.hd-group__title*=Rifle")).toExist();
    await expect($("h2.hd-group__title*=Shotgun")).toExist();
    await groupBy("None");
    await expect($$("h2.hd-group__title")).toBeElementsArrayOfSize(0);

    // 001 US2-3: a notes search narrows the list to the matching firearm.
    await search("distinctivenotecrackedhandle");
    expect(await listedNames()).toEqual(["BrowseRuger 10-22-Browse"]);

    // 001 US2-5: clearing the search shows the full collection again.
    await search("");
    expect(await listedNames()).toEqual(expect.arrayContaining(inList));
  });

  // Issue #51: one table for the whole list, so a column is where it was in
  // every group, and its heading row and the current group's title stay in view
  // under the top bar however far the list is scrolled. Sticky positioning is
  // the engine's, so this is checked in the real app.
  it("keeps one set of columns and a sticky heading and group title down a long grouped list (#51)", async () => {
    // Setup, not timed: thirty more firearms of the three types, through the
    // backend, so the list is longer than the window.
    const listed = (await invokeCommand("list_firearm_types", {})) as {
      types: { id: number; name: string }[];
    };
    const typeIds = ["Handgun", "Rifle", "Shotgun"].map(
      (name) => listed.types.find((type) => type.name === name)!.id,
    );
    for (let i = 0; i < 30; i++) {
      await invokeCommand("create_firearm", {
        input: {
          make: "ScrollMake",
          model: `Model ${String(i).padStart(2, "0")}`,
          serialNumber: `SCR-${i}`,
          noSerialAttested: false,
          caliber: i % 2 ? "9mm" : ".308 Winchester",
          firearmTypeId: typeIds[i % 3],
          status: "active",
          estimatedValue: 100 + i,
        },
      });
    }
    // The collection page loads its list when it opens.
    await goTo("Accessories");
    await goTo("Collection");
    await search("ScrollMake");
    await choose("List");
    await groupBy("Type");
    await expect($$(".hd-table")).toBeElementsArrayOfSize(1);
    await expect($$(".hd-group-row")).toBeElementsArrayOfSize(3);

    // The table rounds its corners with `contain: paint`, not `overflow: clip`,
    // which made every batch of rows and every scrolled frame of a 10,000-row
    // list about a tenth slower (collection.css, "List view").
    const clipping = await browser.execute(() => {
      const style = getComputedStyle(document.querySelector(".hd-table")!);
      return `${style.overflowX}/${style.contain}`;
    });
    expect(clipping).toBe("visible/paint");

    // Anything in a row that takes focus, such as a "Mounted on" link, scrolls
    // clear of both sticky rows as the name does (collection.css). The rows
    // here hold no mounts, so a link and a button are put in one to look at.
    const margins = await browser.execute(() => {
      const cell = document.querySelector<HTMLElement>(".hd-row td")!;
      const probes = ["a", "button"].map((tag) => cell.appendChild(document.createElement(tag)));
      const result = [document.querySelector(".hd-row__name")!, ...probes].map(
        (el) => getComputedStyle(el).scrollMarginTop,
      );
      probes.forEach((el) => el.remove());
      return result;
    });
    expect(parseFloat(margins[0])).toBeGreaterThan(100);
    expect(margins).toEqual([margins[0], margins[0], margins[0]]);

    // The Caliber column starts and ends in the same place in every group.
    const columns = await browser.execute(() =>
      [...document.querySelectorAll<HTMLElement>("th.hd-col--caliber, td.hd-col--caliber")].map(
        (cell) => {
          const box = cell.getBoundingClientRect();
          return `${Math.round(box.left)}+${Math.round(box.width)}`;
        },
      ),
    );
    expect(columns.length).toBeGreaterThan(20);
    expect(new Set(columns).size).toBe(1);

    // Scrolled into the second group, the heading row sits just under the top
    // bar and the second group's title just under that, each uncovered by the
    // rows passing beneath.
    const stuck = await browser.execute(() => {
      const titles = [...document.querySelectorAll<HTMLElement>(".hd-group-row")];
      const second = titles[1];
      const topbar = document.querySelector(".hd-topbar")!.getBoundingClientRect().bottom;
      const head = document.querySelector<HTMLElement>("th.hd-col--caliber")!;
      const headHeight = head.getBoundingClientRect().height;
      window.scrollTo({
        top: window.scrollY + second.getBoundingClientRect().top - topbar - headHeight + 150,
        behavior: "instant",
      });
      const x = head.getBoundingClientRect().left + 10;
      const at = (y: number) => document.elementFromPoint(x, y);
      return {
        topbar,
        headTop: head.getBoundingClientRect().top,
        headCovered: at(topbar + headHeight / 2)?.closest("th") !== head,
        groupAtTop: at(topbar + headHeight + 8)?.closest(".hd-group-row")?.textContent ?? null,
        secondTitle: second.textContent,
        scrolled: window.scrollY,
      };
    });
    expect(stuck.scrolled).toBeGreaterThan(300);
    expect(Math.abs(stuck.headTop - stuck.topbar)).toBeLessThanOrEqual(1);
    expect(stuck.headCovered).toBe(false);
    expect(stuck.groupAtTop).toBe(stuck.secondTitle);
  });

  // #114: Radix gave focus back to a menu's button with a plain focus(), and
  // WebKitGTK rang it after a mouse choice. Only real input shows it: the
  // walk's synthetic pointerdown and WebDriver's clicks don't.
  it("returns focus to the Group by and Database buttons with the ring only after a key (#114)", async function () {
    skipWithoutRealInput(this);
    const trigger = 'button[aria-haspopup="menu"][aria-label^="Group by"]';
    const focusOn = (selector: string) =>
      browser.execute((css: string) => {
        const active = document.activeElement;
        return {
          onButton: active === document.querySelector(css),
          ring: active?.matches(":focus-visible") ?? false,
        };
      }, selector);
    const menuClosed = () => $('[role="menu"]').waitForExist({ reverse: true, timeout: 5000 });

    await realClick(trigger);
    await realClick('[role="menuitemradio"]*=Type');
    await menuClosed();
    expect(await focusOn(trigger)).toEqual({ onButton: true, ring: false });

    // A key choice: the ring shows, so a keyboard user sees where they are.
    await realKey("Return");
    await $('[role="menu"]').waitForDisplayed({ timeout: 5000 });
    await realKey("Down");
    await realKey("Return");
    await menuClosed();
    expect(await focusOn(trigger)).toEqual({ onButton: true, ring: true });

    await realClick(trigger);
    await $('[role="menu"]').waitForDisplayed({ timeout: 5000 });
    await realKey("Escape");
    await menuClosed();
    expect(await focusOn(trigger)).toEqual({ onButton: true, ring: true });

    // A click elsewhere closes the Database menu without ringing its button.
    await realClick("button.hd-db-menu");
    await $('[role="menu"]').waitForDisplayed({ timeout: 5000 });
    await realClick("h1");
    await menuClosed();
    expect(await focusOn("button.hd-db-menu")).toEqual({ onButton: true, ring: false });

    // A dialog closed with the mouse gives focus back to its button the same way.
    await realClick("button=Add firearm");
    await $('[role="dialog"]').waitForDisplayed({ timeout: 5000 });
    await realClick("button=Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 5000 });
    const afterDialog = await browser.execute(() => ({
      name: document.activeElement?.textContent?.trim(),
      ring: document.activeElement?.matches(":focus-visible") ?? false,
    }));
    expect(afterDialog).toEqual({ name: "Add firearm", ring: false });

    await groupBy("None");
  });

  // #363: the page used to stop at 1180px, so a wider window only added
  // empty margins either side of the list.
  it("widens the page with a wider window (#363)", async () => {
    const [width, height] = await browser.execute(() => [window.innerWidth, window.innerHeight]);
    const original = { width, height };
    await resizeWindow(1700, original.height);
    try {
      const page = await browser.execute(() => {
        const main = document.querySelector<HTMLElement>(".hd-main")!;
        return {
          main: main.getBoundingClientRect().width,
          room: main.parentElement!.clientWidth,
          rem: parseFloat(getComputedStyle(document.documentElement).fontSize),
        };
      });
      expect(page.main).toBeGreaterThan(1180);
      expect(Math.abs(page.main - Math.min(page.room, 100 * page.rem))).toBeLessThanOrEqual(1);
    } finally {
      await resizeWindow(original.width, original.height);
    }
  });

  // #108: the window's minimum width is 800px (main.rs); the top bar used to
  // run past it, so the page scrolled sideways. At the end of the file because
  // it rewrites the tab counts in place to the widest ones a person could see.
  it("keeps the top bar and the page inside the window at its minimum width (#108, #363)", async () => {
    // getWindowSize reports no height without screenshots' window manager
    // setup, so the size to restore is the page's own.
    const [width, height] = await browser.execute(() => [window.innerWidth, window.innerHeight]);
    const original = { width, height };
    await resizeWindow(800, original.height);
    try {
      await widestTabCounts();
      const fit = await browser.execute(() => {
        // The widest Coverage pill, in the first row: the table used to cut
        // it off at its right edge.
        const coverage = document.querySelector(".hd-table td.hd-col--coverage");
        coverage?.replaceChildren();
        const pill = document.createElement("span");
        pill.className = "hd-badge hd-badge--warn";
        const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        icon.setAttribute("width", "16");
        icon.setAttribute("height", "16");
        pill.append(icon, "Under-insured");
        coverage?.append(pill);
        const table = document.querySelector(".hd-table")!.getBoundingClientRect();
        const clipped = [...document.querySelectorAll<HTMLElement>(".hd-table td, .hd-table th")]
          .filter((cell) => cell.scrollWidth > cell.clientWidth)
          .map((cell) => `${cell.className}: ${cell.textContent?.slice(0, 30)}`);
        const inner = document.querySelector<HTMLElement>(".hd-topbar__inner")!;
        return {
          clipped,
          // The columns together fill the table (a group title that spanned
          // the hidden columns made the table add one of its own).
          headRight: [...document.querySelectorAll(".hd-table th")]
            .filter((th) => getComputedStyle(th).display !== "none")
            .reduce((right, th) => Math.max(right, th.getBoundingClientRect().right), 0),
          pillRight: pill.getBoundingClientRect().right,
          tableRight: table.right,
          innerWidth: window.innerWidth,
          pageWidth: document.documentElement.scrollWidth,
          barWidth: inner.scrollWidth,
          barClient: inner.clientWidth,
          wordmark: getComputedStyle(document.querySelector(".hd-brand__name")!).display,
        };
      });
      expect(fit.innerWidth).toBeLessThan(900);
      expect(fit.pageWidth).toBeLessThanOrEqual(fit.innerWidth);
      expect(fit.barWidth).toBeLessThanOrEqual(fit.barClient);
      expect(fit.wordmark).toBe("none");
      // And nothing in the collection table is cut off at that width.
      expect(fit.clipped).toEqual([]);
      expect(fit.pillRight).toBeLessThanOrEqual(fit.tableRight);
      expect(fit.headRight).toBeGreaterThanOrEqual(fit.tableRight - 2);

      // #363: a long caliber shows whole at this width, wrapping in its cell,
      // and so does every cell's text at a larger text size. A range's box is
      // where the text is laid out, whether or not a box around it clips it.
      const cutOff = () =>
        browser.execute(() =>
          // The selection box's label is screen-reader text, laid out off its box.
          [...document.querySelectorAll<HTMLElement>(".hd-table td:not(.hd-col--select)")]
            .filter((cell) => cell.clientWidth > 0)
            .filter((cell) => {
              const range = document.createRange();
              range.selectNodeContents(cell);
              const text = range.getBoundingClientRect();
              const box = cell.getBoundingClientRect();
              return text.width > 0 && (text.left < box.left - 1 || text.right > box.right + 1);
            })
            .map((cell) => `${cell.className}: ${cell.textContent?.slice(0, 40)}`),
        );
      await browser.execute(() => {
        const cell = document.querySelector(".hd-table td.hd-col--caliber")!;
        (cell.querySelector("*") ?? cell).textContent = ".300 Winchester Magnum (.300 Win Mag)";
      });
      expect(await cutOff()).toEqual([]);
      await browser.execute(() => (document.documentElement.style.fontSize = "150%"));
      try {
        expect(await cutOff()).toEqual([]);
      } finally {
        await browser.execute(() => (document.documentElement.style.fontSize = ""));
      }
    } finally {
      await resizeWindow(original.width, original.height);
    }
  });

  // #382: the top bar's full form (wordmark, labelled tabs, Import and Export
  // in words) needs more room than the 900px where it used to start, so a
  // window from there to about 1090px scrolled sideways with the color-mode
  // switch off-screen. Larger text puts ordinary windows in that band: a
  // 1280px window at 125% text size is 1012-1024 CSS px, and 1600px at 150%
  // about 1060. After the #108 test, since it too keeps the widest counts.
  it("keeps the top bar and the page inside the window from 800px up (#382)", async () => {
    const [width, height] = await browser.execute(() => [window.innerWidth, window.innerHeight]);
    const original = { width, height };
    await widestTabCounts();
    const overflowing: object[] = [];
    try {
      for (const target of [800, 901, 1000, 1024, 1060, 1089, 1150, 1199, 1200, 1201, 1220, 1280]) {
        await resizeWindow(target, original.height);
        const fit = await browser.execute(() => {
          const inner = document.querySelector<HTMLElement>(".hd-topbar__inner")!;
          const toggle = document
            .querySelector(".hd-topbar__tools .hd-segmented")!
            .getBoundingClientRect();
          return {
            innerWidth: window.innerWidth,
            // What the stylesheet's breakpoint sees: WebKit on macOS leaves a
            // space-taking scrollbar out of it, though innerWidth counts it.
            fullBarWidth: window.matchMedia("(min-width: 1200px)").matches,
            pageWidth: document.documentElement.scrollWidth,
            barWidth: inner.scrollWidth,
            barClient: inner.clientWidth,
            toggleRight: toggle.right,
            toggleWidth: toggle.width,
            wordmark: getComputedStyle(document.querySelector(".hd-brand__name--wide")!).display,
          };
        });
        if (
          fit.pageWidth > fit.innerWidth ||
          // The default window keeps the full bar where the page gets 1200 CSS
          // px (a frame or a scrollbar can leave it less).
          (fit.fullBarWidth && fit.wordmark === "none") ||
          fit.barWidth > fit.barClient ||
          fit.toggleWidth === 0 ||
          fit.toggleRight > fit.innerWidth
        )
          overflowing.push(fit);
      }
      expect(overflowing).toEqual([]);
    } finally {
      await resizeWindow(original.width, original.height);
    }
  });
});

/** Rewrites the top bar's tab counts in place to the widest a person could
 * see: four digits on each count and on Insurance's attention badge. */
const widestTabCounts = () =>
  browser.execute(() => {
    for (const count of document.querySelectorAll(".hd-tab__count")) count.textContent = "9999";
    const insurance = [...document.querySelectorAll(".hd-tab")].find((tab) =>
      tab.textContent?.startsWith("Insurance"),
    )!;
    const alert = insurance.querySelector(".hd-tab__alert") ?? document.createElement("span");
    alert.className = "hd-tab__alert hd-num";
    alert.textContent = "9999";
    insurance.append(alert);
  });

/** The quiet lines under each listed record's serial, or on each tile (022
 * contracts/ui-sort.md §4), in order. */
const sortLines = () =>
  browser.execute(() =>
    [...document.querySelectorAll(".hd-row__names .hd-mountline, .hd-tile__meta")]
      .map((el) => el.textContent?.trim() ?? "")
      .filter((text) => /^(Paid|Acquired|Made in|Added|Changed) /.test(text)),
  );

/** The lines `dates` would show, formatted in the page as the app formats a
 * date (`formatDate`), so the check holds in any locale. */
const acquiredLines = (dates: string[]) =>
  browser.execute(
    (isoDates: string[]) =>
      isoDates.map(
        (iso) =>
          `Acquired ${new Intl.DateTimeFormat(undefined, {
            year: "numeric",
            month: "short",
            day: "numeric",
            timeZone: "UTC",
          }).format(new Date(`${iso}T00:00:00Z`))}`,
      ),
    dates,
  );

/** The firearm type's id by its name. */
async function typeId(name: string): Promise<number> {
  const listed = (await invokeCommand("list_firearm_types", {})) as {
    types: { id: number; name: string }[];
  };
  return listed.types.find((type) => type.name === name)!.id;
}

// 022's journeys share 001 US2's database. The firearms are made through the
// backend: the form is not under test here.
describe("022 US1 - See the Most Valuable Firearms First", () => {
  before(async () => {
    const handgun = await typeId("Handgun");
    const rifle = await typeId("Rifle");
    const firearms: [string, number, number | null, string | null][] = [
      ["Cheap", handgun, 300, "2019-03-02"],
      ["Dear", rifle, 2400, "2024-11-15"],
      ["Mid", handgun, 950, "2021-06-30"],
      ["Unvalued", rifle, null, null],
    ];
    for (const [model, firearmTypeId, estimatedValue, acquisitionDate] of firearms) {
      await invokeCommand("create_firearm", {
        input: {
          make: "Sortco",
          model,
          serialNumber: `SRT-${model}`,
          noSerialAttested: false,
          caliber: "9mm",
          firearmTypeId,
          status: "active",
          estimatedValue,
          acquisitionDate,
        },
      });
    }
    // The collection page loads its list when it opens. The real-input test
    // above, which skips without real input, is what ungroups it on Linux.
    await goTo("Accessories");
    await goTo("Collection");
    await choose("List");
    await groupBy("None");
    await search("Sortco");
  });

  it("sorts by Est. value from the keyboard, highest first and the unvalued last, then lowest first, and keeps it across pages (022 US1-1, US1-2, US1-5)", async () => {
    expect(await sortName()).toBe("Sort by, Make & model, a to z");
    await browser.execute(() =>
      document
        .querySelector<HTMLElement>('button[aria-haspopup="menu"][aria-label^="Sort by"]')!
        .focus(),
    );
    await browser.keys(["Enter"]);
    await $('[role="menu"]').waitForExist({ timeout: 5000 });
    await browser.waitUntil(
      () => browser.execute(() => document.activeElement?.textContent?.trim() === "Make & model"),
      { timeout: 5000, timeoutMsg: "the menu didn't open on its checked item" },
    );
    await browser.keys(["ArrowDown"]);
    await browser.keys(["Enter"]);
    await settle();

    expect(await sortName()).toBe("Sort by, Est. value, highest first");
    expect(await listedNames()).toEqual([
      "Sortco Dear",
      "Sortco Mid",
      "Sortco Cheap",
      "Sortco Unvalued",
    ]);

    await sortBy("Lowest first");
    expect(await listedNames()).toEqual([
      "Sortco Cheap",
      "Sortco Mid",
      "Sortco Dear",
      "Sortco Unvalued",
    ]);

    await goTo("Accessories");
    await goTo("Collection");
    expect(await sortName()).toBe("Sort by, Est. value, lowest first");
    expect(await listedNames()).toEqual([
      "Sortco Cheap",
      "Sortco Mid",
      "Sortco Dear",
      "Sortco Unvalued",
    ]);
  });
});

describe("022 US2 - Find What Was Bought, Added or Changed Most Recently", () => {
  it("sorts by Date acquired, newest first, with the date under each serial and on each tile (022 US2-1, US2-7)", async () => {
    await sortBy("Date acquired");
    expect(await listedNames()).toEqual([
      "Sortco Dear",
      "Sortco Mid",
      "Sortco Cheap",
      "Sortco Unvalued",
    ]);
    expect(await sortLines()).toEqual(
      await acquiredLines(["2024-11-15", "2021-06-30", "2019-03-02"]),
    );

    await choose("Tiles");
    expect(await listedNames()).toEqual([
      "Sortco Dear",
      "Sortco Mid",
      "Sortco Cheap",
      "Sortco Unvalued",
    ]);
    expect(await sortLines()).toEqual(
      await acquiredLines(["2024-11-15", "2021-06-30", "2019-03-02"]),
    );
    await choose("List");
  });
});

describe("022 US3 - Sort Within Groups, Search Results and Disposed Firearms", () => {
  it("orders each group's firearms by the sort, the groups in their usual order (022 US3-1, US3-2)", async () => {
    await sortBy("Est. value");
    await groupBy("Type");
    const groups = await browser.execute(() =>
      [...document.querySelectorAll("tbody")]
        .filter((body) => body.querySelector(".hd-group__title"))
        .map((body) => [
          body.querySelector(".hd-group__title span")?.textContent?.trim() ?? "",
          ...[...body.querySelectorAll(".hd-row__name")].map((n) => n.textContent?.trim() ?? ""),
        ]),
    );
    expect(groups).toEqual([
      ["Handgun", "Sortco Mid", "Sortco Cheap"],
      ["Rifle", "Sortco Dear", "Sortco Unvalued"],
    ]);
    await groupBy("None");
  });
});

describe("022 US4 - Return to the Usual Order", () => {
  it("returns to make and model order with Make & model (022 US4-1)", async () => {
    await sortBy("Make & model");
    expect(await sortName()).toBe("Sort by, Make & model, a to z");
    expect(await listedNames()).toEqual([
      "Sortco Cheap",
      "Sortco Dear",
      "Sortco Mid",
      "Sortco Unvalued",
    ]);
  });
});

describe("022 US5 - Sort the Accessories Page the Same Way", () => {
  before(async () => {
    for (const [model, estimatedValue] of [
      ["Low", 100],
      ["High", 1450],
      ["None", null],
    ] as const) {
      await invokeCommand("create_accessory", {
        input: { accessoryKindId: 1, make: "Sortacc", model, status: "active", estimatedValue },
      });
    }
    // Locking and opening again loads the accessories made through the
    // backend; the open starts the collection's sort over (022 US4-3, FR-009).
    await sortBy("Est. value");
    await switchDatabase();
    await unlock(E2E_PASSPHRASE);
    expect(await sortName()).toBe("Sort by, Make & model, a to z");
    await goTo("Accessories");
    await choose("List");
    await search("Sortacc");
  });

  it("sorts the Accessories page by Value, with no Year of manufacture, and leaves the collection's sort alone (022 US5-1, US5-2, US5-3)", async () => {
    expect(await sortName()).toBe("Sort by, Make & model, a to z");
    await sortBy("Value");
    expect(await sortName()).toBe("Sort by, Value, highest first");
    expect(await listedNames()).toEqual([
      "Sortacc High · Optic",
      "Sortacc Low · Optic",
      "Sortacc None · Optic",
    ]);
    const fields = await browser.execute(async () => {
      const trigger = document.querySelector(
        'button[aria-haspopup="menu"][aria-label^="Sort by"]',
      )!;
      trigger.dispatchEvent(
        new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerType: "mouse" }),
      );
      await new Promise((resolve) => setTimeout(resolve, 300));
      return [...document.querySelectorAll('[role="menuitemradio"]')].map((m) =>
        m.textContent?.trim(),
      );
    });
    expect(fields).not.toContain("Year of manufacture");
    expect(fields).toContain("Value");
    await browser.keys(["Escape"]);
    await settle();

    await goTo("Collection");
    expect(await sortName()).toBe("Sort by, Make & model, a to z");
  });
});

describe("023 US3 - Record a Physical Check of the Collection", () => {
  it("marks ticked rows verified after asking, and Undo puts the days back (023 US3-2, US3-3)", async () => {
    await goTo("Collection");
    await search("");
    // Space on a box is Vitest's (CollectionPage.test.tsx): WebDriver's keys
    // aren't real input (docs/development/real-input.md).
    await (await selectionBox("BrowseSig P226")).click();
    await (await selectionBox("BrowseRuger 10-22-Browse")).click();
    expect(await selectionStatus()).toBe("2 selected");

    await clickButton("Mark verified");
    await $('[role="alertdialog"]').waitForExist();
    expect(await $('[role="alertdialog"]').getText()).toContain("Mark 2 records verified today?");
    await clickButton("Mark verified");
    await browser.waitUntil(async () => (await selectionStatus()) === "Marked 2 verified.", {
      timeoutMsg: `the bar read "${await selectionStatus()}"`,
    });

    await clickButton("Undo");
    await browser.waitUntil(async () => (await selectionStatus()) === "Undone.");
    await openRecordNamed("BrowseSig P226");
    expect(await titleBlock("Last verified")).toBe("Never");
    await back();
  });

  it("marks one record verified from its page, with what is mounted on it (023 US3-1, US3-4)", async () => {
    const listed = (await invokeCommand("list_firearms", {
      input: { query: "BrowseMossberg" },
    })) as { groups: { firearms: { id: number }[] }[] };
    const host = listed.groups[0].firearms[0].id;
    await createDatedOptic({ make: "VerifyE2E", model: "Red dot" }).then((id) =>
      invokeCommand("mount_record", {
        input: { item: { kind: "accessory", id }, host: { kind: "firearm", id: host } },
      }),
    );
    await goTo("Collection");
    await openRecordNamed("BrowseMossberg 500-Browse");
    expect(await titleBlock("Last verified")).toBe("Never");
    await clickButton("Mark verified");
    const today = await shownDay(isoDaysFromNow(0));
    await browser.waitUntil(async () => (await titleBlock("Last verified")) === today, {
      timeoutMsg: "Mark verified never dated the record today",
    });
    await goTo("Accessories");
    await search(""); // 022 US5 leaves the page searched
    await openRecordNamed("VerifyE2E Red dot");
    expect(await titleBlock("Last verified")).toBe(today);
  });
});

describe("036 US1 - Audit the inventory one item at a time", () => {
  it("walks the list on screen, marks and undoes a step, and resumes where it stopped (036 US1-1 to US1-4, US2-1, FR-004, FR-010)", async () => {
    await goTo("Collection");
    // 036 FR-001: the Audit button doesn't push the default window's toolbar
    // onto a second row. The size is set here, since an earlier resize test
    // leaves Windows' window narrower than it started.
    await resizeWindow(1200, 800);
    await search("");
    const rows = await browser.execute(() =>
      [".hd-search", ".hd-toolbar__end"].map((selector) => {
        const box = document.querySelector(selector)!.getBoundingClientRect();
        return Math.round(box.top + box.height / 2);
      }),
    );
    expect(Math.abs(rows[0] - rows[1])).toBeLessThan(10);
    await search("Browse");
    await clickButton("Audit");
    await $(".hd-audit-bar").waitForExist();
    const first = await auditBar();
    // Records already verified today are passed over, so it may not stand at the first.
    expect(first.position).toMatch(/^\d+ of \d+$/);

    await clickButton("Mark verified & next");
    await browser.waitUntil(async () => (await auditBar()).position !== first.position, {
      timeoutMsg: "Mark verified & next never moved on",
    });
    expect((await auditBar()).status).toMatch(/^Marked .* verified\.$/);

    await clickButton("Undo");
    await browser.waitUntil(async () => (await auditBar()).status === "Undone.");
    expect((await auditBar()).position).toBe(first.position);

    await clickButton("Next");
    const second = (await auditBar()).position;
    expect(second).not.toBe(first.position);
    await clickButton("Close");
    await $(".hd-audit-bar").waitForExist({ reverse: true });
    await clickButton("Resume audit");
    await $(".hd-audit-bar").waitForExist();
    expect((await auditBar()).position).toBe(second);
    await clickButton("Close");
  });
});

describe("036 US5 - See what the audit found", () => {
  it("finishes with a summary that counts what was skipped (036 US5-1, FR-016)", async () => {
    await goTo("Collection");
    await search("BrowseSig");
    // The run the first test left is held, so a new one is Start over.
    await clickButton("Start over");
    await $(".hd-audit-bar").waitForExist();
    await clickButton("Finish");
    await $(".hd-audit-summary").waitForExist();
    expect(await $(".hd-audit-summary__line").getText()).toBe(
      "0 verified · 1 skipped · 0 already verified today",
    );
    await clickButton("Back to Collection");
    await $(".hd-audit-summary").waitForExist({ reverse: true });
    await search("");
  });
});

describe("036 US4 - Take back a mistaken mark", () => {
  it("shows Changed with a revert after Mark verified, and the revert puts Never back (036 US4-1 to US4-3, FR-013)", async () => {
    await goTo("Collection");
    await search("");
    await openRecordNamed("BrowseSig P226");
    expect(await titleBlock("Last verified")).toBe("Never");
    await clickButton("Mark verified");
    const today = await shownDay(isoDaysFromNow(0));
    await browser.waitUntil(async () => (await titleBlock("Last verified")) === today);
    expect(await changedTag("Last verified")).toBe("Changed");

    await browser.execute(() =>
      document.querySelector<HTMLElement>('button[aria-label^="Revert Last verified to"]')!.click(),
    );
    await browser.waitUntil(async () => (await titleBlock("Last verified")) === "Never", {
      timeoutMsg: "the revert never put Never back",
    });
    expect(await changedTag("Last verified")).toBe("");
    await back();
  });
});

describe("023 US2 - Find the Values Most in Need of a Fresh Look", () => {
  it("filters by Value updated and by Last verified, each record with its date, Reset all brings the list back, and sorts by the value date (023 US2-1, US2-2, US2-4, US4-2)", async () => {
    // An appraisal's day typed into the form, over a year ago.
    const appraised = isoDaysFromNow(-500);
    await goTo("Collection");
    await addFirearm({
      make: "OldValE2E",
      model: "Rifle",
      serial: "OV-1",
      caliber: ".308",
      type: "Rifle",
      valueDollars: "800",
    });
    await clickButton("Edit");
    await fill("Value updated", appraised);
    await clickButton("Save changes");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await back();

    // Only valued records whose value date is over the period: the rest have
    // no value (023 FR-014).
    await filterBy("Value updated", "Over a year ago");
    await browser.waitUntil(async () => (await listedNames()).join() === "OldValE2E Rifle", {
      timeoutMsg: `the value filter listed ${(await listedNames()).join(", ")}`,
    });
    expect(await listedLines()).toContain(`Value updated ${await shownDay(appraised)}`);
    // 039 FR-009: its date is past the period, so the line is marked.
    expect(await overdueLines()).toContain(
      `Value updated ${await shownDay(appraised)}, out of date`,
    );

    // Last verified: those never verified are due; the Mossberg was verified
    // today in 023 US3.
    await clickButton("Reset all");
    await filterBy("Last verified", "Over a year ago");
    await browser.waitUntil(
      async () => !(await listedNames()).includes("BrowseMossberg 500-Browse"),
    );
    expect(await listedNames()).toEqual(
      expect.arrayContaining(["BrowseSig P226", "BrowseRuger 10-22-Browse", "OldValE2E Rifle"]),
    );
    expect(await listedLines()).toContain("Never verified");
    expect(await overdueLines()).toContain("Never verified, due for a check");

    await clickButton("Reset all");
    await browser.waitUntil(async () =>
      (await listedNames()).includes("BrowseMossberg 500-Browse"),
    );

    // 023 US2-2: sorted by the value date, oldest first; every other value
    // here was set today, and the firearms with no value come last.
    await sortBy("Value updated");
    expect(await sortName()).toBe("Sort by, Value updated, oldest first");
    expect((await listedNames())[0]).toBe("OldValE2E Rifle");
    expect((await listedLines())[0]).toBe(`Value updated ${await shownDay(appraised)}`);
    await sortBy("Make & model");
  });
});

describe("023 US4 - Choose How Old Is Too Old", () => {
  it("keeps the periods in Database settings, and the Insurance page's line follows them (023 US4-1, US4-2)", async () => {
    await createDatedOptic({
      make: "PeriodE2E",
      model: "Optic",
      estimatedValue: 500,
      valueUpdatedOn: isoDaysFromNow(-800),
    });
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    expect(await $("aria/Value out of date after").getText()).toContain("1 year");
    await selectOption("Value out of date after", "2 years");
    await clickButton("Save");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    await goTo("Insurance");
    await browser.waitUntil(
      async () =>
        (await staleLine()) ===
        "1 accessory has a value not updated in over 2 years, so these totals may be out of date.",
      { timeoutMsg: `the out-of-date line read "${await staleLine()}"` },
    );

    // 023 US4-2, US5-2: the Filter menu's words follow the period, and the
    // Accessories page filters as the collection does.
    await goTo("Accessories");
    await search(""); // 022 US5 leaves the page searched
    await filterBy("Value updated", "Over 2 years ago");
    await browser.waitUntil(
      async () => (await listedNames()).some((name) => name.startsWith("PeriodE2E Optic")),
      { timeoutMsg: `the Accessories filter listed ${(await listedNames()).join(", ")}` },
    );
    expect(await listedLines()).toContain(`Value updated ${await shownDay(isoDaysFromNow(-800))}`);
    await clickButton("Reset all");
  });
});

/** The Insurance page's out-of-date line, "" when it isn't shown (023 FR-017). */
async function staleLine(): Promise<string> {
  return browser.execute(() =>
    (document.querySelector<HTMLElement>(".hd-overview__stale")?.textContent ?? "")
      .replace(/\s+/g, " ")
      .trim(),
  );
}

describe("029 US1 - Say Where Each Firearm and Accessory Is Kept", () => {
  async function recordPageLocation(): Promise<string> {
    return titleBlock("Storage location");
  }

  it("adds two locations and refuses a name that is taken (029 US1-1, FR-001)", async () => {
    await goTo("Locations");
    await $("h2.hd-empty__title").waitForExist();
    await addLocation("LocHome", "Main safe");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await addLocation("LocCabin");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(await locationRow("LocHome")).toContain("Main safe");
    expect(await locationRow("LocCabin")).toContain("Nothing kept here");
    // #358: a row header reads like the cells beside it, not like a column
    // heading, and the last row's leaves no line under the table.
    expect(
      await browser.execute(() => {
        const last = getComputedStyle(
          document.querySelector(".hd-locations tbody tr:last-child th")!,
        );
        return [last.textTransform, last.borderBottomWidth];
      }),
    ).toEqual(["none", "0px"]);
    // In the smallest window the buttons stay in their own column, off the
    // coverage beside them.
    const original = await browser.getWindowSize();
    await resizeWindow(800, original.height);
    expect(
      await browser.execute(
        () =>
          [...document.querySelectorAll(".hd-locations__actions .hd-button")].filter((button) => {
            const cell = button.closest("td")!.getBoundingClientRect();
            const box = button.getBoundingClientRect();
            return box.left < cell.left || box.right > cell.right;
          }).length,
      ),
    ).toBe(0);
    await resizeWindow(original.width, original.height);

    await clickButton("Add storage location");
    await $('[role="dialog"]').waitForExist();
    await fill("Name", " lochome ");
    await clickButton("Add storage location", { settles: false });
    await browser.waitUntil(async () => (await dialogFieldError("Name")) !== null);
    expect(await dialogFieldError("Name")).toBe(
      "A storage location with this name already exists.",
    );
    // Typed input is asked about before it is discarded (014 FR-021a).
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("sets a firearm's location in its form, then groups, filters and finds by it (029 US1-2, FR-006)", async () => {
    await goTo("Collection");
    await search("");
    await openRecordNamed("BrowseSig P226");
    expect(await recordPageLocation()).toBe("No storage location");
    await clickButton("Edit");
    await selectOption("Storage location", "LocCabin");
    await clickButton("Save changes");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await browser.waitUntil(async () => (await recordPageLocation()) === "LocCabin");
    await back();

    await groupBy("Storage location");
    expect(await groupTitles()).toEqual(["LocCabin", "No storage location"]);
    await groupBy("None");

    await filterBy("Storage location", "LocCabin");
    await browser.waitUntil(async () => (await listedNames()).join() === "BrowseSig P226", {
      timeoutMsg: `the location filter listed ${(await listedNames()).join(", ")}`,
    });
    await clickButton("Reset all");

    await search("loccab");
    await browser.waitUntil(async () => (await listedNames()).join() === "BrowseSig P226");
    await search("");
  });

  it("moves what is mounted with its host, and keeps it there when unmounted (029 US1-3, FR-004)", async () => {
    const listed = (await invokeCommand("list_firearms", {
      input: { query: "BrowseSig" },
    })) as { groups: { firearms: { id: number }[] }[] };
    const host = listed.groups[0].firearms[0].id;
    const optic = await createDatedOptic({ make: "LocE2E", model: "Red dot" });
    await invokeCommand("mount_record", {
      input: { item: { kind: "accessory", id: optic }, host: { kind: "firearm", id: host } },
    });
    await goTo("Accessories");
    await search("");
    await openRecordNamed("LocE2E Red dot");
    expect(await factValue("Storage location")).toBe("LocCabin");
    await back();

    await invokeCommand("mount_record", {
      input: { item: { kind: "accessory", id: optic }, host: null },
    });
    await goTo("Accessories");
    await openRecordNamed("LocE2E Red dot");
    // Unmounting writes nothing: it stays where its host was.
    expect(await factValue("Storage location")).toBe("LocCabin");
    await back();
  });

  it("moves selected records from the selection bar, says what it did, and undoes it (029 US1-5, FR-005)", async () => {
    await goTo("Collection");
    await search("");
    await (await selectionBox("BrowseRuger 10-22-Browse")).click();
    await (await selectionBox("BrowseMossberg 500-Browse")).click();
    await clickButton("Move to location…");
    await $('[role="dialog"]').waitForExist();
    await selectOption("Move to", "LocHome");
    await clickButton("Move");
    await browser.waitUntil(
      async () => (await selectionStatus()).startsWith("Moved 2 records to LocHome."),
      { timeoutMsg: `the bar read "${await selectionStatus()}"` },
    );
    await filterBy("Storage location", "LocHome");
    await browser.waitUntil(async () => (await listedNames()).length === 2);
    await clickButton("Reset all");

    await clickButton("Undo");
    await browser.waitUntil(async () => (await selectionStatus()) === "Undone.");
    await filterBy("Storage location", "No storage location");
    await browser.waitUntil(
      async () =>
        !(await listedNames()).includes("BrowseSig P226") && (await listedNames()).length > 2,
    );
    expect(await listedNames()).toEqual(
      expect.arrayContaining(["BrowseRuger 10-22-Browse", "BrowseMossberg 500-Browse"]),
    );
    await clickButton("Reset all");
  });

  it("adds records to a location from its row, and deleting it asks where they go (029 US1-4, US1-6, FR-003, FR-005)", async () => {
    await goTo("Locations");
    await clickRowButton("LocHome", "Add firearms and accessories…");
    await $('[role="dialog"]').waitForExist();
    await fill("Search", "Ruger");
    await toggle("BrowseRuger 10-22-Browse");
    await browser.waitUntil(async () =>
      (await $('[role="dialog"]').getText()).includes("Move 1 item to LocHome"),
    );
    await clickButton("Move 1 item to LocHome");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(await locationRow("LocHome")).toContain("1 firearm");

    await clickRowButton("LocHome", "Delete LocHome");
    await $('[role="alertdialog"]').waitForExist();
    expect(await $('[role="alertdialog"]').getText()).toContain("1 firearm");
    await choose("Leave with no location");
    await clickButton("Delete storage location");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
    expect(await locationRow("LocHome")).toBeNull();
    // Nothing was deleted with it.
    await goTo("Collection");
    await search("Ruger");
    expect(await listedNames()).toEqual(["BrowseRuger 10-22-Browse"]);
    await search("");
  });
});

describe("035 US1 - Set the Same Details on Many Records at Once", () => {
  async function finishes(query: string): Promise<(string | null)[]> {
    const listed = (await invokeCommand("list_firearms", { input: { query } })) as {
      groups: { firearms: { id: number }[] }[];
    };
    const found: (string | null)[] = [];
    for (const { id } of listed.groups.flatMap((g) => g.firearms)) {
      const firearm = (await invokeCommand("get_firearm", { id })) as { finish: string | null };
      found.push(firearm.finish);
    }
    return found;
  }

  /** A firearm made through the backend (setup, not timed). */
  async function seed(model: string, over: Record<string, unknown> = {}): Promise<number> {
    const created = (await invokeCommand("create_firearm", {
      input: {
        make: "BrowseBulk",
        model,
        serialNumber: `BULK-${model}`,
        noSerialAttested: false,
        caliber: "9mm",
        firearmTypeId: await typeId("Handgun"),
        status: "active",
        ...over,
      },
    })) as { id: number };
    return created.id;
  }

  const stored = async (id: number) =>
    (await invokeCommand("get_firearm", { id })) as {
      finish: string | null;
      condition: string | null;
    };

  it("edits ticked fields on the selected records, counts them, says what it did, and undoes it (035 US1-2 to US1-5, US2-1, US2-2)", async () => {
    // One record that already holds both new values and one that is disposed,
    // so the counts have something unchanged and something to leave out.
    const held = await seed("Held", { finish: "BulkE2E Cerakote", condition: "good" });
    const gone = await seed("Gone");
    await invokeCommand("dispose_firearm", {
      id: gone,
      input: { dispositionType: "sold", recipient: "BulkBuyer", date: "2020-01-01", price: 100 },
    });

    await goTo("Collection");
    await filter("Show");
    await search("Browse");
    await (await selectionBox("BrowseRuger 10-22-Browse")).click();
    await (await selectionBox("BrowseMossberg 500-Browse")).click();
    await (await selectionBox("BrowseBulk Held")).click();
    await (await selectionBox("BrowseBulk Gone")).click();
    await clickButton("Edit…");
    await $('[role="dialog"]').waitForExist();
    expect(await $('[role="dialog"]').getText()).toContain("Edit 4 firearms");
    // Nothing is ticked, so nothing can be applied.
    expect(await $('[role="dialog"]').$("button=Apply").getAttribute("disabled")).not.toBeNull();

    await toggle("Change finish");
    await fill("Finish", "BulkE2E Cerakote");
    await toggle("Change condition");
    await selectOption("Condition", "Good");
    await browser.waitUntil(
      async () =>
        (await $('[role="dialog"]').getText()).includes(
          "2 of the 4 selected records change. Unchanged: 1. Left out: 1 disposed.",
        ),
      { timeoutMsg: `the dialog read "${await $('[role="dialog"]').getText()}"` },
    );
    await clickButton("Apply to 2 firearms");
    await browser.waitUntil(
      async () =>
        (await selectionStatus()) ===
        "Changed Finish and 1 other field on 2 records. Left out: 1 disposed.",
      { timeoutMsg: `the bar read "${await selectionStatus()}"` },
    );
    expect(await finishes("BrowseRuger")).toEqual(["BulkE2E Cerakote"]);
    expect(await finishes("BrowseMossberg")).toEqual(["BulkE2E Cerakote"]);
    expect(await finishes("BrowseSig")).not.toContain("BulkE2E Cerakote");
    // The disposed record was left as it was.
    expect((await stored(gone)).finish).toBeNull();
    expect((await stored(gone)).condition).toBeNull();

    await clickButton("Undo");
    await browser.waitUntil(async () => (await selectionStatus()) === "Undone.");
    expect(await finishes("BrowseRuger")).toEqual([null]);
    expect(await finishes("BrowseMossberg")).toEqual([null]);
    // The record that already held the values still does.
    expect((await stored(held)).finish).toBe("BulkE2E Cerakote");
    expect((await stored(held)).condition).toBe("good");
    await filter("Hide");
    await search("");
  });
});

describe("035 US3 - Correct What a Group of Records Are", () => {
  type Stored = { firearmTypeId: number; actionTypeId: number | null; cartridge: string | null };
  const stored = async (id: number) => (await invokeCommand("get_firearm", { id })) as Stored;

  it("sets Type, then Action and Cartridge, and leaves a Suppressor out of the Action (035 US3-1 to US3-3)", async () => {
    const other = await typeId("Other");
    const rifle = await typeId("Rifle");
    const actions = (await invokeCommand("list_action_types", {})) as {
      actions: { id: number; name: string }[];
    };
    const bolt = actions.actions.find((a) => a.name === "Bolt action")!.id;
    const make = async (model: string, firearmTypeId: number, over = {}) =>
      (
        (await invokeCommand("create_firearm", {
          input: {
            make: "BulkFix",
            model,
            serialNumber: `FIX-${model}`,
            noSerialAttested: false,
            caliber: ".30",
            firearmTypeId,
            status: "active",
            ...over,
          },
        })) as { id: number }
      ).id;
    const alpha = await make("Alpha", other);
    const bravo = await make("Bravo", other);
    const quiet = await make("Quiet", await typeId("Suppressor"), { registrationClassId: 1 });

    await goTo("Collection");
    await search("BulkFix");
    await (await selectionBox("BulkFix Alpha")).click();
    await (await selectionBox("BulkFix Bravo")).click();
    await clickButton("Edit…");
    await $('[role="dialog"]').waitForExist();
    await toggle("Change type");
    await selectOption("Type", "Rifle");
    await browser.waitUntil(
      async () =>
        (await $('[role="dialog"]').getText()).includes("2 of the 2 selected records change."),
      { timeoutMsg: `the dialog read "${await $('[role="dialog"]').getText()}"` },
    );
    await clickButton("Apply to 2 firearms");
    await browser.waitUntil(
      async () => (await selectionStatus()) === "Changed Type on 2 records.",
      {
        timeoutMsg: `the bar read "${await selectionStatus()}"`,
      },
    );
    expect((await stored(alpha)).firearmTypeId).toBe(rifle);
    expect((await stored(bravo)).firearmTypeId).toBe(rifle);

    // A Suppressor has no action, so the form would refuse one: it is left out.
    await (await selectionBox("BulkFix Alpha")).click();
    await (await selectionBox("BulkFix Bravo")).click();
    await (await selectionBox("BulkFix Quiet")).click();
    await clickButton("Edit…");
    await $('[role="dialog"]').waitForExist();
    expect(await $('[role="dialog"]').getText()).toContain("Edit 3 firearms");
    await toggle("Change action");
    await selectOption("Action", "Bolt action");
    await toggle("Change cartridge");
    await fill("Cartridge", ".308 Winchester");
    await browser.waitUntil(
      async () => {
        const text = await $('[role="dialog"]').getText();
        return (
          text.includes("2 of the 3 selected records change.") &&
          text.includes("Left out: 1 refused")
        );
      },
      { timeoutMsg: `the dialog read "${await $('[role="dialog"]').getText()}"` },
    );
    await clickButton("Apply to 2 firearms");
    await browser.waitUntil(
      async () =>
        (await selectionStatus()).startsWith(
          "Changed Action and 1 other field on 2 records. Left out: 1 refused",
        ),
      { timeoutMsg: `the bar read "${await selectionStatus()}"` },
    );
    for (const id of [alpha, bravo]) {
      const firearm = await stored(id);
      expect(firearm.actionTypeId).toBe(bolt);
      expect(firearm.cartridge).toBe(".308 Winchester");
    }
    const suppressor = await stored(quiet);
    expect(suppressor.actionTypeId).toBeNull();
    expect(suppressor.cartridge).toBeNull();
    await search("");
  });
});

// 039 US3: a database of its own, so that the marked lines can be named
// exactly. Tiles and the words are Vitest (CollectionPage.test.tsx,
// AccessoriesPage.test.tsx).
describe("039 US3 - Dates past their period stand out while a list is sorted or filtered by them", () => {
  const old = isoDaysFromNow(-500);
  const recent = isoDaysFromNow(-10);

  before(async () => {
    await switchDatabase();
    await createDatabase({ name: "Marked dates" });
    // Made through the backend; the firearms added after them reload the collection.
    for (const [model, date] of [
      ["Old", old],
      ["Recent", recent],
    ] as const) {
      await createDatedOptic({
        make: "MarkE2E",
        model,
        estimatedValue: 500,
        valueUpdatedOn: date,
        verifiedOn: date,
      });
    }
    for (const [model, date] of [
      ["Old", old],
      ["Recent", recent],
    ] as const) {
      await goTo("Collection");
      await addFirearm({
        make: "MarkE2E",
        model,
        serial: `MARK-${model}`,
        caliber: "9mm",
        type: "Handgun",
        valueDollars: "800",
      });
      await clickButton("Edit");
      await fill("Value updated", date);
      await fill("Last verified", date);
      await clickButton("Save changes");
      await $('[role="dialog"]').waitForExist({ reverse: true });
    }
  });

  it("marks only the old record's date, sorted or filtered by it, on the Collection and Accessories lists (039 US3-1 to US3-3)", async () => {
    const valueLine = `Value updated ${await shownDay(old)}`;
    const verifiedLine = `Verified ${await shownDay(old)}`;
    const markedAre = async (lines: string[]) =>
      browser.waitUntil(async () => (await overdueLines()).join("|") === lines.join("|"), {
        timeoutMsg: `the marked lines never read ${lines.join("|") || "nothing"}`,
      });

    for (const list of ["Collection", "Accessories"] as const) {
      await goTo(list);
      await sortBy("Last verified");
      await markedAre([`${verifiedLine}, due for a check`]);
      expect(await listedLines()).toContain(`Verified ${await shownDay(recent)}`);
      await sortBy("Value updated");
      await markedAre([`${valueLine}, out of date`]);
      expect(await listedLines()).toContain(`Value updated ${await shownDay(recent)}`);

      await sortBy("Make & model");
      await markedAre([]);
      expect(await listedLines()).toEqual([]);

      await filterBy("Last verified", "Over a year ago");
      await markedAre([`${verifiedLine}, due for a check`]);
      await clickButton("Reset all");
      await filterBy("Value updated", "Over a year ago");
      await markedAre([`${valueLine}, out of date`]);
      await clickButton("Reset all");
    }
  });
});
