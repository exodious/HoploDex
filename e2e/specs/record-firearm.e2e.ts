import {
  $,
  addFirearm,
  back,
  browser,
  clickButton,
  choose,
  expect,
  fieldValue,
  fill,
  openMenu,
  settle,
} from "../support/ui";
import {
  clickEl,
  clickPinned,
  displayName,
  filter,
  fillFirearmForm,
  listedNames,
  openFirearm,
  pinnedStrip,
  scrollToPinnedStrip,
  titleBlock,
  toggle,
} from "../support/ui";
import type { NewFirearm } from "../support/ui";
import { createDatabase, goTo, groupBy, search, selectOption } from "../support/ui";
import { relaunchApp } from "../support/app";

/**
 * End-to-end coverage of 001 US1's acceptance scenarios (001 spec.md),
 * driven against the real built app through its embedded WebDriver server —
 * no mocks, exercising the full stack (React UI -> Tauri IPC -> SQLCipher).
 * See e2e/support/ui.ts for why interactions go through page JS.
 *
 * Four tests: the story's journey, one field error for each of the two
 * forms that show a backend refusal on a field (FirearmForm's nickname and
 * RestoreDialog's New nickname), and the record page's real-layout pinned
 * strip. Every other rule is checked in Vitest and the Rust integration
 * tests, each citing its scenario.
 *
 * Creating a firearm opens its record page, so scenarios assert against
 * the record right after creation.
 */
describe("001 US1 - Record a Firearm (was us1-record-firearm)", () => {
  // Each spec's session starts at the chooser with no databases (wdio.conf.ts).
  before(async () => {
    await createDatabase();
  });

  /** The error shown for the field labelled `label` in the open dialog: the
   * text of the element its `aria-describedby` names when it is
   * `aria-invalid`, or `null` when the field shows none. */
  async function dialogFieldError(label: string): Promise<string | null> {
    return browser.execute((label: string) => {
      const labelEl = [
        ...document.querySelectorAll('[role="dialog"] label, [role="alertdialog"] label'),
      ].find((l) => l.textContent?.trim() === label) as HTMLLabelElement | undefined;
      const field = labelEl && document.getElementById(labelEl.htmlFor);
      if (!field || field.getAttribute("aria-invalid") !== "true") return null;
      for (const id of (field.getAttribute("aria-describedby") ?? "").split(" ")) {
        const el = document.getElementById(id);
        if (el?.classList.contains("hd-field__error")) return el.textContent?.trim() ?? "";
      }
      return null;
    }, label);
  }

  /** Waits for the labelled field in the open dialog to show an error, and
   * returns its text. */
  async function waitForFieldError(label: string): Promise<string> {
    let text: string | null = null;
    await browser.waitUntil(
      async () => {
        text = await dialogFieldError(label);
        return text !== null;
      },
      { timeoutMsg: `the "${label}" field never showed an error` },
    );
    return text!;
  }

  it("records, edits, disposes and deletes a firearm (001 US1-1 to US1-5)", async () => {
    // 001 US1-1: created, and shown with its values intact.
    await addFirearm({
      make: "Glock",
      model: "19",
      caliber: "9mm",
      type: "Handgun",
      serial: "E2E-001",
    });

    await expect($("#record-name")).toHaveText("Glock 19");
    await expect($(".hd-plate__serial")).toHaveText("E2E-001");
    expect(await titleBlock("Caliber")).toBe("9mm");

    // 001 US1-2: an edited field persists on reopen.
    await clickButton("Edit");
    await fill("Notes", "scratch on left side");
    await clickButton("Save changes");

    await expect($(".hd-textblock*=scratch on left side")).toExist();

    // Reopen from the collection to confirm persistence beyond the
    // in-memory record state.
    await back();
    await openFirearm("Glock 19");
    await expect($(".hd-textblock*=scratch on left side")).toExist();

    // 001 US1-3: acquisition details are saved and shown.
    await clickButton("Edit");
    await fill("Acquired from", "Local gun shop");
    await fill("Date acquired", "2025-03-01");
    await fill("Price paid", "1450");
    await clickButton("Save changes");

    await expect($("dd*=Local gun shop")).toExist();
    // Entered as plain digits, shown grouped and with no cents (001 FR-037).
    await expect($("dd=$1,450")).toExist();

    // 001 US1-4: disposed, with its history retained.
    await clickButton("Mark disposed");
    await choose("Sold");
    await fill("Transferred to", "Jane Doe");
    await fill("Date", "2025-06-15");
    await fill("Price received", "400");
    await clickButton("Mark as disposed");

    expect(await titleBlock("Status")).toContain("Sold");
    // History retained: identifying and acquisition details still shown.
    await expect($(".hd-plate__serial")).toHaveText("E2E-001");
    await expect($("dd*=Jane Doe")).toExist();
    await expect($("dd*=Local gun shop")).toExist();

    // 001 FR-025: hidden from the collection by default, shown on request.
    await back();
    expect(await listedNames()).not.toContain("Glock 19");
    await filter("Show");
    expect(await listedNames()).toContain("Glock 19");
    await filter("Hide");

    // 001 US1-5: deleted after confirmation, and gone from the collection.
    await addFirearm({
      make: "ToDelete",
      model: "X",
      caliber: ".22",
      type: "Other",
      serial: "DEL-1",
    });

    await clickButton("Delete");
    await expect($('[role="alertdialog"]')).toExist();
    await clickButton("Delete firearm");

    // Deleting returns to the collection, without the firearm.
    await $(".hd-page-title").waitForExist();
    await settle();
    expect(await listedNames()).not.toContain("ToDelete X");
  });

  // --- Nicknames, and reversing a disposition ---

  const twin = (serial: string, nickname?: string): NewFirearm => ({
    make: "E2ENick",
    model: "Twin",
    caliber: "9mm",
    type: "Handgun",
    serial,
    nickname,
  });

  it("refuses a duplicate nickname on the Nickname field (001 US1-9)", async () => {
    await addFirearm(twin("N-1", "Range gun"));
    await back();

    await clickButton("Add firearm");
    await $('[role="dialog"]').waitForExist();
    await fillFirearmForm({ ...twin("N-4", "Range gun"), model: "Third" });
    await clickButton("Add firearm");

    // The backend's refusal lands on the Nickname field, not just the dialog.
    expect(await waitForFieldError("Nickname")).toContain("already used by E2ENick Twin");
    await expect($("#record-name")).not.toExist();
    // The add form holds input, so Cancel asks first (014 FR-021a).
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ timeout: 5000 });
    await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("blocks a reversal while its nickname is taken, on the New nickname field, until it is renamed (001 US1-12)", async () => {
    // A disposed firearm, and an active one that holds its nickname.
    await addFirearm({
      make: "E2ERestore",
      model: "Twin",
      caliber: "9mm",
      type: "Handgun",
      serial: "R-1",
      nickname: "Carry gun",
    });
    await clickButton("Mark disposed");
    await choose("Sold");
    await fill("Transferred to", "Jane Doe");
    await fill("Price received", "1");
    await clickButton("Mark as disposed");
    await $('[role="alertdialog"], [role="dialog"]').waitForExist({ reverse: true });
    await settle();
    await back();
    await addFirearm({
      make: "E2ERestore",
      model: "Third",
      caliber: "9mm",
      type: "Handgun",
      serial: "R-2",
      nickname: "Carry gun",
    });
    await back();

    await filter("Show");
    await openFirearm("E2ERestore Twin “Carry gun”");
    await clickButton("Restore to collection");
    await expect($('[role="alertdialog"]')).toExist();

    await choose("Keep as history");
    await clickButton("Restore to collection");
    // The clash is shown on the New nickname field it asks to change.
    expect(await waitForFieldError("New nickname")).toContain("already used by E2ERestore Third");

    // Rename in the same step to resolve the clash.
    await fill("New nickname", "Carry gun II");
    await clickButton("Restore to collection");
    await browser.waitUntil(
      async () =>
        (await $("#record-name").getText()).replace(/\s+/g, " ") ===
        displayName({ make: "E2ERestore", model: "Twin", nickname: "Carry gun II" }),
      { timeoutMsg: "the restored firearm never showed its new nickname" },
    );
    expect(await titleBlock("Status")).toBe("Active");
    await back();
    await filter("Hide");
  });

  it("keeps a long record's name and actions in reach as it scrolls (001 US1-18)", async () => {
    // Enough notes to make the record scroll well past its plate.
    const notes = Array.from({ length: 80 }, (_, i) => `Range note ${i + 1}.`).join("\n");
    await addFirearm({
      make: "E2EEsc",
      model: "Long",
      caliber: "9mm",
      type: "Handgun",
      serial: "ESC-1",
      notes,
    });

    // #47: the strip takes over the actions the moment their bar has gone
    // under the top bar, long before the plate under it is scrolled away.
    // Scrolled to leave 10px of the bar showing, there is no strip yet.
    const scrollBarTo = (gap: number) =>
      browser.execute((gap: number) => {
        const topbar = document.querySelector(".hd-topbar")!.getBoundingClientRect().bottom;
        const bar = document.querySelector(".hd-record__bar")!.getBoundingClientRect();
        window.scrollTo({ top: window.scrollY + bar.bottom - topbar - gap, behavior: "instant" });
      }, gap);
    const barAndPlate = () =>
      browser.execute(() => {
        const topbar = document.querySelector(".hd-topbar")!.getBoundingClientRect().bottom;
        return {
          barBottom:
            document.querySelector(".hd-record__bar")!.getBoundingClientRect().bottom - topbar,
          plateShown: document.querySelector(".hd-plate")!.getBoundingClientRect().bottom - topbar,
        };
      });
    await scrollBarTo(10);
    await settle();
    expect((await barAndPlate()).barBottom).toBeGreaterThan(5);
    expect(await $(".hd-runhead").isExisting()).toBe(false);
    // Scrolled until the bar is 4px under the top bar: the strip shows with
    // the plate still most of the way in view.
    await scrollBarTo(-4);
    await $(".hd-runhead").waitForExist({ timeoutMsg: "the strip never showed past the bar" });
    await settle();
    const past = await barAndPlate();
    expect(past.barBottom).toBeLessThan(0);
    expect(past.plateShown).toBeGreaterThan(100);
    expect((await pinnedStrip()).actions).toEqual([
      "Edit",
      "Mark disposed",
      "Restore from backup…",
      "Delete",
    ]);
    // The top bar is solid: the record's own Edit and Mark disposed buttons,
    // scrolled under it, must not show through next to Import and Export.
    const topbarBackground = await browser.execute(
      () => getComputedStyle(document.querySelector(".hd-topbar")!).backgroundColor,
    );
    const alpha = /\/\s*([\d.]+)(%?)\s*\)$|^rgba\([^)]*,\s*([\d.]+)\s*\)$/.exec(topbarBackground);
    const topbarAlpha = alpha
      ? alpha[1]
        ? Number(alpha[1]) / (alpha[2] ? 100 : 1)
        : Number(alpha[3])
      : 1;
    expect({ background: topbarBackground, alpha: topbarAlpha }).toEqual({
      background: topbarBackground,
      alpha: 1,
    });
    await browser.execute(() => window.scrollTo({ top: 0, behavior: "instant" }));
    await $(".hd-runhead").waitForExist({ reverse: true });

    // 001 FR-041: scrolled down, the strip keeps the way back, the name and the
    // heading's actions.
    await scrollToPinnedStrip();
    expect(await pinnedStrip()).toEqual({
      back: "Collection",
      backKey: "Esc",
      name: "E2EEsc Long",
      stamp: "ESC-1",
      actions: ["Edit", "Mark disposed", "Restore from backup…", "Delete"],
    });

    await clickPinned("Edit");
    await expect($('[role="dialog"]*=Edit E2EEsc Long')).toExist();
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await expect($(".hd-runhead")).toExist();

    // The name returns to the top.
    await clickEl(".hd-runhead__title");
    await browser.waitUntil(() => browser.execute(() => window.scrollY === 0), {
      timeoutMsg: "the page never returned to the top",
    });
    await $(".hd-runhead").waitForExist({ reverse: true });
    await expect($("#record-name")).toBeFocused();
  });
});

// 014 US1, US2: the database of the story above, whose last record is open.
describe("014 US1 - See Which Fields I Have Changed", () => {
  /** The labels of the open form's changed fields. */
  const changedLabels = () =>
    browser.execute(() =>
      [...document.querySelectorAll('[role="dialog"] .hd-changed')].map(
        (mark) =>
          mark.parentElement?.querySelector(".hd-field__label, .hd-checkbox__label")?.textContent ??
          "",
      ),
    );

  it("marks only the edited field, unmarks it typed back, and reverts it into focus (014 US1-1 to US1-3, US2-1 to US2-3)", async () => {
    await clickButton("Edit");
    await $('[role="dialog"]').waitForExist();
    expect(await changedLabels()).toEqual([]);

    const nickname = await fieldValue("Nickname");
    await fill("Nickname", "Marked");
    await browser.waitUntil(async () => (await changedLabels()).join() === "Nickname", {
      timeoutMsg: "Nickname was never marked as the only change",
    });
    await fill("Nickname", nickname);
    await browser.waitUntil(async () => (await changedLabels()).length === 0, {
      timeoutMsg: "Nickname stayed marked when typed back",
    });

    await fill("Nickname", "Marked");
    await browser.execute(() =>
      document
        .querySelector<HTMLElement>('[role="dialog"] [aria-label^="Revert Nickname to"]')
        ?.click(),
    );
    await browser.waitUntil(async () => (await fieldValue("Nickname")) === nickname, {
      timeoutMsg: "the revert never put the saved nickname back",
    });
    await browser.waitUntil(
      () =>
        browser.execute(
          () =>
            (document.activeElement as HTMLInputElement | null)?.labels?.[0]?.textContent ===
            "Nickname",
        ),
      { timeoutMsg: "focus never went to the reverted field" },
    );
    expect(await changedLabels()).toEqual([]);

    // Nothing unsaved now: Cancel closes at once (014 US4-9).
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });
});

// 014 US2 with fields that change others (014 FR-005, FR-012, FR-014, and the
// owner's testing of PR 281): every revert shown does something visible, no
// revert leaves a value the saved record doesn't have in a field it hid, and Save
// waits for a difference a save would store.
describe("014 US2 - Put One Field Back to Its Saved Value", () => {
  const save = () => $('[role="dialog"] button[type="submit"]');
  const changedCount = () =>
    browser.execute(() => document.querySelectorAll('[role="dialog"] .hd-changed').length);
  const revert = (field: string) =>
    browser.execute((name: string) => {
      const button = document.querySelector<HTMLElement>(
        `[role="dialog"] [aria-label^="Revert ${name} to"]`,
      );
      button?.click();
      return Boolean(button);
    }, field);
  const hasRevert = (field: string) =>
    browser.execute(
      (name: string) =>
        Boolean(document.querySelector(`[role="dialog"] [aria-label^="Revert ${name} to"]`)),
      field,
    );
  async function waitNothingToSave() {
    await browser.waitUntil(async () => (await save().getAttribute("aria-disabled")) === "true", {
      timeoutMsg: "Save stayed available with nothing a save would store",
    });
    expect(await changedCount()).toBe(0);
  }
  async function openOriginGroup() {
    await browser.execute(() => {
      const button = [
        ...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
      ].find((b) => b.textContent?.trim().startsWith("Origin and year of manufacture"));
      if (button?.getAttribute("aria-expanded") === "false") button.click();
    });
    await settle();
  }

  // Each test starts on the record page with no form open, whatever the last left.
  afterEach(async () => {
    if (!(await $('[role="dialog"]').isExisting())) return;
    await browser.execute(() =>
      document.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      ),
    );
    await settle();
    if (await $('[role="alertdialog"]').isExisting()) await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  before(async () => {
    await goTo("Collection");
    await addFirearm({
      make: "E2ERevert",
      model: "Dependent",
      caliber: "9mm",
      type: "Handgun",
      serial: "DEP-1",
    });
  });

  it("shows no revert on Serial number that No serial number disabled, and reverting the checkbox puts the serial back (014 FR-005, FR-014)", async () => {
    await clickButton("Edit");
    await $('[role="dialog"]').waitForExist();
    await toggle("This firearm has no serial number");
    await browser.waitUntil(async () => (await changedCount()) > 0);
    // The disabled, emptied Serial number has nothing a revert could show.
    expect(await hasRevert("Serial number")).toBe(false);
    expect(await revert("This firearm has no serial number")).toBe(true);
    await browser.waitUntil(async () => (await fieldValue("Serial number")) === "DEP-1", {
      timeoutMsg: "reverting No serial number didn't put the serial number back",
    });
    await waitNothingToSave();
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("reverting Origin empties the fields it revealed, and leaves nothing to save (014 FR-012, US2-6)", async () => {
    await clickButton("Edit");
    await $('[role="dialog"]').waitForExist();
    await openOriginGroup();
    await choose("Imported");
    await fill("Country of manufacture", "Austria");
    await fill("Importer", "Glock Inc.");
    await fill("Original maker", "Glock GmbH");
    expect(await revert("Origin")).toBe(true);
    await waitNothingToSave();
    // Choosing it again shows the fields as the saved record has them: empty.
    await choose("Imported");
    expect(await fieldValue("Country of manufacture")).toBe("");
    expect(await fieldValue("Importer")).toBe("");
    expect(await fieldValue("Original maker")).toBe("");
    expect(await revert("Origin")).toBe(true);
    await waitNothingToSave();
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("does the same for Re-imported's importer and original marks (014 FR-012)", async () => {
    await clickButton("Edit");
    await $('[role="dialog"]').waitForExist();
    await openOriginGroup();
    await choose("Re-imported");
    await fill("Importer", "Century Arms");
    await fill("Original serial number", "X-9");
    expect(await revert("Origin")).toBe(true);
    await waitNothingToSave();
    await choose("Re-imported");
    expect(await fieldValue("Importer")).toBe("");
    expect(await fieldValue("Original serial number")).toBe("");
    expect(await revert("Origin")).toBe(true);
    await waitNothingToSave();
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });
});

/** What a modal dialog's scroll lock must leave where it was: the top bar, the
 * pinned strip with its actions, and the toasts' corner. */
const PAGE_BARS = [
  ".hd-topbar",
  ".hd-topbar__inner",
  ".hd-record__bar",
  ".hd-runhead",
  ".hd-runhead__inner",
  ".hd-runhead__actions",
  ".hd-toasts",
];

describe("Issue #117 - Nothing on the page moves when a modal opens", () => {
  // The app's web view draws overlay scroll bars by default (they take no
  // room, so there is nothing to lose); GTK_OVERLAY_SCROLLING=0 gives it the
  // classic bars macOS shows with "Show scroll bars: Always" and Windows
  // always shows, where a modal's scroll lock takes the bar away and the page
  // widens. The setting is this block's alone.
  before(async () => {
    process.env.GTK_OVERLAY_SCROLLING = "0";
    await relaunchApp();
    await createDatabase({ name: "Scroll bars" });
    // Enough notes for the record to scroll well past its plate.
    const notes = Array.from({ length: 80 }, (_, i) => `Range note ${i + 1}.`).join("\n");
    await addFirearm({
      make: "E2EBars",
      model: "Long",
      caliber: "9mm",
      type: "Handgun",
      serial: "BAR-1",
      notes,
    });
  });

  after(() => {
    delete process.env.GTK_OVERLAY_SCROLLING;
  });

  const snapshot = () =>
    browser.execute((selectors: string[]) => {
      const rects: Record<string, { left: number; right: number }> = {};
      for (const selector of selectors) {
        const box = document.querySelector(selector)?.getBoundingClientRect();
        if (box) rects[selector] = { left: box.left, right: box.right };
      }
      return { scrollbar: window.innerWidth - document.documentElement.clientWidth, rects };
    }, PAGE_BARS);

  /** Opens something that locks scrolling with `open`, checks that every bar
   * is where it was and that the lock took the scroll bar away, then `close`s it. */
  async function expectBarsStay(open: () => Promise<void>, close: () => Promise<void>) {
    // A toast leaves on its own timer (4 s for a success), so on a slow run
    // one that is there for `before` can be gone by `during` and the corner
    // narrows to its right edge (#145). Start with none: the corner's right
    // edge is what a scroll lock could move.
    await browser.execute(() =>
      document.querySelectorAll<HTMLButtonElement>(".hd-toast__close").forEach((b) => b.click()),
    );
    await $(".hd-toast").waitForExist({ reverse: true });
    await settle();
    const before = await snapshot();
    // On Linux the bar is there to be taken away: without this a run with
    // overlay bars would pass whatever the page did.
    if (process.platform === "linux") expect(before.scrollbar).toBeGreaterThan(0);
    await open();
    await settle();
    const during = await snapshot();
    expect(await browser.execute(() => document.body.hasAttribute("data-scroll-locked"))).toBe(
      true,
    );
    expect(during.scrollbar).toBe(0);
    expect(during.rects).toEqual(before.rects);
    await close();
  }

  const closeModal = async () => {
    await browser.keys(["Escape"]);
    await $('[role="dialog"], [role="alertdialog"], [role="menu"]').waitForExist({
      reverse: true,
    });
    await settle();
  };

  it("keeps the top bar, the pinned strip and the toasts in place under a dialog, a confirmation and a menu (#117)", async () => {
    // The page's top: the top bar and toasts are all there is to move.
    await browser.execute(() => window.scrollTo({ top: 0, behavior: "instant" }));
    await settle();
    await expectBarsStay(() => clickButton("Edit"), closeModal);

    // Scrolled until the strip shows, which is fixed to the window's edges.
    await scrollToPinnedStrip();
    await expectBarsStay(() => clickPinned("Edit"), closeModal);
    await expectBarsStay(() => clickPinned("Delete"), closeModal);
    await expectBarsStay(() => openMenu("button.hd-db-menu"), closeModal);
  });
});

/**
 * 027's journey through the real app: the IPC fields, the upgrade step's
 * search indexes on a new database, and suggestions across both record kinds.
 * The rules are checked in Rust (`acquisition_test.rs`) and Vitest.
 */
describe("027 US1 - Record how an item was acquired, and from whom", () => {
  /** The value beside `label` on the record page. */
  const fact = (label: string) =>
    browser.execute((label: string) => {
      const term = [...document.querySelectorAll("dt")].find((el) => el.textContent === label);
      return term?.nextElementSibling?.textContent ?? null;
    }, label);

  /** Types `text` into Acquired from in the open form and leaves the field. */
  async function enterSource(text: string) {
    const input = await $('[role="dialog"] [data-field="acquisitionSource"] input');
    await input.click();
    await fill("Acquired from", text);
    await browser.execute((el: HTMLElement) => el.blur(), input);
    await settle();
  }

  const groupHeadings = () =>
    browser.execute(() =>
      [...document.querySelectorAll(".hd-group__title")].map((el) => el.textContent ?? ""),
    );

  it("records a firearm and an accessory, reuses the source, and finds both (027 US1-2, US3-2, US4-1, US4-3)", async () => {
    await goTo("Collection");
    await addFirearm({
      make: "Acquired",
      model: "Rifle",
      caliber: ".22",
      type: "Rifle",
      serial: "ACQ-1",
    });
    await clickButton("Edit");
    await selectOption("How acquired", "Inherited");
    await enterSource("Whitfield Estate");
    await clickButton("Save changes");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(await fact("How acquired")).toBe("Inherited");
    expect(await fact("Acquired from")).toBe("Whitfield Estate");

    // The accessory form's field snaps to the firearm's spelling.
    await goTo("Accessories");
    await clickButton("Add accessory");
    await $('[role="dialog"]').waitForExist();
    await selectOption("Kind", "Sling");
    await fill("Make", "Acquired");
    await fill("Model", "Sling");
    await selectOption("How acquired", "Gift");
    await enterSource("whitfield  estate");
    expect(await fieldValue("Acquired from")).toBe("Whitfield Estate");
    await clickButton("Save");
    await $("#record-name").waitForExist({ timeout: 8000 });
    await settle();
    expect(await fact("How acquired")).toBe("Gift");
    expect(await fact("Acquired from")).toBe("Whitfield Estate");

    await goTo("Accessories");
    await search("whitfield est");
    expect(await listedNames()).toHaveLength(1);
    await groupBy("How acquired");
    expect((await groupHeadings()).join()).toContain("Gift");
    await groupBy("No grouping");
    await search("");

    await goTo("Collection");
    // The longer Group by menu stays inside the window and scrolls, so its
    // last choices can be reached with a mouse.
    await openMenu('button[aria-haspopup="menu"][aria-label^="Group by"]');
    await settle();
    const menu = await browser.execute(() => {
      const el = document.querySelector<HTMLElement>('[role="menu"]')!;
      el.scrollTop = el.scrollHeight;
      const last = [...el.querySelectorAll('[role="menuitemradio"]')].at(-1)!;
      return {
        bottom: el.getBoundingClientRect().bottom,
        lastBottom: last.getBoundingClientRect().bottom,
        window: window.innerHeight,
      };
    });
    // Under a pixel over is the engine's sub-pixel placement.
    expect(menu.bottom).toBeLessThan(menu.window + 1);
    expect(menu.lastBottom).toBeLessThanOrEqual(menu.window);
    await browser.keys(["Escape"]);
    await $('[role="menu"]').waitForExist({ reverse: true });

    await search("inherit");
    expect(await listedNames()).toContain("Acquired Rifle");
    await groupBy("Acquired from");
    expect((await groupHeadings()).join()).toContain("Whitfield Estate");
    await groupBy("None");
    await search("");
  });
});
