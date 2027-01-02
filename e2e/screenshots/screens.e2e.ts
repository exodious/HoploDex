import fs from "node:fs";
import path from "node:path";
import {
  $,
  $$,
  answerChooser,
  answerPassphrase,
  back,
  browser,
  choose,
  filter,
  groupBy,
  clickButton,
  clickEl,
  fill,
  goTo,
  holdBack,
  openMenu,
  openPhysicalGroup,
  pressEscape,
  search,
  selectOption,
  settle,
  sortBy,
  toggle,
} from "../support/ui";
import {
  addFirearm,
  chooseMenuItem,
  createDatabase,
  dropFiles,
  confirmTakeOver,
  invokeCommand,
  requestQuit,
  selectChooserRow,
  selectedChooserRow,
  scratchDocuments,
  submitPassphrase,
  settleChooserPlate,
  switchDatabase,
  unlock,
  waitForChooser,
  waitForCollection,
} from "../support/ui";
import { killApp, relaunchApp } from "../support/app";
import { logOnByDefault, repoRoot } from "../support/build";
import { chooseImportFiles } from "../support/importExport";
import { copyReleaseFixture, sandboxPath, seedCollection } from "../support/sandbox";
import {
  SCREENSHOT_WINDOW,
  chooseTheme,
  resizeWindow,
  shot,
  shotDisplay,
} from "../support/screenshots";
import { zoomTo } from "../support/zoom";

/**
 * The standard screenshot set for pull requests that change the UI: the main
 * screens and dialogs, in light and dark mode, against the human-testing
 * collection (wdio.conf.ts seeds it for specs in this directory). Not part of
 * `npm run test:e2e`; run it with `npm run screenshots`, which writes
 * `<nn>-<screen>-<theme>.png` to e2e/screenshots-out/.
 *
 * Names are stable, so running it on the base branch and on the PR branch
 * gives before/after pairs. Add a screen here when a change adds one; the
 * screens that need a sandbox with no databases are in first-run.e2e.ts.
 */

const RECORD = "Glock 19 Gen5"; // the seeded record with photos, documents and every detail

async function openRecord(name: string) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const button = [...document.querySelectorAll<HTMLElement>(".hd-row__name")].find((b) =>
          b.textContent?.trim().startsWith(wanted),
        );
        button?.click();
        if (!button) {
          // Only the rows near the viewport are drawn (#109): look further on, then from the top.
          const end =
            window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 1;
          window.scrollTo(0, end ? 0 : window.scrollY + window.innerHeight * 0.8);
        }
        return Boolean(button);
      }, name),
    { timeout: 15000, interval: 200, timeoutMsg: `no firearm "${name}" in the list` },
  );
  await $("#record-name").waitForExist();
  await settle();
}

/** Scrolls to the bottom of a long page, so the pinned strip (the
 * continuation of the page's heading) shows, and shoots the viewport. */
async function shotScrolled(name: string) {
  await browser.execute(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await $(".hd-runhead").waitForExist();
  await shot(name);
  await browser.execute(() => window.scrollTo(0, 0));
  await $(".hd-runhead").waitForExist({ reverse: true });
}

/** Scrolls a record page until its action bar has just gone under the top
 * bar, so the pinned strip shows (#47) with the plate still in view, shoots
 * the viewport, and scrolls back to the top. */
async function shotPastActionBar(name: string) {
  await browser.execute(() => {
    const topbar = document.querySelector(".hd-topbar")!.getBoundingClientRect().bottom;
    const bar = document.querySelector(".hd-record__bar")!.getBoundingClientRect();
    window.scrollTo({ top: window.scrollY + bar.bottom - topbar + 4, behavior: "instant" });
  });
  await $(".hd-runhead").waitForExist();
  await settle();
  await shot(name);
  await browser.execute(() => window.scrollTo({ top: 0, behavior: "instant" }));
  await $(".hd-runhead").waitForExist({ reverse: true });
}

/** Scrolls a grouped list (issue #51) into its second group, so the heading
 * row under the top bar and that group's title under it both show over rows
 * scrolling beneath, shoots the viewport, and scrolls back to the top. */
async function shotStuckRows(name: string) {
  await browser.execute(() => {
    const topbar = document.querySelector(".hd-topbar")!.getBoundingClientRect().bottom;
    const head = document.querySelector(".hd-table thead")!.getBoundingClientRect().height;
    const titles = [...document.querySelectorAll(".hd-group-row")];
    const target = titles[1] ?? titles[0];
    window.scrollTo({
      top: window.scrollY + target.getBoundingClientRect().top - topbar - head + 120,
      behavior: "instant",
    });
  });
  await settle();
  await shot(name);
  await browser.execute(() => window.scrollTo({ top: 0, behavior: "instant" }));
}

async function openDialog(button: string) {
  await clickButton(button);
  await $('[role="dialog"]').waitForExist();
  await settle();
}

/** Sends `event` to the page as if the backend had, for a state the
 * seeded collection doesn't reach on its own. Returns once the emit call has
 * resolved and the page has settled; a caller waits for what it expects to
 * appear. (This call bypasses `invoke()`, so the busy count doesn't see it.) */
async function emitFromBackend(event: string, payload: unknown) {
  await browser.execute(
    async (name: string, data: unknown) => {
      const internals = (
        window as unknown as {
          __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
        }
      ).__TAURI_INTERNALS__;
      try {
        await internals.invoke("plugin:event|emit", { event: name, payload: data });
      } catch {
        // Settled either way: a rejected emit is not this helper's to report.
      }
    },
    event,
    payload,
  );
  await settle();
}

/** Dismisses the open dialog the way Escape would, without saving. It must
 * be cancelable like a real key press: the dialog cancels it, which stops the
 * record page's own Escape handler from also going back to the list. */
async function closeDialog() {
  await discardForm();
}

// --- 007's document viewer ----------------------------------------------------

/** Starts recording `preview:pdf-ready` in the page, the way the frontend's
 * own listener gets it, so a shot waits until the PDF surface is there. Safe
 * to call again: it listens once per page. */
async function recordPdfReady() {
  await browser.execute(() => {
    const page = window as unknown as {
      __hdPdfReady?: number;
      __TAURI_INTERNALS__: {
        transformCallback: (callback: () => void) => number;
        invoke: (cmd: string, args: unknown) => Promise<unknown>;
      };
    };
    if (page.__hdPdfReady !== undefined) return;
    page.__hdPdfReady = 0;
    const handler = page.__TAURI_INTERNALS__.transformCallback(() => {
      page.__hdPdfReady = (page.__hdPdfReady ?? 0) + 1;
    });
    void page.__TAURI_INTERNALS__.invoke("plugin:event|listen", {
      event: "preview:pdf-ready",
      target: { kind: "Any" },
      handler,
    });
  });
}

const pdfReadyCount = () =>
  browser.execute(() => (window as unknown as { __hdPdfReady?: number }).__hdPdfReady ?? 0);

const VIEWER = ".hd-dialog__content--xl";

/** Clicks the document's name in the record's list, which opens the viewer. */
async function openDocument(name: string) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const button = [...document.querySelectorAll<HTMLElement>("button.hd-doc__name")].find(
          (b) => b.textContent?.trim() === wanted,
        );
        button?.click();
        return Boolean(button);
      }, name),
    { timeout: 5000, timeoutMsg: `no document "${name}" in the list` },
  );
  await $(`${VIEWER} .hd-dialog__title`).waitForExist();
  await settle();
}

async function closeViewer() {
  await pressEscape();
  await $(VIEWER).waitForExist({ reverse: true });
  await settle();
}

async function waitForViewerStatus(startsWith: string) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string) =>
          [...document.querySelectorAll(`.hd-dialog__content--xl [role="status"]`)].some((el) =>
            el.textContent?.trim().startsWith(wanted),
          ),
        startsWith,
      ),
    { timeout: 10000, timeoutMsg: `the viewer never said "${startsWith}"` },
  );
}

/** Puts the focus in the input at `selector` (the first match). Scripted
 * rather than real input, as is all of this walk's, so it runs on every
 * platform. The suggestion lists answer to a scripted focus, change and
 * keydown as to real ones. */
async function focusInput(selector: string) {
  const found = await browser.execute((selector: string) => {
    const input = document.querySelector<HTMLInputElement>(selector);
    input?.focus();
    return Boolean(input);
  }, selector);
  if (!found) throw new Error(`focusInput: nothing matches "${selector}"`);
}

/** Focuses the input at `selector` and replaces its text with `text`, as
 * selecting it all and typing would: the change brings its suggestion list up. */
async function typeInto(selector: string, text: string) {
  await browser.execute(
    (selector: string, text: string) => {
      const input = document.querySelector<HTMLInputElement>(selector)!;
      input.focus();
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    },
    selector,
    text,
  );
}

/** Presses Escape on whatever has focus. It must be cancelable like a real
 * key press: an open suggestion list cancels it, so the dialog stays open. */
async function pressEscapeKey() {
  await browser.execute(() =>
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
    ),
  );
}

/** Closes the suggestion list of the form field `field` (Caliber by default)
 * if it comes up, which the shots don't want. Moving the focus to Caliber, or
 * typing a cartridge, can bring a list up. Escape closes the list only if it
 * is up: with none, it would close the form. The list's options come from
 * the backend, so a list that is not up yet looks the same as one that never
 * comes: this waits for the focus, then for the app to be idle, and only then
 * decides. */
async function closeListIfOpen(field = "caliber") {
  await browser.waitUntil(
    () =>
      browser.execute(
        (field: string) =>
          Boolean(document.activeElement?.closest(`[role="dialog"] [data-field="${field}"]`)),
        field,
      ),
    { timeout: 5000, timeoutMsg: `the focus never reached ${field}` },
  );
  await settle();
  if (await $('[role="listbox"]').isDisplayed()) {
    await pressEscapeKey();
    await $('[role="listbox"]').waitForExist({ reverse: true });
  }
}

/** Closes the open form without saving, whether or not it asks first. */
async function discardForm() {
  await browser.execute(() =>
    document.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
    ),
  );
  // The form closes at once, or asks first: wait for either.
  await browser.waitUntil(() =>
    browser.execute(
      () =>
        !document.querySelector('[role="dialog"]') ||
        Boolean(document.querySelector('[role="alertdialog"]')),
    ),
  );
  await settle();
  // 014 FR-021a's question, or 003's save / discard / cancel.
  if (await $('[role="alertdialog"]').isExisting())
    await clickButton((await $("button=Discard").isExisting()) ? "Discard" : "Discard changes");
  await $('[role="dialog"]').waitForExist({ reverse: true });
  await settle();
}

/** Scrolls a form field to the middle of the window, so its list or note is in view. */
async function centerField(field: string) {
  await browser.execute((name: string) => {
    document
      .querySelector(`[role="dialog"] [data-field="${name}"]`)
      ?.scrollIntoView({ block: "center" });
  }, field);
  await settle();
}

/** Opens or closes a folded form group (a heading holding a button with
 * `aria-expanded`) in the open dialog, by its title. */
async function setGroup(title: string, open: boolean) {
  await browser.execute(
    (wanted: string, want: boolean) => {
      const button = [
        ...document.querySelectorAll<HTMLElement>('[role="dialog"] button[aria-expanded]'),
      ].find((b) => b.textContent?.trim().startsWith(wanted));
      if (button && (button.getAttribute("aria-expanded") === "true") !== want) button.click();
    },
    title,
    open,
  );
  await settle();
}

/** Opens a record's Mount menu and leaves it open. */
async function openMountMenu() {
  await openMenu('.hd-mounted-section .hd-panel__head button[aria-haspopup="menu"]');
  await settle();
}

/** Opens the Delete question of the record page (a confirmation, not a form). */
async function openDeleteQuestion() {
  await clickButton("Delete");
  await $('[role="alertdialog"]').waitForExist();
  await settle();
}

// The app starts at the chooser, listing the seeded databases. It has to be
// shot in both themes before a database is opened.
describe("Screenshots: the chooser", () => {
  for (const theme of ["Light", "Dark"] as const) {
    const suffix = theme.toLowerCase();

    it(`chooser and create database (${suffix})`, async () => {
      await waitForChooser();
      await chooseTheme(theme);
      await settleChooserPlate();
      await shot(`14-chooser-${suffix}`);

      // The passphrase, its strength hint and the acknowledgment are in the
      // native dialog Create database… opens (amended 2026-11-04 to 003 FR-007),
      // which a page screenshot can't take: the walk shows the page's part.
      await openDialog("Create a new database…");
      await shot(`16-create-database-${suffix}`, { fullPage: true });
      await closeDialog();
    });

    it(`open on another computer (${suffix})`, async () => {
      // The seeded "Shared collection" is marked open on "Workshop PC".
      await selectChooserRow("Shared collection");
      await submitPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
      await $("button=Take over…").waitForExist();
      await settleChooserPlate();
      await shot(`17-open-elsewhere-${suffix}`);
      await clickButton("Go back");
      await selectChooserRow("Main collection");
    });
  }

  after(async () => {
    await unlock(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
  });
});

for (const theme of ["Light", "Dark"] as const) {
  const suffix = theme.toLowerCase();

  describe(`Screenshots (${suffix})`, () => {
    before(async () => {
      await goTo("Collection");
      await chooseTheme(theme);
    });

    it("collection", async () => {
      await $$(".hd-row__name")[0].waitForExist();
      await shot(`01-collection-list-${suffix}`);

      // The window's minimum width: the top bar fits in one row (#108).
      await resizeWindow(800, SCREENSHOT_WINDOW.height);
      await shot(`88-collection-list-minimum-width-${suffix}`);
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);

      await choose("Tiles");
      await $$(".hd-tile__name")[0].waitForExist();
      await shot(`02-collection-tiles-${suffix}`);
      await choose("List");

      await search("12 gauge");
      await shot(`03-collection-search-${suffix}`);
      await search("");

      // 021: the Filter menu, and a list it narrows, with the heading that
      // follows it and Reset all.
      await openMenu('button[aria-haspopup="menu"][aria-label^="Filter"]');
      await shot(`107-collection-filter-menu-${suffix}`);
      await pressEscape();
      await filter("Without photos");
      await shot(`108-collection-filtered-${suffix}`);
      await clickButton("Reset all");

      await goTo("Accessories");
      await filter("Without photos");
      await shot(`109-accessories-filtered-${suffix}`);
      await clickButton("Reset all");
      await goTo("Collection");
      // 034: the Documents group, and a list it narrows, here and on the
      // Accessories page.
      await openMenu('button[aria-haspopup="menu"][aria-label^="Filter"]');
      await shot(`129-collection-documents-filter-menu-${suffix}`);
      await pressEscape();
      await filter("Without documents");
      await shot(`130-collection-documents-filtered-${suffix}`);
      await clickButton("Reset all");
      await goTo("Accessories");
      await filter("With documents");
      await shot(`131-accessories-documents-filtered-${suffix}`);
      await clickButton("Reset all");
      await goTo("Collection");
      // 022 contracts/ui-sort.md §3, §4: the open menu, then the list sorted
      // by Date acquired, its date under each serial.
      await openMenu('button[aria-haspopup="menu"][aria-label^="Sort by"]');
      await settle();
      await shot(`110-collection-sort-menu-${suffix}`);
      await pressEscape();
      await sortBy("Date acquired");
      await shot(`111-collection-sorted-by-date-acquired-${suffix}`);
      await sortBy("Make & model");

      // 023 FR-012, FR-014: the values out of date, each with its date's line.
      await filter("Over a year ago");
      await shot(`113-collection-value-filter-${suffix}`);
      await clickButton("Reset all");

      // 039 FR-009: sorted by Last verified, each date past the period marked.
      await sortBy("Last verified");
      await shot(`140-collection-sorted-by-last-verified-${suffix}`);
      await choose("Tiles");
      await $$(".hd-tile__name")[0].waitForExist();
      await shot(`141-collection-tiles-sorted-by-last-verified-${suffix}`);
      await choose("List");
      await sortBy("Make & model");

      // 023 FR-007: two rows ticked, and the bar over the list.
      const boxes = await $$('.hd-table .hd-col--select button[role="checkbox"]');
      await boxes[0].click();
      await boxes[1].click();
      await $(".hd-selection-bar").waitForExist();
      await shot(`114-collection-selected-${suffix}`);
      await clickButton("Clear selection");
    });

    it("the slideshow, its controls, caption and options (030)", async () => {
      // A fixed random source, so each run shows the same photos.
      await browser.execute(() => {
        const page = window as unknown as { __random?: () => number };
        page.__random = Math.random;
        Math.random = () => 0;
      });
      await clickButton("Slideshow");
      await browser.execute(() => {
        Math.random = (window as unknown as { __random: () => number }).__random;
      });
      const photo = () =>
        browser.waitUntil(
          () =>
            browser.execute(() => {
              const img = document.querySelector<HTMLImageElement>("img[data-photo]");
              return Boolean(img?.complete && img.naturalWidth > 0);
            }),
          { timeoutMsg: "the slideshow showed no photo" },
        );
      await photo();
      await browser.keys([" "]);
      // At rest the photo is alone; any key or pointer move brings the controls.
      await browser.waitUntil(
        async () => (await $(".hd-show").getAttribute("data-controls")) === "hidden",
        { timeout: 8000, timeoutMsg: "the slideshow's controls never faded" },
      );
      await settle();
      await shot(`116-slideshow-photo-alone-${suffix}`);

      await browser.keys(["i"]);
      await $(".hd-show__caption").waitForExist();
      await settle();
      await shot(`117-slideshow-caption-and-controls-${suffix}`);

      await openMenu(".hd-show__options");
      await settle();
      await shot(`118-slideshow-options-${suffix}`);
      await pressEscape();

      // The window's minimum width: the caption and the buttons stay apart.
      await resizeWindow(800, SCREENSHOT_WINDOW.height);
      await browser.keys(["Shift"]);
      await settle();
      await shot(`119-slideshow-minimum-width-${suffix}`);
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);

      await browser.keys(["Shift"]);
      await clickButton("Close");
      await $$(".hd-row__name")[0].waitForExist();
    });

    it("the audit: a step under its bar, a marked step with its marker, and the summary (036)", async () => {
      await clickButton("Audit");
      await $(".hd-audit-bar").waitForExist();
      await settle();
      await shot(`136-audit-step-${suffix}`, { fullPage: true });

      // 036 FR-010, FR-013: the page's own Mark verified leaves its Changed
      // tag; the bar's marks, moves on and offers Undo.
      await clickButton("Mark verified");
      await $(".hd-titleblock__cell .hd-changed").waitForExist();
      await shot(`137-audit-step-marked-${suffix}`);
      await clickButton("Mark verified & next");
      await $(".hd-audit-bar__status .hd-button").waitForExist();
      await shot(`138-audit-step-undo-${suffix}`);

      for (let i = 0; i < 60 && !(await $(".hd-audit-summary").isExisting()); i += 1) {
        const finish = await $("button*=Finish");
        const button = (await finish.isExisting()) ? finish : await $("button*=Next");
        await button.click();
        await settle();
      }
      await $(".hd-audit-summary").waitForExist();
      await shot(`139-audit-summary-${suffix}`, { fullPage: true });
      await clickButton("Back to Collection");
      await $$(".hd-row__name")[0].waitForExist();
    });

    it("firearm record and its dialogs", async () => {
      await openRecord(RECORD);
      await shot(`04-record-${suffix}`, { fullPage: true });
      await shotScrolled(`04-record-scrolled-${suffix}`);
      await shotPastActionBar(`85-record-scrolled-past-action-bar-${suffix}`);

      await openDialog("Edit");
      await shot(`05-edit-firearm-${suffix}`, { fullPage: true });
      // 014 US1: a changed field's marker and revert, and Save enabled.
      await fill("Nickname", "Range gun");
      await settle();
      await shot(`05b-edit-firearm-changed-${suffix}`);
      await closeDialog();

      // 014 FR-005, FR-014: "no serial number" disables the serial number, so
      // its change and revert are on the checkbox alone.
      await openDialog("Edit");
      await toggle("This firearm has no serial number");
      await settle();
      await centerField("serialNumber");
      await shot(`05c-edit-firearm-no-serial-${suffix}`);
      await closeDialog();

      // 014 FR-012: a changed origin with the field it revealed filled in; its
      // revert puts both back.
      await openDialog("Edit");
      await setGroup("Origin and year of manufacture", true);
      await choose("Re-imported");
      await settle();
      if (await $('[role="alertdialog"]').isExisting()) await clickButton("Discard and change");
      await fill("Importer", "Century Arms");
      await settle();
      await centerField("origin");
      await shot(`05d-edit-firearm-origin-revealed-${suffix}`);
      await closeDialog();

      await openDialog((await $("button=Edit coverage").isExisting()) ? "Edit coverage" : "Assign");
      await shot(`06-coverage-${suffix}`);
      await closeDialog();

      await openDialog("Mark disposed");
      await shot(`07-mark-disposed-${suffix}`);
      await closeDialog();

      // Quitting with an edit under way asks save, discard or cancel.
      await openDialog("Edit");
      await fill("Notes", "Swapped the grips for the walnut set.");
      await requestQuit();
      await $('[role="alertdialog"]').waitForExist();
      await shot(`25-unsaved-changes-${suffix}`);
      await clickButton("Cancel");
      await $('[role="alertdialog"]').waitForExist({ reverse: true });
      await closeDialog();

      await back();
    });

    it("add firearm", async () => {
      await openDialog("Add firearm");
      await shot(`08-add-firearm-${suffix}`, { fullPage: true });
      await closeDialog();
    });

    // 004 contracts/ui-entry.md §9.
    it("suggestions, guesses and notes in the firearm form", async () => {
      await groupBy("Cartridge");
      await $$("h2.hd-group__title")[0].waitForExist();
      await shot(`31-grouped-by-cartridge-${suffix}`);
      await groupBy("Type");

      await openDialog("Add firearm");
      await typeInto('[data-field="make"] input', "Gl");
      await $('[role="listbox"]').waitForDisplayed({ timeout: 5000 });
      await centerField("make");
      await shot(`28-make-suggestions-${suffix}`);
      await pressEscapeKey();
      await $('[role="listbox"]').waitForExist({ reverse: true });

      // Mounted on (006) pushes Cartridge below the footer: bring it into view first.
      await centerField("cartridge");
      await typeInto('[data-field="cartridge"] input', "9mm");
      await $('[role="listbox"]').waitForDisplayed({ timeout: 5000 });
      await centerField("cartridge");
      await shot(`29-cartridge-suggestions-${suffix}`);
      await pressEscapeKey();
      await $('[role="listbox"]').waitForExist({ reverse: true });

      // A custom cartridge whose bore can be read from its name: the caliber
      // is filled in, marked as a guess, once the focus moves on.
      await typeInto('[data-field="cartridge"] input', ".30 Custom Improved");
      await closeListIfOpen("cartridge");
      await focusInput('[role="dialog"] [data-field="caliber"] input');
      await $(".hd-guess-tag").waitForExist({ timeout: 5000 });
      await closeListIfOpen();
      await centerField("caliber");
      await shot(`30-caliber-guess-${suffix}`);
      await discardForm();

      // Changing the cartridge of a saved firearm suggests a caliber rather
      // than replacing the one on record.
      await openRecord("Savage 110");
      await openDialog("Edit");
      // Mounted on (006) pushes Cartridge below the footer: bring it into view first.
      await centerField("cartridge");
      await typeInto('[data-field="cartridge"] input', "9x19mm Parabellum");
      await closeListIfOpen("cartridge");
      await focusInput('[role="dialog"] [data-field="caliber"] input');
      await $(".hd-caliber-suggestion").waitForExist({ timeout: 5000 });
      await closeListIfOpen();
      await centerField("caliber");
      await shot(`32-caliber-suggestion-${suffix}`);
      await discardForm();
      await back();

      // A type that doesn't allow the recorded action clears it, with a note.
      await openRecord("Mossberg 500");
      await openDialog("Edit");
      await choose("Handgun");
      await browser.waitUntil(
        () =>
          browser.execute(() =>
            Boolean(
              document
                .querySelector('[role="dialog"] [data-field="actionTypeId"]')
                ?.textContent?.includes("the action was cleared"),
            ),
          ),
        { timeout: 5000, timeoutMsg: "the cleared-action note never appeared" },
      );
      await centerField("actionTypeId");
      await shot(`33-action-cleared-${suffix}`);
      await discardForm();
      await back();
    });

    // 005 contracts/ui-registration.md §10. The
    // export dialog's registration note is in 13-export below: the seeded
    // collection has registered firearms, so its note names them.
    it("a suppressor and a registration in the firearm form", async () => {
      // Type Suppressor: Rated cartridge (filled in) and Caliber, the bore,
      // with their hints, no Action, Physical details open without barrel
      // length or capacity; at the default and minimum width.
      await openRecord("Dead Air Sandman-K");
      await openDialog("Edit");
      await openPhysicalGroup();
      await shot(`35-suppressor-form-${suffix}`, { fullPage: true });
      await resizeWindow(800, 1400);
      await centerField("caliber");
      await shot(`36-suppressor-form-minimum-width-${suffix}`);
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);
      await discardForm();
      await back();

      // Registration section: closed with its prompt, then open with only
      // "Registered as", on a suppressor with no classification.
      await openRecord("SilencerCo Sparrow 22");
      await openDialog("Edit");
      await setGroup("Registration", false);
      await centerField("registrationClassId");
      await shot(`38-registration-closed-${suffix}`);
      await setGroup("Registration", true);
      await centerField("registrationClassId");
      await shot(`39-registration-open-empty-${suffix}`);
      await discardForm();
      await back();

      // A type change that clears recorded values says so before saving.
      await openRecord("Mossberg 500");
      await openDialog("Edit");
      await choose("Suppressor");
      await centerField("firearmTypeId");
      await shot(`37-type-change-clearing-note-${suffix}`);
      await discardForm();
      await back();

      // A registered record: closed with a summary, open with every detail
      // and the Form list showing the built-in names, and the question before
      // the classification is cleared.
      await openRecord("Dead Air Sandman-K");
      await shot(`41-registration-panel-${suffix}`, { fullPage: true });
      await openDialog("Edit");
      await setGroup("Registration", false);
      await centerField("registrationClassId");
      await shot(`40-registration-closed-summary-${suffix}`);
      await setGroup("Registration", true);
      await centerField("registrationForm");
      await typeInto('[data-field="registrationForm"] input', "F");
      await $('[role="listbox"]').waitForDisplayed({ timeout: 5000 });
      await centerField("registrationForm");
      await shot(`42-registration-open-details-${suffix}`);
      await pressEscapeKey();
      await $('[role="listbox"]').waitForExist({ reverse: true });
      await selectOption("Registered as", "Unspecified");
      await $('[role="alertdialog"]').waitForExist();
      await shot(`43-clear-classification-${suffix}`);
      await clickButton("Keep them");
      await $('[role="alertdialog"]').waitForExist({ reverse: true });

      // The guide at "Registered items", from the form's own link.
      await clickButton("How to record registrations");
      await $(".hd-origin-guide__part").waitForDisplayed({ timeout: 5000 });
      await settle();
      await shot(`44-registered-items-guide-${suffix}`);
      // Only the guide closes: the form under it stays open.
      await browser.execute(() =>
        document.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
        ),
      );
      await $(".hd-origin-guide__part").waitForExist({ reverse: true });
      await discardForm();
      await back();
    });

    it("grouping by registration, and the suppressor drawing", async () => {
      // From the top, wherever the walk before left the list scrolled to.
      await browser.execute(() => window.scrollTo(0, 0));
      await openMenu('button[aria-haspopup="menu"][aria-label^="Group by"]');
      await settle();
      await shot(`45-grouping-menu-${suffix}`);
      // 027: the menu scrolls to its last section in a window this tall.
      await browser.execute(() => {
        const menu = document.querySelector<HTMLElement>('[role="menu"]')!;
        menu.scrollTop = menu.scrollHeight;
      });
      await settle();
      await shot(`45b-grouping-menu-scrolled-${suffix}`);
      await browser.execute(() => {
        [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')]
          .find((m) => (m.textContent ?? "").trim() === "Registered as")
          ?.click();
      });
      await $$("h2.hd-group__title")[0].waitForExist();
      await shot(`46-grouped-by-registered-as-${suffix}`);
      await groupBy("Type");
      // #51: one table, its heading and the current group's title sticky.
      await shotStuckRows(`86-grouped-list-sticky-rows-${suffix}`);
      // The same list at the minimum width: nothing in the table is cut off (#108).
      await resizeWindow(800, SCREENSHOT_WINDOW.height);
      await shot(`89-grouped-list-minimum-width-${suffix}`);
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);

      await choose("Tiles");
      await $$(".hd-tile__name")[0].waitForExist();
      // Only the tiles near the viewport are drawn (#109): scroll until this one is.
      await browser.waitUntil(
        () =>
          browser.execute(() => {
            const tile = [...document.querySelectorAll<HTMLElement>(".hd-tile__name")].find((t) =>
              t.textContent?.includes("Sparrow 22"),
            );
            if (tile) tile.scrollIntoView({ block: "center" });
            else window.scrollBy(0, window.innerHeight * 0.8);
            return Boolean(tile);
          }),
        // At 200% zoom (`--zoom=200`) a tile is a row of its own, the tiles a long way down.
        { timeout: 60000, interval: 200, timeoutMsg: "no Sparrow 22 tile" },
      );
      await settle();
      await shot(`47-suppressor-tiles-${suffix}`);
      await choose("List");
    });

    // 006 contracts/ui-accessories.md §13. The
    // collection's mount lines, the Mount menu and the export disclosure are
    // below; the import report with a mount warning is its own walk at the end.
    it("the Accessories page", async () => {
      await goTo("Accessories");
      await $("h1=Accessories").waitForExist();
      await $$(".hd-row__name")[0].waitForExist();
      await groupBy("Kind");
      await $$("h2.hd-group__title")[0].waitForExist();
      await shot(`48-accessories-list-${suffix}`);

      await choose("Tiles");
      await $$(".hd-tile__name")[0].waitForExist();
      await shot(`49-accessories-tiles-${suffix}`);
      await choose("List");

      await groupBy("Mounted on");
      await $$("h2.hd-group__title")[0].waitForExist();
      await shot(`50-accessories-grouped-by-mounted-on-${suffix}`, { fullPage: true });
      await groupBy("Kind");
      await $$("h2.hd-group__title")[0].waitForExist();
      await shotStuckRows(`87-accessories-grouped-list-sticky-rows-${suffix}`);
      await resizeWindow(800, SCREENSHOT_WINDOW.height);
      await shot(`90-accessories-list-minimum-width-${suffix}`);
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);

      // 022 FR-013: the same Sort by menu, less Year of manufacture.
      await openMenu('button[aria-haspopup="menu"][aria-label^="Sort by"]');
      await settle();
      await shot(`112-accessories-sort-menu-${suffix}`);
      await pressEscape();
    });

    it("the accessory form", async () => {
      await openDialog("Add accessory");
      await shot(`51-add-accessory-${suffix}`, { fullPage: true });
      await resizeWindow(800, 1400);
      await shot(`52-add-accessory-minimum-width-${suffix}`);
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);
      await discardForm();
    });

    it("an accessory record with its chain", async () => {
      // Red dot on a scope on an upper on a receiver: the chain is three deep.
      await openRecord("Holosun HS403B");
      await shot(`53-accessory-record-${suffix}`, { fullPage: true });
      await back();
      await goTo("Collection");
    });

    it("a firearm record with its Mounted section, and mounting", async () => {
      await openRecord("LaRue Tactical PredatAR lower");
      await $(".hd-mounted-section").waitForExist();
      await browser.execute(() =>
        document.querySelector(".hd-mounted-section")?.scrollIntoView({ block: "center" }),
      );
      await shot(`54-firearm-mounted-section-${suffix}`);

      await back();

      // A rifle with its Mount menu open (New accessory… only, 014 FR-028).
      await openRecord("Ruger Hawkeye Hunter");
      await browser.execute(() =>
        document.querySelector(".hd-mounted-section")?.scrollIntoView({ block: "center" }),
      );
      await openMountMenu();
      await shot(`55-mount-menu-${suffix}`);
      await pressEscapeKey();
      await $('[role="menu"]').waitForExist({ reverse: true });

      // 014 US5: the edit form's Mounted list, with a removal held until
      // Save, then a record mounted elsewhere added, moving from there.
      await clickButton("Change what's mounted…");
      await $('[role="dialog"]').waitForExist({ timeout: 5000 });
      await settle();
      await clickButton("Remove");
      await typeInto('[role="dialog"] [data-field="mounted"] [role="combobox"]', "holo");
      await $('[role="listbox"]').waitForExist({ timeout: 5000 });
      await settle();
      await shot(`56-mounted-list-search-${suffix}`);
      await browser.execute(() => {
        [...document.querySelectorAll<HTMLElement>('[role="option"]')]
          .find((o) => (o.textContent ?? "").includes("Holosun"))
          ?.click();
      });
      await settle();
      await centerField("mounted");
      await shot(`66-mounted-list-changes-${suffix}`);

      // 014 FR-021a: Escape with changes asks before discarding them.
      await browser.execute(() =>
        document.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
        ),
      );
      await $('[role="alertdialog"]').waitForExist({ timeout: 5000 });
      await settle();
      await shot(`57-discard-changes-question-${suffix}`);
      await clickButton("Discard");
      await $('[role="dialog"]').waitForExist({ reverse: true });
      await settle();

      // Deleting a rifle that carries a suppressor and an optic.
      await openDeleteQuestion();
      await shot(`59-delete-with-mounted-${suffix}`);
      await clickButton("Cancel");
      await $('[role="alertdialog"]').waitForExist({ reverse: true });
      await back();
    });

    it("disposing of a firearm with mounted records", async () => {
      await openRecord("Aero Precision M4E1 carbine");
      await openDialog("Mark disposed");
      await choose("Dispose with it");
      await shot(`58-dispose-with-mounted-${suffix}`, { fullPage: true });
      await discardForm();
      await back();
    });

    it("the collection with its mount lines", async () => {
      const showRow = (name: string) =>
        browser.execute((wanted: string) => {
          [...document.querySelectorAll<HTMLElement>(".hd-row__name, .hd-tile__name")]
            .find((n) => n.textContent?.includes(wanted))
            ?.scrollIntoView({ block: "center" });
        }, name);
      await showRow("PredatAR lower");
      await shot(`60-collection-mount-lines-${suffix}`);

      await choose("Tiles");
      await $$(".hd-tile__name")[0].waitForExist();
      await showRow("PredatAR lower");
      await shot(`61-collection-tiles-mount-lines-${suffix}`);
      await choose("List");
    });

    it("the value summary and the export disclosure", async () => {
      await goTo("Insurance");
      await $$(".hd-policy")[0].waitForExist();
      await shot(`62-value-summary-${suffix}`);
      await goTo("Collection");

      await openDialog("Export");
      await shot(`63-export-accessories-disclosure-${suffix}`);

      // 037: the same dialog, exporting to a new HoploDex database.
      await clickEl('input[type="radio"][value="database"]');
      await fill("Name", "Relative's collection");
      await shot(`134-export-database-${suffix}`);
      await closeDialog();
    });

    it("insurance", async () => {
      await goTo("Insurance");
      await $$(".hd-policy")[0].waitForExist();
      await shot(`09-insurance-${suffix}`, { fullPage: true });

      // 026 FR-011: the blanket card's list of what is over the limit per record.
      const overLine = ".hd-policy__over button[aria-expanded]";
      await clickEl(overLine);
      await shot(`09d-insurance-over-limit-${suffix}`, { fullPage: true });
      await clickEl(overLine);

      // 024: the Insurance page with a search on, then with no match.
      await search("heritage");
      await $(".hd-results-note*=2 policies match").waitForExist();
      await shot(`09b-insurance-search-${suffix}`, { fullPage: true });
      await search("zzz");
      await $(".hd-results-note*=No policies match").waitForExist();
      await shot(`09c-insurance-search-none-${suffix}`);
      await search("");
      await $(".hd-results-note").waitForExist({ reverse: true });

      // 034: the Insurance page's Filter menu, and the policies it narrows.
      await openMenu('button[aria-haspopup="menu"][aria-label^="Filter"]');
      await shot(`132-insurance-documents-filter-menu-${suffix}`);
      await pressEscape();
      await filter("With documents");
      await shot(`133-insurance-documents-filtered-${suffix}`);
      await clickButton("Reset all");

      await clickEl("button.hd-policy__open=Collector Schedule");
      await $(".hd-backlink").waitForExist();
      // 019 FR-002, FR-013: its documents in the column beside the card.
      await $(".hd-record__side .hd-docs").waitForExist();
      await shot(`10-policy-${suffix}`, { fullPage: true });
      // 019 FR-006: the delete dialog says how many documents go with it.
      await clickEl('.hd-policy__actions button[aria-label="Delete Collector Schedule"]');
      await browser.waitUntil(
        () =>
          browser.execute(() =>
            [...document.querySelectorAll('[role="alertdialog"]')].some((dialog) =>
              dialog.textContent?.includes("deleted with it, and can't be recovered"),
            ),
          ),
        { timeout: 10000, timeoutMsg: "the policy's delete dialog never named its documents" },
      );
      await shot(`10a-policy-delete-${suffix}`);
      await closeDialog();
      await back();

      await openDialog("Add policy");
      await shot(`11-add-policy-${suffix}`, { fullPage: true });
      // 026 FR-013: the section the checkbox opens.
      await toggle("This policy has unscheduled coverage");
      await shot(`11a-add-policy-unscheduled-${suffix}`, { fullPage: true });
      // 029 FR-007: where it applies, and the locations it applies at.
      await choose("Only chosen locations");
      await shot(`11b-add-policy-where-${suffix}`, { fullPage: true });
      await closeDialog();
      await goTo("Collection");
    });

    // 029: the Locations page and what it opens.
    it("storage locations", async () => {
      await goTo("Locations");
      await $("table.hd-locations").waitForExist();
      await shot(`120-storage-locations-${suffix}`, { fullPage: true });

      await openDialog("Add storage location");
      await shot(`121-add-storage-location-${suffix}`);
      await closeDialog();

      await clickEl('button[aria-label="Delete Home"]');
      await $('[role="alertdialog"]').waitForExist();
      await settle();
      await shot(`122-delete-storage-location-${suffix}`);
      await pressEscape();
      await $('[role="alertdialog"]').waitForExist({ reverse: true });

      await goTo("Collection");
      const boxes = await $$('.hd-table .hd-col--select button[role="checkbox"]');
      await boxes[0].click();
      await clickButton("Move to location…");
      await $('[role="dialog"]').waitForExist();
      await settle();
      await shot(`123-move-to-location-${suffix}`);
      await closeDialog();

      // 035 FR-001 to FR-008: Edit… with fields checked and its count line,
      // then the bar's result and Undo.
      await clickButton("Edit…");
      await $('[role="dialog"]').waitForExist();
      await settle();
      await shot(`129-bulk-edit-${suffix}`);
      // Two checked fields near the top, so the shot shows them: a text field
      // and a list, with the line that counts what they change.
      await toggle("Change make");
      await fill("Make", "Colt");
      await toggle("Change type");
      await selectOption("Type", "Shotgun");
      await $('[role="dialog"] .hd-bulk-summary').waitForExist();
      await browser.waitUntil(async () =>
        (await $('[role="dialog"]').getText()).includes("of the 1 selected record"),
      );
      await settle();
      await shot(`130-bulk-edit-checked-${suffix}`);
      await clickButton("Apply to 1 firearm");
      await $('[role="dialog"]').waitForExist({ reverse: true });
      await settle();
      await shot(`131-bulk-edit-result-${suffix}`);
      await clickButton("Undo");
      await browser.waitUntil(async () =>
        (await $(".hd-selection-bar").getText()).includes("Undone."),
      );
    });

    // 009 contracts/ui.md §9: a policy renamed to another's name is refused at
    // the Name field, with the focus there.
    it("the policy form with a name that is already taken", async () => {
      await goTo("Insurance");
      await $$(".hd-policy")[0].waitForExist();
      const names = await browser.execute(() =>
        [...document.querySelectorAll(".hd-policy__name")].map((n) => n.textContent?.trim() ?? ""),
      );
      if (names.length < 2) throw new Error("the seeded collection has fewer than two policies");
      const [taken, renamed] = names;
      await browser.execute((wanted: string) => {
        const card = [...document.querySelectorAll("article.hd-policy")].find(
          (a) => a.querySelector(".hd-policy__name")?.textContent?.trim() === wanted,
        );
        [...(card?.querySelectorAll<HTMLButtonElement>("button") ?? [])]
          .find((b) => b.textContent?.trim() === "Edit")
          ?.click();
      }, renamed);
      await $('[role="dialog"]').waitForExist();
      await settle();
      await fill("Policy name", taken);
      await clickButton("Save changes");
      await $('[role="dialog"] .hd-field__error').waitForExist({
        timeout: 5000,
        timeoutMsg: "the Policy name field shows no error",
      });
      await shot(`97-policy-duplicate-name-${suffix}`, { fullPage: true });
      await discardForm();
      await goTo("Collection");
    });

    it("import and export", async () => {
      await openDialog("Import");
      await shot(`12-import-${suffix}`);
      // 015 contracts/ui.md §3: the blank spreadsheet's dialog, above the Import dialog.
      await clickButton("Get a blank spreadsheet…");
      await $("h2=Get a blank spreadsheet").waitForExist();
      await settle();
      await shot(`79-import-blank-spreadsheet-${suffix}`);
      // Escape closes the top dialog only; the Import dialog is beneath it.
      await browser.execute(() =>
        document.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
        ),
      );
      await $("h2=Get a blank spreadsheet").waitForExist({ reverse: true });
      await closeDialog();

      // 032 contracts/ui.md: importing from another database. The seeded
      // "Shared collection" holds the same records as this one, so each is
      // already here, but for a Marlin scheduled on a policy this database
      // lacks.
      await openDialog("Import");
      await clickEl('input[type="radio"][value="database"]');
      await $(".hd-restore-backups").waitForExist();
      await settle();
      await shot(`124-import-database-list-${suffix}`);
      answerPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
      await clickButton("Open");
      await $(".hd-checklist").waitForExist({ timeout: 20000 });
      await settle();
      await shot(`125-import-database-selection-${suffix}`, { fullPage: true });
      // A record already here, ticked: the question about what to do with it.
      await $$('.hd-checklist > li [role="checkbox"]')[0].click();
      await settle();
      await shot(`126-import-database-already-here-${suffix}`, { fullPage: true });
      // Untick it, then search: the list narrows to the Marlin, which is
      // scheduled on a policy this database doesn't have.
      await $$('.hd-checklist > li [role="checkbox"]')[0].click();
      await typeInto('[role="dialog"] input[type="search"]', "Marlin");
      await browser.waitUntil(
        () =>
          browser.execute(
            () =>
              document.querySelectorAll(".hd-checklist > li").length === 1 &&
              (document.querySelector(".hd-checklist > li")?.textContent ?? "").includes("Marlin"),
          ),
        { timeout: 10000, timeoutMsg: "the search never narrowed the list to the Marlin" },
      );
      await settle();
      await shot(`127-import-database-search-${suffix}`, { fullPage: true });
      // 032 US3: choosing it asks what to do about its policy.
      await $('.hd-checklist > li [role="checkbox"]').click();
      await clickEl('.hd-dialog__footer button[type="submit"]');
      await $(".hd-restore-question").waitForExist({ timeout: 10000 });
      await settle();
      await shot(`128-import-database-policies-${suffix}`, { fullPage: true });
      await clickButton("Back");
      await clickButton("Cancel");
      await $('[role="dialog"]').waitForExist({ reverse: true });

      await openDialog("Export");
      await shot(`13-export-${suffix}`);
      await closeDialog();
    });

    // #34, #35: the settings' backup fields disable with automatic backups,
    // and the passphrase choice waits for Save with its state line; 043: the
    // locking choices, which belong to this computer and save as chosen.
    it("database settings with backups off, Locking and Remember staged", async () => {
      await chooseMenuItem("button.hd-db-menu", "Database settings…");
      await $('[role="dialog"]').waitForExist();

      await toggle("Make automatic backups");
      await shot(`80-settings-backups-off-${suffix}`, { fullPage: true });
      await toggle("Make automatic backups");

      await browser.execute(() =>
        [...document.querySelectorAll('[role="dialog"] legend')]
          .find((l) => l.textContent?.trim() === "Locking")
          ?.scrollIntoView({ block: "center" }),
      );
      await shot(`81-settings-locking-${suffix}`, { fullPage: true });

      await toggle("Remember the passphrase on this computer");
      // The staged hint can sit below the dialog body's own scroll fold, so
      // bring it into view inside the body before the shot.
      await browser.execute(() => {
        const label = [...document.querySelectorAll('[role="dialog"] label')].find(
          (l) => l.textContent?.trim() === "Remember the passphrase on this computer",
        ) as HTMLLabelElement | undefined;
        document.getElementById(`${label?.htmlFor}-hint`)?.scrollIntoView({ block: "center" });
      });
      await shot(`82-settings-remember-staged-${suffix}`, { fullPage: true });
      await toggle("Remember the passphrase on this computer");

      // 023 FR-013: the Reviews section's two periods, below the fold.
      await browser.execute(() =>
        [...document.querySelectorAll('[role="dialog"] legend')]
          .find((l) => l.textContent?.trim() === "Reviews")
          ?.scrollIntoView({ block: "start" }),
      );
      await shot(`115-settings-reviews-${suffix}`, { fullPage: true });

      await closeDialog();
    });

    it("database settings, passphrase change and restore", async () => {
      await chooseMenuItem("button.hd-db-menu", "Database settings…");
      await $('[role="dialog"]').waitForExist();
      await shot(`19-database-settings-${suffix}`, { fullPage: true });
      // The seeded backups are at a custom location, so going back to the
      // default asks what to do with them (003 FR-026). Canceled: nothing is
      // saved.
      await clickButton("Use the default");
      await clickButton("Save");
      await $("h2=Backups at the old location").waitForExist();
      await shot(`27-backup-location-change-${suffix}`);
      await clickButton("Cancel");
      await $("h2=Backups at the old location").waitForExist({ reverse: true });
      await closeDialog();

      await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
      await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
      await shot(`21-restore-backup-${suffix}`, { fullPage: true });
      await closeDialog();

      // 031: restoring records from a backup, from the Database menu: the
      // chooser, then what was deleted since the newest backup.
      await chooseMenuItem("button.hd-db-menu", "Restore records from a backup…");
      await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
      await shot(`120-restore-records-chooser-${suffix}`, { fullPage: true });
      answerPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
      await clickEl('[role="dialog"] button[type="submit"]');
      await $(".hd-restore-compare__head").waitForExist({ timeout: 20000 });
      await shot(`121-restore-records-deleted-${suffix}`, { fullPage: true });
      await closeDialog();

      await chooseMenuItem("button.hd-db-menu", "About databases and security");
      await $('[role="dialog"] .hd-db-guide').waitForExist();
      await shot(`23-database-guide-${suffix}`);
      // How this computer locks, beside the defaults.
      await browser.execute(() =>
        document.querySelector(".hd-db-guide__settings")?.scrollIntoView({ block: "center" }),
      );
      await shot(`26-database-guide-settings-${suffix}`);
      await closeDialog();
    });

    // 007 contracts/ui-document-preview.md §10: the
    // Glock's document list, and the viewer on each kind of document.
    it("restoring a changed record's notes from a backup (031)", async () => {
      // The record's notes are overwritten, so the newest backup differs: the
      // comparison, then the restore itself, which puts the notes back as they
      // were so the rest of the walk is unchanged.
      await openRecord(RECORD);
      await openDialog("Edit");
      await fill("Notes", "Swapped the grips for the walnut set.");
      await clickButton("Save changes");
      await $('[role="dialog"]').waitForExist({ reverse: true });
      await clickButton("Restore from backup…");
      await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
      await settle();
      answerPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
      await clickEl('[role="dialog"] button[type="submit"]');
      await $(".hd-restore-table").waitForExist({ timeout: 20000 });
      await clickEl('.hd-restore-table [role="checkbox"]');
      await settle();
      await shot(`122-restore-records-compare-${suffix}`, { fullPage: true });
      await resizeWindow(800, SCREENSHOT_WINDOW.height);
      await shot(`124-restore-records-compare-minimum-width-${suffix}`, { fullPage: true });
      await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);
      await clickButton("Restore");
      await $('[role="alertdialog"]').waitForExist();
      await shot(`123-restore-records-confirm-${suffix}`, { fullPage: true });
      await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
      await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });
      await back();
    });

    it("the document list and the viewer", async () => {
      await recordPdfReady();
      await openRecord(RECORD);
      // The whole record: all eight rows of the list, down to the pre-007 JPEG.
      await shot(`67-document-list-${suffix}`, { fullPage: true });

      // 017 contracts/ui-document-opening.md §3: a row's "More actions" menu, open.
      const rowMenu = 'button[aria-label="More actions for Purchase receipt.pdf"]';
      await browser.execute((selector: string) => {
        document.querySelector(selector)?.scrollIntoView({ block: "center" });
      }, rowMenu);
      await openMenu(rowMenu);
      await settle();
      await shot(`104-document-row-menu-${suffix}`);
      await pressEscape();
      await $('[role="menu"]').waitForExist({ reverse: true });

      const ready = await pdfReadyCount();
      await openDocument("Purchase receipt.pdf");
      await browser.waitUntil(async () => (await pdfReadyCount()) > ready, {
        timeout: 15000,
        timeoutMsg: "the PDF never became ready",
      });
      await shotDisplay(`68-viewer-pdf-${suffix}`);
      await closeViewer();

      // The TIFF screen shows a scan that looks like one (US Letter, 200 DPI,
      // three pages), on the suppressor's record; the Glock's own TIFF is a
      // tiny test image the viewer has to zoom a long way.
      await back();
      await openRecord("Dead Air Sandman-K");
      await openDocument("Bill of sale (scan).tif");
      await $(`${VIEWER} img[alt="Bill of sale (scan).tif, page 1 of 3"]`).waitForExist({
        timeout: 10000,
      });
      await shot(`69-viewer-tiff-${suffix}`);
      await closeViewer();
      await back();
      await openRecord(RECORD);

      await openDocument("owners-manual-notes.txt");
      await $(`${VIEWER} pre.hd-preview__text`).waitForExist({ timeout: 10000 });
      await shot(`70-viewer-text-${suffix}`);
      await closeViewer();

      await openDocument("Bill of sale.docx");
      await waitForViewerStatus("Bill of sale.docx can't be previewed here.");
      await shot(`71-viewer-cant-preview-${suffix}`);
      await closeViewer();

      await back();
    });

    it("pending changes after a lock", async () => {
      // A lock with an edit under way keeps it, and the next open asks.
      await goTo("Collection");
      await openRecord(RECORD);
      await openDialog("Edit");
      await fill("Notes", "Swapped the grips for the walnut set.");
      // The form stages its draft 250 ms after the last edit, or at once when
      // the window loses focus (usePendingDraft.ts), a timer the busy count
      // doesn't see. Send that blur, so the staging call is in flight for
      // settle() to wait on.
      await browser.execute(() => window.dispatchEvent(new Event("blur")));
      await settle();
      await browser.execute(() =>
        (document.activeElement ?? document.body).dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "l",
            ctrlKey: true,
            bubbles: true,
            cancelable: true,
          }),
        ),
      );
      await waitForChooser();
      await submitPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
      await $("button=Resume editing").waitForExist({ timeout: 10000 });
      await shot(`22-pending-changes-${suffix}`);
      await clickButton("Discard changes");
      await $('[role="alertdialog"]').waitForExist();
      await clickButton("Discard changes");
      await $('nav[aria-label="Sections"]').waitForExist({ timeout: 10000 });
      await settle();
    });

    it("closing with a backup", async () => {
      // The seeded collection was backed up today, so a real close makes no
      // backup: the closing screen is shown with the events a long one sends.
      // The page ends only the session an event names (008 research.md §3).
      const sessionId = await browser.execute(async () => {
        const internals = (
          window as unknown as {
            __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
          }
        ).__TAURI_INTERNALS__;
        return ((await internals.invoke("get_database_status", {})) as { sessionId: number })
          .sessionId;
      });
      await emitFromBackend("session:closing", { reason: "closed", sessionId });
      // #417: the rewrite after a delete, which comes before the backup.
      await emitFromBackend("rebuild:progress", {
        phase: "copying",
        processed: 848_000_000,
        total: 1_280_000_000,
      });
      await $('[role="progressbar"]').waitForExist();
      await shot(`18-closing-rewrite-${suffix}`);
      await emitFromBackend("rebuild:progress", { phase: "checking", processed: 0, total: 0 });
      await shot(`18-closing-checking-${suffix}`);
      await emitFromBackend("backup:progress", {
        processed: 96_000_000,
        total: 212_000_000,
        showNow: true,
      });
      await $("button=Skip this backup").waitForExist();
      await shot(`18-closing-backup-${suffix}`);
      // Then a real close, and back to the collection for the next walk.
      void invokeCommand("close_database", { reason: "closed" });
      await waitForChooser();
      await unlock(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    });
  });
}

// The import report is shot once: importing the sample again would only find
// its rows already there. Both themes, with the report left open.
describe("Screenshots: the import report", () => {
  it("shows the derived calibers and matched spellings", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    // The seed keeps its import samples beside the config directory.
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await clickButton("Import");
    await chooseImportFiles(path.join(samples, "import-cartridges.csv"));
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    for (const title of [
      "Calibers filled in from the cartridge",
      "Spellings matched to existing values",
    ]) {
      await browser.execute((wanted: string) => {
        const trigger = [...document.querySelectorAll<HTMLElement>(".hd-disclosure__trigger")].find(
          (t) => t.textContent?.includes(wanted),
        );
        if (trigger?.getAttribute("aria-expanded") === "false") trigger.click();
      }, title);
    }
    await settle();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`34-import-report-${theme.toLowerCase()}`, { fullPage: true });
    }
    await closeDialog();
    await chooseTheme("Light");
  });
});

// specs/006-accessory-links: the import report with the four mount warnings,
// in both themes, with the report left open.
describe("Screenshots: the import report with mount warnings", () => {
  it("lists the mount warnings and the table of each row", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await clickButton("Import");
    await chooseImportFiles(path.join(samples, "import-accessory-mount-warnings.csv"));
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    await browser.execute(() => {
      for (const trigger of document.querySelectorAll<HTMLElement>(".hd-disclosure__trigger")) {
        if (trigger.getAttribute("aria-expanded") === "false") trigger.click();
      }
    });
    await settle();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`64-import-report-mount-warnings-${theme.toLowerCase()}`);
    }
    await closeDialog();
    await chooseTheme("Light");
  });
});

// specs/038-import-links: rows linked by a label, and the three label
// warnings, in a report long enough to scroll.
describe("Screenshots: the import report with label warnings", () => {
  it("keeps the counts readable above the warnings", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await clickButton("Import");
    await chooseImportFiles(
      path.join(samples, "import-label-firearms.csv"),
      path.join(samples, "import-label-accessories.csv"),
    );
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    await settle();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`134-import-report-labels-${theme.toLowerCase()}`);
      await shot(`135-import-report-labels-whole-${theme.toLowerCase()}`, { fullPage: true });
    }
    await closeDialog();
    await chooseTheme("Light");
  });
});

// specs/018-import-dates-and-sheets: the import report naming a sheet it
// skipped and a row whose written date could be read two ways, in both
// themes, with the report left open.
describe("Screenshots: the import report with a skipped sheet and an ambiguous date", () => {
  it("names the skipped sheet above the rows that failed", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await clickButton("Import");
    await chooseImportFiles(path.join(samples, "import-dates-and-sheets.xlsx"));
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    await settle();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`106-import-report-skipped-sheet-${theme.toLowerCase()}`);
    }
    await closeDialog();
    await chooseTheme("Light");
  });
});

// Issue #56: replacing a record with a row that marks it disposed asks which
// of the records mounted on it go with it. The seeded "Stripped lower"
// carries an upper (with a scope that carries a red dot, and a light). The
// confirmation is shot with the upper chosen to go, then canceled, so the
// seed is left as it was.
describe("Screenshots: replacing a record with a disposed row", () => {
  it("asks about each record mounted on it", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await clickButton("Import");
    await chooseImportFiles(path.join(samples, "import-dispose-receiver.csv"));
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    await choose("Replace existing");
    await clickButton("Apply decisions");
    await $('[role="alertdialog"]').waitForExist();
    await choose("Dispose with it");
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`65-import-replace-disposed-${theme.toLowerCase()}`);
    }
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
    await closeDialog();
    await chooseTheme("Light");
  });
});

// 008 contracts/ui.md §5. These need states the seeded
// collection doesn't start in, so they come after the main walk and before the
// last block, which relaunches the app on whichever seed is there.

const SHARED = "Shared collection";
const PENDING_TITLE = "Unsaved changes to Beretta 92FS — edit";

/** The time limit of a test that reseeds: the seed alone has taken 110 s on a
 * slow CI runner. */
const SEED_TIMEOUT = 240000;

/** Replaces the sandbox's databases with a new seed (the pending changes of
 * "Shared collection" kept by `pendingFrom` when given, else by this build)
 * and starts the app on them. The seed won't write into a folder that
 * exists, so the app is stopped and the old one removed first. */
async function reseed(pendingFrom?: string) {
  await killApp();
  fs.rmSync(path.join(sandboxPath()!, "seed"), { recursive: true, force: true });
  seedCollection({ pendingFrom });
  await relaunchApp();
}

/** Opens "Shared collection", taking it over from "Workshop PC" when asked,
 * and waits for the pending changes dialog. */
async function openSharedToPending() {
  await waitForChooser();
  if ((await selectedChooserRow()) !== SHARED) await selectChooserRow(SHARED);
  await submitPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
  const takeOver = await $("button=Take over…");
  if (await takeOver.waitForExist({ timeout: 2000 }).catch(() => false)) {
    await confirmTakeOver(SHARED, process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
  }
  await browser.waitUntil(
    () =>
      browser.execute(
        (title: string) =>
          [...document.querySelectorAll('[role="dialog"] .hd-dialog__title')].some(
            (t) => t.textContent?.trim() === title,
          ),
        PENDING_TITLE,
      ),
    { timeout: 10000, timeoutMsg: `no dialog "${PENDING_TITLE}"` },
  );
  await settle();
}

describe("Screenshots: pending changes kept by another version", () => {
  it("offers to close the database, with no Resume editing", async function () {
    // Reseeding takes about a minute on a CI runner (the seed's linked
    // collection runs real key derivations), so the shared 60 s isn't enough.
    this.timeout(SEED_TIMEOUT);
    await reseed("1.2.0");
    await openSharedToPending();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`73-pending-other-version-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
  });
});

describe("Screenshots: pending changes whose form couldn't be opened", () => {
  it("keeps the dialog and says so", async function () {
    // Reseeding takes about a minute on a CI runner (the seed's linked
    // collection runs real key derivations), so the shared 60 s isn't enough.
    this.timeout(SEED_TIMEOUT);
    await reseed();
    await openSharedToPending();
    // The record loads when Resume editing is pressed; make that fail once the
    // way a backend failure would, so the dialog comes back with its error.
    // (The web view's `invoke` can't be replaced, but the request it sends is
    // a `fetch`, which can: answer get_firearm with an error, as the IPC does.)
    await browser.execute(() => {
      const send = window.fetch;
      window.fetch = (input, init) =>
        String(input).endsWith("/get_firearm")
          ? Promise.resolve(
              new Response(JSON.stringify({ code: "INTERNAL_ERROR", message: "Failed." }), {
                headers: { "Tauri-Response": "error", "Content-Type": "application/json" },
              }),
            )
          : send.call(window, input, init);
      (window as unknown as { __hdSendFetch: typeof send }).__hdSendFetch = send;
    });
    await clickButton("Resume editing");
    await $('[role="dialog"] .hd-field__error[role="alert"]').waitForExist({
      timeout: 10000,
      timeoutMsg: "the resume never failed",
    });
    await $("button=Resume editing").waitForExist();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`74-pending-resume-failed-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
    await browser.execute(() => {
      const page = window as unknown as { __hdSendFetch?: typeof window.fetch };
      if (page.__hdSendFetch) window.fetch = page.__hdSendFetch;
    });
    // Leave the pending changes: discard them, to reach the collection.
    await clickButton("Discard changes");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard changes");
    await $('nav[aria-label="Sections"]').waitForExist({ timeout: 10000 });
    await settle();
  });
});

// 014 FR-020: the seeded pending edit's Mounted list was kept while the
// collection was otherwise; resumed, it names the optic it adds, and where
// the optic moves from, as they are now.
describe("Screenshots: resumed pending changes with a Mounted list", () => {
  it("names what it adds as it is now", async function () {
    // Reseeding takes about a minute on a CI runner (the seed's linked
    // collection runs real key derivations), so the shared 60 s isn't enough.
    this.timeout(SEED_TIMEOUT);
    await reseed();
    await openSharedToPending();
    await clickButton("Resume editing");
    await $('[role="dialog"] [data-field="mounted"]').waitForExist({ timeout: 10000 });
    await centerField("mounted");
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`74b-resumed-mounted-list-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
    await discardForm();
    await settle();
  });
});

// 008 FR-006 to FR-008: the import dialog while a large file is read, and after a
// file is refused. The sandbox's open collection serves for both.
describe("Screenshots: the import dialog's reading phase", () => {
  it("reading a large file, with Stop reading", async () => {
    // Reading a file of real size takes a few seconds, too short to shoot
    // twice, and it keeps the app busy so that a shot would wait for it to
    // end. So the page is told what the backend would say: the import
    // request is held, the backend's progress events are sent, and Stop
    // reading ends the held request the way `cancel_import` does
    // (OPERATION_STOPPED). The request is a `fetch` the page can replace; its
    // `invoke` can't be (export-import.e2e.ts reads a real 180 MB file).
    await goTo("Collection");
    await chooseTheme("Light");
    await openDialog("Import");
    await chooseImportFiles("/home/user/Documents/large-inventory.csv");
    await browser.execute(() => {
      const send = window.fetch;
      let release: ((response: Response) => void) | undefined;
      const answer = (code: string, message: string, ok: boolean) =>
        new Response(JSON.stringify(ok ? null : { code, message }), {
          headers: {
            "Tauri-Response": ok ? "ok" : "error",
            "Content-Type": "application/json",
          },
        });
      window.fetch = (input, init) => {
        const url = String(input);
        if (url.endsWith("/import_collection")) {
          return new Promise<Response>((resolve) => {
            release = resolve;
          });
        }
        if (url.endsWith("/cancel_import")) {
          release?.(answer("OPERATION_STOPPED", "The import was canceled.", false));
          return Promise.resolve(answer("", "", true));
        }
        return send.call(window, input, init);
      };
      (window as unknown as { __hdSendFetch: typeof send }).__hdSendFetch = send;
    });
    await clickButton("Import", { settles: false });
    await $("button=Stop reading").waitForExist();
    // The held request counts as work: report the app idle for the shots.
    await browser.execute(() => {
      Object.defineProperty(window, "__hoplodexBusy", {
        configurable: true,
        get: () => 0,
        set: () => undefined,
      });
    });
    await emitFromBackend("import_collection:progress", {
      phase: "reading",
      file: "large-inventory.csv",
      processed: 94_000_000,
      total: 180_000_000,
    });
    await browser.waitUntil(
      async () => (await $(".hd-progress__label").getText()).includes("large-inventory.csv… 52%"),
      { timeoutMsg: "the reading's percentage never showed" },
    );
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`75-import-reading-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
    await clickButton("Stop reading", { settles: false });
    await $('[role="dialog"] [role="alert"]').waitForExist({ timeout: 5000 });
    await browser.execute(() => {
      delete (window as unknown as { __hoplodexBusy?: number }).__hoplodexBusy;
      const page = window as unknown as { __hdSendFetch?: typeof window.fetch };
      if (page.__hdSendFetch) window.fetch = page.__hdSendFetch;
    });
    await settle();
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("after a refused file", async () => {
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await openDialog("Import");
    await chooseImportFiles(path.join(samples, "import-refused-too-many-sheets.xlsx"));
    await clickButton("Import");
    await $('[role="dialog"] [role="alert"]').waitForExist({
      timeout: 15000,
      timeoutMsg: "the refusal never appeared",
    });
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`76-import-refused-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
    await closeDialog();
  });
});

// 008 research.md §10: a long text area counts from 90% of its maximum and shows
// the error past it.
describe("Screenshots: a note near and over its maximum", () => {
  it("shows the counter, then the error", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    await openDialog("Add firearm");
    await fill("Notes", "n".repeat(3700));
    await $('[id$="-count"]').waitForExist();
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`77-note-counter-${theme.toLowerCase()}`, { fullPage: true });
    }
    await fill("Notes", "n".repeat(4100));
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`78-note-over-maximum-${theme.toLowerCase()}`, { fullPage: true });
    }
    await chooseTheme("Light");
    await closeDialog();
  });
});

// 009 contracts/ui.md §10: the upgrade's screens, from copies of the stored
// 0.1.0 database (009 research.md §12) on the sandbox's recent list. The app is
// relaunched with HOPLODEX_E2E_UPGRADE_PHASE_SECONDS set (the harness's
// `upgradePhaseSeconds`, set here rather than through applySessionSettings,
// which would also clear the seed's passphrase), so each phase of an upgrade
// stays up long enough to shoot in both themes (009 research.md §14). The
// PDF block after this one relaunches the app without it.
describe("Screenshots: upgrading a database from an earlier version", () => {
  const FIXTURE_PASSPHRASE = "release fixture 0.1.0";
  const PHASE_SECONDS = 15;
  const OLDER = "Older collection";
  const STRANDED = "Older no backups";
  const identifier = (
    JSON.parse(fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8")) as {
      identifier: string;
    }
  ).identifier;

  /** Whether the open dialog or alert dialog's text includes `text`. */
  const dialogHas = (text: string) =>
    browser.execute(
      (wanted: string) =>
        [...document.querySelectorAll('[role="dialog"], [role="alertdialog"]')].some((d) =>
          (d.textContent ?? "").replace(/\s+/g, " ").includes(wanted),
        ),
      text,
    );

  async function waitForDialogText(text: string, timeout = 15000) {
    await browser.waitUntil(() => dialogHas(text), {
      timeout,
      timeoutMsg: `no dialog says "${text}"`,
    });
  }

  /** Shoots the screen in both themes, ending in light. */
  async function shotBothThemes(name: string, options: { fullPage?: boolean } = {}) {
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`${name}-${theme.toLowerCase()}`, options);
    }
    await chooseTheme("Light");
  }

  /** While the upgrade call is held open the app counts as busy, and a shot
   * waits for it to end: report it idle for the shots, as the import's
   * reading phase does. */
  async function reportIdle() {
    await browser.execute(() => {
      Object.defineProperty(window, "__hoplodexBusy", {
        configurable: true,
        get: () => 0,
        set: () => undefined,
      });
    });
  }

  async function reportBusyAgain() {
    await browser.execute(() => {
      delete (window as unknown as { __hoplodexBusy?: number }).__hoplodexBusy;
    });
  }

  /** Selects `name` in the chooser and opens it with the fixture's
   * passphrase, to the upgrade question. */
  async function openToQuestion(name: string) {
    await waitForChooser();
    if ((await selectedChooserRow()) !== name) await selectChooserRow(name);
    await submitPassphrase(FIXTURE_PASSPHRASE);
    await $('[role="alertdialog"]').waitForExist({ timeout: 10000 });
    await settle();
  }

  before(async () => {
    process.env.HOPLODEX_E2E_UPGRADE_PHASE_SECONDS = String(PHASE_SECONDS);
    const documents = scratchDocuments();
    const older = copyReleaseFixture(path.join(documents, "Older"), OLDER);
    // Where the second copy's "HoploDex backups" folder would be there is a
    // file, so its backup location can't be used: the "missing" reason.
    const stranded = copyReleaseFixture(path.join(documents, "Stranded"), STRANDED);
    fs.writeFileSync(path.join(documents, "Stranded", "HoploDex backups"), "not a folder");

    // The app reads machine.json when it starts: end it, put the two copies
    // on the recent list (the native file picker that would can't be driven),
    // and start it again with the phase hold.
    await killApp();
    const file = path.join(process.env.HOPLODEX_E2E_CONFIG_HOME!, identifier, "machine.json");
    const machine = JSON.parse(fs.readFileSync(file, "utf8")) as { recentDatabases?: unknown[] };
    machine.recentDatabases = [
      { path: older.path, name: OLDER },
      { path: stranded.path, name: STRANDED },
    ]
      .map((entry) => ({
        ...entry,
        lastOpenedAt: new Date().toISOString(),
        databaseId: null,
        backupFolder: null,
        passphraseSaved: false,
        leftModifiedAt: null,
        located: false,
      }))
      .concat((machine.recentDatabases ?? []) as never[]);
    fs.writeFileSync(file, JSON.stringify(machine, null, 2));
    await relaunchApp();
    await waitForChooser();
    await chooseTheme("Light");
  });

  after(async () => {
    delete process.env.HOPLODEX_E2E_UPGRADE_PHASE_SECONDS;
    await reportBusyAgain();
  });

  // 009 contracts/ui.md §1 and §3: the question, and the refusal when the
  // backup location can't be used.
  it("asks before upgrading, and offers another folder for the backup", async () => {
    await openToQuestion(OLDER);
    await waitForDialogText(`Upgrade “${OLDER}” for HoploDex`);
    await shotBothThemes("91-upgrade-question");
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
    await waitForChooser();

    await openToQuestion(STRANDED);
    await clickButton("Upgrade", { settles: false });
    await $('[role="dialog"]').waitForExist({ timeout: 10000 });
    await waitForDialogText("Save the backup somewhere else?");
    await settle();
    await shotBothThemes("94-upgrade-backup-elsewhere");
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await waitForChooser();
  });

  // 009 contracts/ui.md §2: each phase of the progress dialog, then the
  // upgraded note (009 contracts/ui.md §5).
  it("shows the progress dialog in each phase, then the upgraded note", async () => {
    await openToQuestion(OLDER);
    await reportIdle();
    await clickButton("Upgrade", { settles: false });
    await waitForDialogText(`Saving a backup of “${OLDER}”…`);
    await shotBothThemes("92-upgrade-progress-backing-up");

    // The backup's hold ends before this phase begins (#417: an older database
    // is rewritten before its steps).
    await waitForDialogText(
      `Rewriting “${OLDER}” so that deleting is fast. This can't be stopped once it has started.`,
      PHASE_SECONDS * 1000 + 15000,
    );
    await shotBothThemes("92-upgrade-progress-rewriting");
    await waitForDialogText(
      `Upgrading “${OLDER}”. This can't be stopped once it has started.`,
      PHASE_SECONDS * 1000 + 15000,
    );
    await shotBothThemes("93-upgrade-progress-upgrading");

    // The copy was locked mid-edit by the earlier version: that change
    // survived the upgrade and is offered before the collection (003 FR-039).
    await waitForDialogText("Unsaved changes to Range Rider (add)", PHASE_SECONDS * 1000 + 15000);
    await reportBusyAgain();
    await settle();
    await clickButton("Discard changes");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard changes");
    await waitForCollection();

    await browser.waitUntil(
      () =>
        browser.execute(() =>
          [...document.querySelectorAll(".hd-db-note")].some((n) =>
            (n.textContent ?? "").includes("was upgraded for HoploDex"),
          ),
        ),
      { timeout: 5000, timeoutMsg: "the upgraded note never showed" },
    );
    await shotBothThemes("95-upgraded-note");
  });

  // 009 contracts/ui.md §6.
  it("confirms restoring the backup made before the upgrade, naming the upgrade", async () => {
    await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
    await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
    await settle();
    answerPassphrase(FIXTURE_PASSPHRASE);
    await clickEl('[role="dialog"] button[type="submit"]');
    await $('[role="alertdialog"]').waitForExist({ timeout: 10000 });
    await waitForDialogText("is upgraded for HoploDex");
    await shotBothThemes("96-restore-upgrade-confirmation");
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
    await closeDialog();
    // Back to the chooser, as the walk's other blocks leave it.
    await switchDatabase();
  });
});

// 010 contracts/ui.md §5: About HoploDex, from the chooser and (at the narrow
// width) from the database menu, in both themes. The chooser's shots come
// first, with nothing open.
describe("Screenshots: About HoploDex", () => {
  const FILTER = "Find a component";

  /** Shoots the screen in both themes, ending in light. */
  async function shotBothThemes(name: string) {
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`${name}-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
  }

  /** Opens or closes the disclosure titled `title` in the open dialog. */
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

  /** The database menu open, in both themes, for the before/after pair. */
  async function shotOpenDatabaseMenu() {
    await openMenu("button.hd-db-menu");
    await settle();
    await shotBothThemes("103-database-menu");
    await pressEscape();
    await $('[role="menu"]').waitForExist({ reverse: true });
  }

  // 013 contracts/ui.md: the notice on the chooser, and About's section off, on
  // and detailed.
  it("the troubleshooting log: the notice and About's section", async () => {
    delete process.env.HOPLODEX_LOG;
    await relaunchApp();
    await waitForChooser();
    await chooseTheme("Light");
    await settleChooserPlate();
    if (logOnByDefault()) {
      await $(".hd-chooser__notice").waitForExist();
      await shotBothThemes("95-log-notice");
    }

    await clickButton("About HoploDex");
    if (!logOnByDefault()) await clickButton("Turn on");
    await $(".hd-about__log-path").waitForExist();
    await settle();
    await shotBothThemes("96-about-log-on");

    await clickButton("Detailed until you quit");
    await settle();
    await shotBothThemes("96-about-log-detailed");

    await clickButton("Turn off");
    await settle();
    await shotBothThemes("96-about-log-off");
    await closeDialog();

    process.env.HOPLODEX_LOG = "off";
    await relaunchApp();
    await waitForChooser();
  });

  // 043 FR-013: the notice that locking moved, which only a computer whose
  // settings file an earlier version wrote gets. A new sandbox's file is made
  // with the notice already shown, so this starts it from one without.
  it("the notice that locking is now a setting of this computer", async () => {
    await killApp();
    const { identifier } = JSON.parse(
      fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8"),
    ) as { identifier: string };
    const file = path.join(process.env.HOPLODEX_E2E_CONFIG_HOME!, identifier, "machine.json");
    const machine = JSON.parse(fs.readFileSync(file, "utf8")) as Record<string, unknown>;
    delete machine.lock;
    delete machine.lockNoticeShown;
    fs.writeFileSync(file, JSON.stringify(machine, null, 2));
    await relaunchApp();
    await waitForChooser();
    await chooseTheme("Light");
    await settleChooserPlate();
    await $(".hd-chooser__notice").waitForExist();
    await shotBothThemes("144-lock-moved-notice");
  });

  it("the chooser's About, its license, a component and no match", async () => {
    await waitForChooser();
    await chooseTheme("Light");
    await settleChooserPlate();
    await clickButton("About HoploDex");
    await $('[role="dialog"] .hd-about__list').waitForExist({ timeout: 10000 });
    await settle();
    await shotBothThemes("98-about-chooser");

    await toggleDisclosure("GNU General Public License, version 3");
    await $('[role="region"][aria-label="GNU General Public License text"]').waitForExist();
    await shotBothThemes("99-about-license");
    await toggleDisclosure("GNU General Public License, version 3");

    await fill(FILTER, "sqlcipher");
    await toggleDisclosure("SQLCipher");
    await $('[role="region"][aria-label="SQLCipher license text"]').waitForExist();
    // The opened row sits below the dialog's fold: bring it to the top.
    await browser.execute(() => {
      document
        .querySelector('[role="region"][aria-label="SQLCipher license text"]')
        ?.closest(".hd-disclosure")
        ?.scrollIntoView({ block: "start" });
    });
    await settle();
    await shotBothThemes("100-about-component");

    await fill(FILTER, "zzzz");
    await shotBothThemes("101-about-no-match");
    await closeDialog();
  });

  it("at the narrow width, from the database menu", async () => {
    await selectChooserRow("Main collection");
    await unlock(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    await shotOpenDatabaseMenu();
    await chooseMenuItem("button.hd-db-menu", "About HoploDex");
    await $('[role="dialog"] .hd-about__list').waitForExist({ timeout: 10000 });
    await settle();
    // The app's narrow breakpoint (900px) and the window's minimum width.
    await resizeWindow(800, SCREENSHOT_WINDOW.height);
    await shotBothThemes("102-about-narrow");
    await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);
    await closeDialog();
    // Back to the chooser, as the walk's other blocks leave it.
    await switchDatabase();
  });
});

// 007 FR-003a: a computer whose PDF viewer can't be
// used safely. HOPLODEX_E2E_PDF_PREVIEW=off is an E2E-only switch the app reads
// when it starts, so this one relaunches it (last in the walk: nothing after it
// wants the default back, and it is put back anyway).
describe("Screenshots: PDFs can't be previewed on this computer", () => {
  after(async () => {
    delete process.env.HOPLODEX_E2E_PDF_PREVIEW;
  });

  it("says so in the viewer", async () => {
    process.env.HOPLODEX_E2E_PDF_PREVIEW = "off";
    await relaunchApp();
    await waitForChooser();
    const select = await $('button.hd-db-row__select[aria-label^="Main collection, "]');
    if (await select.isExisting()) await select.click();
    await unlock(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    await goTo("Collection");
    await openRecord(RECORD);
    await openDocument("Purchase receipt.pdf");
    await waitForViewerStatus("PDFs can't be previewed on this computer.");
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`72-viewer-pdf-unavailable-${theme.toLowerCase()}`);
    }
    await closeViewer();
    await chooseTheme("Light");
  });
});

// specs/016-policy-import-export: the import report for the policy samples,
// with a policy row matching the seeded "Collector Schedule" (two choices), a
// failed policy row and the firearm row that named it. Last in the walk,
// since the import adds two policies and a firearm to the seeded collection.
describe("Screenshots: the import report with policy rows", () => {
  it("shows a policy conflict and a failed policy row", async () => {
    await goTo("Collection");
    await chooseTheme("Light");
    const samples = path.join(
      path.dirname(process.env.HOPLODEX_E2E_CONFIG_HOME!),
      "import-samples",
    );
    await clickButton("Import");
    await chooseImportFiles(
      path.join(samples, "import-policies.csv"),
      path.join(samples, "import-policies-firearms.csv"),
    );
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`105-import-report-policies-${theme.toLowerCase()}`, { fullPage: true });
    }
    await closeDialog();
    await chooseTheme("Light");
  });
});

// 040: a database that hasn't said how it stores photos. The seeded ones have,
// so it needs a new one: Database settings with nothing chosen, and the
// question the first dropped photo asks. Canceled, so nothing is added.
describe("Screenshots: how photos are stored", () => {
  it("Database settings unanswered, and the question before the first photo", async () => {
    await switchDatabase();
    await createDatabase({ name: "New collection" });
    await addFirearm({
      make: "Ruger",
      model: "10/22",
      caliber: ".22 LR",
      type: "Rifle",
      serial: "NEW-1",
    });
    const photo = path.join(scratchDocuments(), "first-photo.jpg");
    fs.copyFileSync(
      path.join(repoRoot, "src-tauri", "examples", "seed-photos", "glock-19-gen3.jpg"),
      photo,
    );
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      const suffix = theme.toLowerCase();
      await chooseMenuItem("button.hd-db-menu", "Database settings…");
      await $('[role="dialog"]').waitForExist();
      await shot(`142-settings-photos-unanswered-${suffix}`, { fullPage: true });
      await closeDialog();
      await dropFiles([photo]);
      await $('[role="dialog"]').waitForExist();
      await shot(`143-photo-storage-question-${suffix}`);
      await closeDialog();
    }
    await chooseTheme("Light");
  });
});

// 042: the seeded "Linked collection" has a report of a new copy waiting, one
// conflict among the changes and a copy put back as it was. The strip shows
// each state in turn as the person answers, then settles; Linked copies lists
// the copies and the problem; Make a linked copy; the five steps of Compare
// with another copy; What changed; Move this copy here.
describe("Screenshots: linked copies (042)", () => {
  const strip = ".hd-link-strip";

  async function shotBothThemes(name: string, options: { fullPage?: boolean } = {}) {
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`${name}-${theme.toLowerCase()}`, options);
    }
    await chooseTheme("Light");
  }

  it("the report, the conflict, the settle and the list of copies", async () => {
    if (await $("button.hd-db-menu").isExisting()) await switchDatabase();
    await waitForChooser();
    await selectChooserRow("Linked collection");
    await unlock(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    await $(strip).$("button=Review…").waitForExist({ timeout: 20000 });
    for (const theme of ["Light", "Dark"] as const) {
      await chooseTheme(theme);
      await shot(`144-linked-report-waiting-${theme.toLowerCase()}`);
    }
    await chooseTheme("Light");
    await clickButton("Review…");
    await $('[role="dialog"]').waitForExist();
    await settle();
    await shotBothThemes("145-linked-reports");
    await clickButton("Accept");
    await settle();
    await closeDialog();

    await $(strip).$("button=Settle…").waitForExist({ timeout: 20000 });
    await shotBothThemes("146-linked-conflict-waiting");
    await clickButton("Settle…");
    await $('[role="dialog"]').waitForExist();
    await settle();
    await shotBothThemes("147-linked-settle-conflicts");
    await $("button*=Show ").click();
    await $("button*=Hide ").waitForExist();
    await shotBothThemes("147b-linked-settle-others", { fullPage: true });
    await clickButton("Take everything theirs");
    await clickButton("Apply choices");
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });
    await $(strip).$("button=Linked copies…").waitForExist({ timeout: 20000 });
    await shotBothThemes("147c-linked-strip-problem");

    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $('[role="dialog"]').waitForExist();
    await settle();
    await shotBothThemes("148-linked-copies-list", { fullPage: true });
    await resizeWindow(800, SCREENSHOT_WINDOW.height);
    await shotBothThemes("148b-linked-copies-list-narrow", { fullPage: true });
    await zoomTo(200);
    await shotBothThemes("148d-linked-copies-list-200", { fullPage: true });
    await zoomTo(100);
    await resizeWindow(SCREENSHOT_WINDOW.width, SCREENSHOT_WINDOW.height);
    await clickButton("Notices…");
    await $("h2=Notices").waitForExist();
    await settle();
    await shotBothThemes("148c-linked-notices");
    await closeDialog();
    await closeDialog();
  });

  it("Make a linked copy", async () => {
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $('[role="dialog"]').waitForExist();
    await clickButton("Make a linked copy…");
    await $("h2=Make a linked copy").waitForExist();
    await settle();
    await shotBothThemes("149-linked-make-copy", { fullPage: true });
    await closeDialog();
    await closeDialog();
  });

  const laptopCopy = () =>
    path.join(sandboxPath()!, "seed/Linked/other-computers/Laptop/Linked collection.hoplodex");

  it("the five steps of Compare with another copy", async function () {
    this.timeout(SEED_TIMEOUT);
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await clickButton("Compare with another copy…");
    await $("h2=Compare with another copy").waitForExist();
    await settle();
    await shotBothThemes("150-linked-compare-what-happened");
    await clickButton("Next");
    // The open collection's own file is refused as it is chosen.
    answerChooser(path.join(sandboxPath()!, "seed/Linked/Linked collection.hoplodex"));
    await clickButton("Choose file…");
    await $('[role="dialog"] [role="alert"]').waitForExist();
    await shotBothThemes("151b-linked-compare-refused-file");
    answerChooser(laptopCopy());
    await clickButton("Choose file…");
    await shotBothThemes("151-linked-compare-choose-file");
    // Held back, so the step shows behind where the passphrase window would be.
    await holdBack("compare_other_copy", 20000);
    answerPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    await clickButton("Next", { settles: false });
    // The command is held, so the app is busy until it ends: set the count
    // aside while the step is shot, and put it back.
    const busy = (count: number) =>
      browser.execute((n: number) => {
        const page = window as unknown as { __hoplodexBusy?: number };
        const was = page.__hoplodexBusy ?? 0;
        page.__hoplodexBusy = n;
        return was;
      }, count);
    const was = await busy(0);
    // Changing the theme's setting would count as work again, so only the
    // page's attribute changes.
    for (const theme of ["light", "dark", "light"]) {
      await browser.execute((t: string) => {
        document.documentElement.setAttribute("data-theme", t);
      }, theme);
      await shot(`152-linked-compare-passphrase-${theme}`);
    }
    await busy(was);
    await $('[role="dialog"] [role="radiogroup"]').waitForExist({ timeout: 30000 });
    await settle();
    await shotBothThemes("153-linked-compare-differences", { fullPage: true });
    await browser.execute(() =>
      document
        .querySelectorAll<HTMLInputElement>('[role="radiogroup"] label:first-child input')
        .forEach((radio) => radio.click()),
    );
    await clickButton("Apply choices");
    await $("button=Finish").waitForExist({ timeout: 20000 });
    await shotBothThemes("154-linked-compare-done");
    await clickButton("Finish");
  });

  it("What changed, once the problem's copy is removed", async function () {
    this.timeout(SEED_TIMEOUT);
    await $(strip).$("button=Linked copies…").click();
    await $("h2=Linked copies").waitForExist();
    await $('//tr[th="Workshop PC"]//button').click();
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Remove");
    await clickButton("Exchange now");
    await closeDialog();
    await $(strip).$("button=What changed").waitForExist({ timeout: 20000 });
    await shotBothThemes("155a-linked-strip-applied");
    await clickButton("What changed");
    await $("h2=What changed").waitForExist();
    await settle();
    await shotBothThemes("155-linked-what-changed", { fullPage: true });
    await clickButton("Dismiss");
    await switchDatabase();
  });

  it("Move this copy here, and what the strip says after", async function () {
    this.timeout(SEED_TIMEOUT);
    answerChooser(laptopCopy());
    await clickButton("Open another database file…");
    answerPassphrase(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    await clickButton("Open…");
    await $("button=Move this copy here…").waitForExist({ timeout: 20000 });
    await clickButton("Move this copy here…");
    await $('[role="alertdialog"], [role="dialog"]').waitForExist();
    await settle();
    await shotBothThemes("156-linked-move-here");

    await toggle("This copy is no longer used on any other computer");
    const passphrase = process.env.HOPLODEX_E2E_SEED_PASSPHRASE!;
    answerPassphrase(passphrase, passphrase);
    await clickButton("Move");
    await waitForCollection();
    await $(strip).$("button=Choose folder…").waitForExist({ timeout: 20000 });
    await shotBothThemes("157-linked-no-folder");

    // An empty folder, so nothing in it asks for an answer first.
    const folder = path.join(sandboxPath()!, "seed/Linked/Moved exchange");
    fs.mkdirSync(folder, { recursive: true });
    answerChooser(folder);
    await clickButton("Choose folder…");
    const says = (words: string) =>
      browser.waitUntil(async () => (await $(strip).getText()).includes(words), {
        timeout: 20000,
        timeoutMsg: `the strip never said "${words}"`,
      });
    await says("Waiting for the other copies to accept this one.");
    await shotBothThemes("158-linked-move-waiting");

    fs.renameSync(folder, `${folder}.away`);
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await clickButton("Exchange now");
    await closeDialog();
    await says("Can't reach the exchange folder; your changes wait.");
    await shotBothThemes("159-linked-folder-unreachable");
    fs.renameSync(`${folder}.away`, folder);
    await switchDatabase();
  });

  it("Linked copies of an unlinked collection", async () => {
    await selectChooserRow("Main collection");
    await unlock(process.env.HOPLODEX_E2E_SEED_PASSPHRASE!);
    await chooseMenuItem("button.hd-db-menu", "Linked copies…");
    await $("h2=Linked copies").waitForExist();
    await settle();
    await shotBothThemes("160-linked-copies-unlinked");
    await closeDialog();
    await switchDatabase();
  });
});
