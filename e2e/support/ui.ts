import fs from "node:fs";
import { $, $$, browser } from "@wdio/globals";

/**
 * Shared helpers for driving the HoploDex UI through the WebDriver server
 * compiled into E2E builds (`tauri-plugin-wdio-webdriver`, #29; the harness
 * launches the app, support/app.ts).
 *
 * Clicks and value changes go through plain JS in the page: `element.click()`,
 * and the native value setter plus `input`/`change` events. That is also all
 * the embedded server does for WebDriver's own click and send-keys, and it
 * is the same on every platform. None of the app's interactions depend on
 * real pointer coordinates, so JS clicks and native value setters are
 * behaviorally equivalent for React's handlers. Key presses
 * (`browser.keys`) are untrusted `KeyboardEvent`s dispatched in the page:
 * Radix listens for Escape on the whole document and accepts them, but a
 * native `<dialog>` would not, so the app keeps to Radix dialogs. For
 * genuine input, see support/realInput.ts.
 */

/** Animations longer than this are decorative (a firearm drawing drawing
 * itself in, a form section's highlight, 1.4 to 1.8 s) and nothing waits on
 * them: `settle()` leaves them running. A test that is about one waits for it
 * by name. The interface's own transitions (a dialog or toast easing in,
 * 120 to 240 ms) are shorter and do count. The chooser plate's draw-in is
 * decorative whatever its length (#77, step 10): `settleChooserPlate` is how
 * a test waits for it. */
const DECORATIVE_MS = 1000;

/**
 * Waits until the app is idle, in place of a fixed sleep after an action.
 * Idle means all of: no backend call or debounce in flight
 * (`window.__hoplodexBusy` is 0, src/lib/busy.ts); no dialog still held unseen
 * while it loads (`DialogLoading`); no finite, non-decorative
 * animation or transition running (neither the chooser plate's draw-in nor
 * its endless cycle counts, so a test about the plate waits for it with
 * `settleChooserPlate`); and two animation frames have passed in that state,
 * so React has committed and the browser has painted. Fails, saying what was
 * still going, after `timeout` ms. `animations: false` leaves the second
 * condition out, for real input (support/realInput.ts), after which a test
 * may look at an animation the input started.
 *
 * It sees what the app reports as work. For anything else a step must wait
 * for (a thing appearing, a window closing, a smooth scroll ending) wait for
 * that condition.
 */
export async function settle(
  timeout = 10000,
  { animations = true }: { animations?: boolean } = {},
) {
  const state = await browser.execute(
    async (limit: number, decorativeMs: number) => {
      const unsettled = () => {
        if (document.querySelector("[data-dialog-loading]")) return "loading a dialog";
        const busy = (window as unknown as { __hoplodexBusy?: number }).__hoplodexBusy ?? 0;
        const animating = document.getAnimations().filter((a) => {
          const timing = a.effect?.getComputedTiming();
          const target = (a.effect as KeyframeEffect | null)?.target;
          if (target?.closest(".hd-catalog")) return false;
          return (
            a.playState === "running" &&
            timing?.iterations !== Infinity &&
            Number(timing?.endTime ?? 0) <= decorativeMs
          );
        }).length;
        return busy || animating ? `busy ${busy}, animations ${animating}` : "";
      };
      return new Promise<string>((resolve) => {
        let calm = 0;
        let last = "";
        let over = false;
        const deadline = window.setTimeout(() => {
          over = true;
          resolve(`never settled: ${last}`);
        }, limit);
        const frame = () => {
          if (over) return;
          last = unsettled();
          calm = last ? 0 : calm + 1;
          if (calm >= 2) {
            window.clearTimeout(deadline);
            resolve("");
          } else {
            requestAnimationFrame(frame);
          }
        };
        requestAnimationFrame(frame);
      });
    },
    timeout,
    // Nothing is at most -1 ms long, so no animation counts.
    animations ? DECORATIVE_MS : -1,
  );
  if (state) throw new Error(`The app ${state}`);
}

// Runs in the page: the innermost open dialog, else the whole document —
// so a field label shared with the page underneath resolves to the one
// the user is actually looking at.
const SCOPE_JS = `
  const dialogs = document.querySelectorAll('[role="dialog"], [role="alertdialog"]');
  const scope = dialogs.length ? dialogs[dialogs.length - 1] : document;
`;

/** Clicks the element `selector` finds and waits for the app to settle, unless
 * `settles` is false, as for `clickButton`. */
export async function clickEl(selector: string, { settles = true }: { settles?: boolean } = {}) {
  const el = await $(selector);
  await el.waitForExist();
  await browser.execute((element: HTMLElement) => element.click(), el);
  if (settles) await settle();
}

/** Clicks the button whose visible text is exactly `text`, inside the
 * innermost open dialog when there is one, and waits for the app to settle
 * unless `settles` is false (a click that starts a long command, whose
 * request stays in flight, so the app is busy until it ends). */
export async function clickButton(text: string, { settles = true }: { settles?: boolean } = {}) {
  await browser.waitUntil(
    () =>
      browser.execute(
        new Function(
          "text",
          `${SCOPE_JS}
          const button = [...scope.querySelectorAll("button")].find(
            (b) => b.textContent.trim() === text && !b.disabled,
          );
          if (button) button.click();
          return Boolean(button);`,
        ) as (text: string) => boolean,
        text,
      ),
    { timeout: 5000, timeoutMsg: `no enabled button "${text}"` },
  );
  if (settles) await settle();
}

/** Holds back the next `times` calls of the command, or reads of the file,
 * called `name`, by `ms`. */
export async function holdBack(name: string, ms: number, times = 1) {
  await browser.execute(
    (name: string, ms: number, times: number) => {
      // Commands go over `fetch` too, to the IPC protocol, under their names.
      const real = window.fetch;
      let left = times;
      window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = input instanceof Request ? input.url : String(input);
        if (url.endsWith(`/${name}`)) {
          if (--left === 0) window.fetch = real;
          await new Promise((resolve) => window.setTimeout(resolve, ms));
        }
        return real.call(window, input, init);
      };
    },
    name,
    ms,
    times,
  );
}

/** Runs `open`, which opens a dialog without waiting for the app to settle
 * (`clickButton(…, { settles: false })`), and returns the dialog's layout
 * height in the first frame it could be seen and once the app is idle (#116,
 * #400). Dialogs are centered, so one that is a different height by then has
 * moved, by half the difference. `slow` names what the dialog loads, a command
 * or a file, which is then held back long enough that a dialog not waiting for
 * it is seen at the smaller height every time. */
export async function dialogHeightWhenOpened(
  open: () => Promise<unknown>,
  { slow }: { slow?: string } = {},
): Promise<{ first: number; settled: number }> {
  const DIALOG = '[role="dialog"], [role="alertdialog"]';
  await browser.execute((selector: string) => {
    const w = window as unknown as { __firstDialogHeight?: number | null };
    w.__firstDialogHeight = null;
    const frame = () => {
      const dialog = document.querySelector<HTMLElement>(selector);
      if (dialog && Number(getComputedStyle(dialog).opacity) > 0) {
        w.__firstDialogHeight = dialog.offsetHeight;
        return;
      }
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }, DIALOG);
  if (slow) await holdBack(slow, 150);
  await open();
  await browser.waitUntil(
    () =>
      browser.execute(
        () =>
          (window as unknown as { __firstDialogHeight?: number | null }).__firstDialogHeight !=
          null,
      ),
    { timeoutMsg: "no dialog appeared" },
  );
  await settle();
  return browser.execute((selector: string) => {
    const first = (window as unknown as { __firstDialogHeight: number }).__firstDialogHeight;
    return { first, settled: document.querySelector<HTMLElement>(selector)!.offsetHeight };
  }, DIALOG);
}

/** Opens the firearm form's disclosure group with this title if it is
 * closed (each starts closed on a record with none of its fields recorded).
 * Its button's text also carries a summary, so match on the title. */
async function openFormGroup(title: string) {
  await browser.waitUntil(
    () =>
      browser.execute(
        new Function(
          `${SCOPE_JS}
          const button = [...scope.querySelectorAll("button[aria-expanded]")].find((b) =>
            b.textContent.trim().startsWith(${JSON.stringify(title)}),
          );
          if (button && button.getAttribute("aria-expanded") === "false") button.click();
          return Boolean(button);`,
        ) as () => boolean,
      ),
    { timeout: 5000, timeoutMsg: `no "${title}" group` },
  );
  await settle();
}

/** Opens the "Origin and year of manufacture" group. */
export async function openOriginGroup() {
  await openFormGroup("Origin and year of manufacture");
}

/** Opens the "Physical details" group. */
export async function openPhysicalGroup() {
  await openFormGroup("Physical details");
}

/** Whether the button with this visible text, in the innermost open dialog,
 * is disabled. (An attribute selector can't express "button with this text"
 * after a descendant combinator, so this reads it from the page.) */
export async function isButtonDisabled(text: string): Promise<boolean> {
  return browser.execute(
    new Function(
      "text",
      `${SCOPE_JS}
      const button = [...scope.querySelectorAll("button")].find((b) => b.textContent.trim() === text);
      if (!button) throw new Error("no button " + text);
      return button.disabled;`,
    ) as (text: string) => boolean,
    text,
  );
}

/** Clicks one of the app's top-bar section tabs ("Collection", "Accessories",
 * "Locations", "Insurance"). */
export async function goTo(section: "Collection" | "Accessories" | "Locations" | "Insurance") {
  await browser.execute((name: string) => {
    const tab = [...document.querySelectorAll<HTMLElement>(".hd-tab")].find((t) =>
      t.textContent?.trim().startsWith(name),
    );
    tab?.click();
  }, section);
  await settle();
}

/** Sets a text, amount, or date field by its visible label. */
export async function fill(label: string, value: string) {
  const found = await browser.execute(
    new Function(
      "label",
      "value",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find(
        (l) => l.textContent.trim() === label && l.htmlFor,
      );
      const field = labelEl && document.getElementById(labelEl.htmlFor);
      if (!field) return false;
      const proto = field.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(field, value);
      field.dispatchEvent(new Event("input", { bubbles: true }));
      field.dispatchEvent(new Event("change", { bubbles: true }));
      return true;`,
    ) as (label: string, value: string) => boolean,
    label,
    value,
  );
  if (!found) throw new Error(`no field labeled "${label}"`);
  await settle();
}

/** The current text of a labeled field in the open dialog. */
export async function fieldValue(label: string): Promise<string> {
  const value = await browser.execute(
    new Function(
      "label",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find(
        (l) => l.textContent.trim() === label && l.htmlFor,
      );
      const field = labelEl && document.getElementById(labelEl.htmlFor);
      return field ? field.value : null;`,
    ) as (label: string) => string | null,
    label,
  );
  if (value === null) throw new Error(`no field labeled "${label}"`);
  return value;
}

/** Pastes `text` into a labeled field, as the clipboard would: a real
 * `paste` event carrying the text, so the field can refuse it before it
 * changes anything (`fill` sets a value directly and never fires one). */
export async function pasteInto(label: string, text: string) {
  const found = await browser.execute(
    new Function(
      "label",
      "text",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find(
        (l) => l.textContent.trim() === label && l.htmlFor,
      );
      const field = labelEl && document.getElementById(labelEl.htmlFor);
      if (!field) return false;
      field.focus();
      const data = new DataTransfer();
      data.setData("text/plain", text);
      const paste = new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true });
      const proceed = field.dispatchEvent(paste);
      if (proceed) {
        // Nobody refused it: insert what the browser would have.
        const proto = HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value").set.call(field, field.value + text);
        field.dispatchEvent(new Event("input", { bubbles: true }));
      }
      return true;`,
    ) as (label: string, text: string) => boolean,
    label,
    text,
  );
  if (!found) throw new Error(`no field labeled "${label}"`);
  await settle();
}

/** The visible label of the field that has keyboard focus, or null. */
export async function focusedFieldLabel(): Promise<string | null> {
  return browser.execute(() => {
    const active = document.activeElement as HTMLElement | null;
    if (!active?.id) return null;
    const label = document.querySelector(`label[for="${active.id}"]`);
    return label ? (label.textContent ?? "").trim() : null;
  });
}

/** Whether the labeled field is fully inside the visible window, i.e. was
 * scrolled into view rather than left below a dialog's fold. */
export async function isFieldInView(label: string): Promise<boolean> {
  return browser.execute(
    new Function(
      "label",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find(
        (l) => l.textContent.trim() === label && l.htmlFor,
      );
      const field = labelEl && document.getElementById(labelEl.htmlFor);
      if (!field) return false;
      const box = field.getBoundingClientRect();
      return box.top >= 0 && box.bottom <= window.innerHeight;`,
    ) as (label: string) => boolean,
    label,
  );
}

/** Follows the "Add" link beside an empty-state line such as
 * "No notes recorded." on a firearm's record. */
export async function followAddLink(emptyText: string) {
  const found = await browser.execute((text: string) => {
    const line = [...document.querySelectorAll(".hd-panel__empty")].find((p) =>
      p.textContent?.includes(text),
    );
    const link = line?.querySelector<HTMLElement>("button");
    link?.click();
    return Boolean(link);
  }, emptyText);
  if (!found) throw new Error(`no "Add" link beside "${emptyText}"`);
  await settle();
}

/** Whether a form section in the open dialog is currently highlighted (001 FR-038). */
export async function hasHighlightedSection(): Promise<boolean> {
  return browser.execute(() => Boolean(document.querySelector('[role="dialog"] [data-highlight]')));
}

/** Whether the labeled text field in the open dialog is disabled. */
export async function isFieldDisabled(label: string): Promise<boolean> {
  const state = await browser.execute(
    new Function(
      "label",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find(
        (l) => l.textContent.trim() === label && l.htmlFor,
      );
      const field = labelEl && document.getElementById(labelEl.htmlFor);
      return field ? field.disabled : null;`,
    ) as (label: string) => boolean | null,
    label,
  );
  if (state === null) throw new Error(`no field labeled "${label}"`);
  return state;
}

/** Picks a radio choice (type cards, segmented controls, coverage kind…)
 * by its visible label. */
export async function choose(text: string) {
  await browser.waitUntil(
    () =>
      browser.execute(
        new Function(
          "text",
          `${SCOPE_JS}
          const input = [...scope.querySelectorAll('input[type="radio"]')].find((r) => {
            const face = r.closest("label")?.querySelector(".hd-choice__label, .hd-segmented__face");
            return face && face.textContent.trim() === text;
          });
          if (input) input.click();
          return Boolean(input);`,
        ) as (text: string) => boolean,
        text,
      ),
    { timeout: 5000, timeoutMsg: `no choice "${text}"` },
  );
  await settle();
}

/** Whether the window is in true full screen, as Tauri itself answers, through
 * the permission the slideshow uses (030 research.md §3). */
export async function windowIsFullScreen(): Promise<boolean> {
  return browser.execute(() => {
    type Invoke = (cmd: string, args: unknown) => Promise<boolean>;
    const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
      .__TAURI_INTERNALS__;
    return internals.invoke("plugin:window|is_fullscreen", { label: "main" });
  });
}

/** Opens the Radix menu behind `triggerSelector` (it opens on pointer down,
 * which a plain click doesn't send) and leaves it open. */
export async function openMenu(triggerSelector: string) {
  const trigger = await $(triggerSelector);
  await trigger.waitForExist();
  await browser.execute((element: HTMLElement) => {
    element.dispatchEvent(
      new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerType: "mouse" }),
    );
  }, trigger);
  await $('[role="menu"]').waitForExist({ timeout: 5000 });
}

/** Regroups the collection through the "Group by" menu (005
 * contracts/ui-registration.md §6): opens it (it opens on pointer down, which a
 * plain click doesn't send) and picks the radio item named `label`, such as
 * "Cartridge", "Registered as" or "None". */
export async function groupBy(label: string) {
  await openMenu('button[aria-haspopup="menu"][aria-label^="Group by"]');
  await browser.waitUntil(
    () =>
      browser.execute((text: string) => {
        const found = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
          (m) => (m.textContent ?? "").trim() === text,
        );
        found?.click();
        return Boolean(found);
      }, label),
    { timeout: 5000, timeoutMsg: `no grouping "${label}"` },
  );
  await settle();
}

/** Sorts the page through its "Sort by" menu (022 contracts/ui-sort.md §3):
 * opens it and picks the radio item named `label`, a field ("Est. value") or
 * an order ("Lowest first"). */
export async function sortBy(label: string) {
  await openMenu('button[aria-haspopup="menu"][aria-label^="Sort by"]');
  await browser.waitUntil(
    () =>
      browser.execute((text: string) => {
        const found = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
          (m) => (m.textContent ?? "").trim() === text,
        );
        found?.click();
        return Boolean(found);
      }, label),
    { timeout: 5000, timeoutMsg: `no sort "${label}"` },
  );
  await settle();
}

/** The Sort by button's accessible name, as "Sort by, Est. value, highest first". */
export async function sortName(): Promise<string> {
  return browser.execute(
    () =>
      document
        .querySelector('button[aria-haspopup="menu"][aria-label^="Sort by"]')
        ?.getAttribute("aria-label") ?? "",
  );
}

/** Chooses a filter in a list page's "Filter" menu (021 contracts/ui-filters.md
 * §2): opens it as `groupBy` does and picks the radio item named `choice`:
 * "Hide" or "Show" for disposed records, "Any", "With photos" or "Without
 * photos". */
export async function filter(choice: string) {
  await openMenu('button[aria-haspopup="menu"][aria-label^="Filter"]');
  await browser.waitUntil(
    () =>
      browser.execute((text: string) => {
        const found = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
          (m) => (m.textContent ?? "").trim() === text,
        );
        found?.click();
        return Boolean(found);
      }, choice),
    { timeout: 5000, timeoutMsg: `no filter "${choice}"` },
  );
  await settle();
}

/** Toggles a checkbox by its visible label. */
export async function toggle(label: string) {
  const found = await browser.execute(
    new Function(
      "label",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find((l) => l.textContent.trim() === label);
      const box = labelEl && document.getElementById(labelEl.htmlFor);
      if (box) box.click();
      return Boolean(box);`,
    ) as (label: string) => boolean,
    label,
  );
  if (!found) throw new Error(`no checkbox labeled "${label}"`);
  await settle();
}

/** Opens a labeled dropdown (e.g. "Policy") and picks an option by name. */
export async function selectOption(label: string, option: string) {
  const opened = await browser.execute(
    new Function(
      "label",
      `${SCOPE_JS}
      const labelEl = [...scope.querySelectorAll("label")].find((l) => l.textContent.trim() === label);
      const trigger = labelEl && document.getElementById(labelEl.htmlFor);
      if (trigger) trigger.click();
      return Boolean(trigger);`,
    ) as (label: string) => boolean,
    label,
  );
  if (!opened) throw new Error(`no dropdown labeled "${label}"`);
  // The option list is fetched and portaled asynchronously; wait for it.
  await browser.waitUntil(
    () =>
      browser.execute((name: string) => {
        const item = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
          (o) => o.querySelector(".hd-select__item-text > span")?.textContent?.trim() === name,
        );
        item?.click();
        return Boolean(item);
      }, option),
    { timeout: 5000, timeoutMsg: `no option "${option}" in "${label}"` },
  );
  await settle();
}

/** Types into the collection search box and waits out its debounce. */
export async function search(term: string) {
  await browser.execute((value: string) => {
    const input = document.querySelector<HTMLInputElement>('input[type="search"]')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }, term);
  await settle();
}

/** Opens a firearm's record from the collection list by its "Make Model"
 * name (the first match, if several share it). */
export async function openFirearm(name: string) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const button = [...document.querySelectorAll<HTMLElement>(".hd-row__name")].find(
          (b) => b.textContent?.trim() === wanted,
        );
        button?.click();
        return Boolean(button);
      }, name),
    { timeout: 5000, timeoutMsg: `no firearm "${name}" in the list` },
  );
  await $("#record-name").waitForExist();
  await settle();
}

/** Leaves a record for the page it was opened from. */
export async function back() {
  // A scrolled record page also shows the link in its pinned strip (001 FR-041);
  // either one goes back, so take the first.
  await $$(".hd-backlink")[0].waitForExist();
  await browser.execute(() => document.querySelector<HTMLElement>(".hd-backlink")!.click());
  await settle();
}

/** Presses Escape as the user would, on whatever has focus. */
export async function pressEscape() {
  await browser.keys(["Escape"]);
  await settle();
}

/** Scrolls a long record or policy page to the bottom and waits for the
 * pinned strip that keeps its heading's controls in reach (001 FR-041). */
export async function scrollToPinnedStrip() {
  await browser.execute(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await $(".hd-runhead").waitForExist({ timeoutMsg: "the pinned strip never showed" });
  await settle();
}

// Runs in the page: `reachable(el)` is true when `el` is on screen below the
// top bar and is what a click at its center would land on, so nothing covers
// it. JS clicks (see above) would succeed on an element that fails this, so
// tests that claim something is within reach check it here first.
const REACHABLE_JS = `
  const topbar = document.querySelector(".hd-topbar")?.getBoundingClientRect().bottom ?? 0;
  const reachable = (el) => {
    if (!el) return false;
    const box = el.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0) return false;
    if (box.top < topbar - 1 || box.bottom > window.innerHeight) return false;
    if (box.left < 0 || box.right > window.innerWidth) return false;
    const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    return Boolean(hit) && (hit === el || el.contains(hit));
  };
  const text = (el) => (reachable(el) ? el.textContent.trim() : "");
`;

/** What the pinned strip shows within reach: the back link's label and key,
 * the record's name and stamp, and its actions (visible text, or accessible
 * name for icon buttons). A part that is off screen, covered, or collapsed
 * reads as "" (or is left out of `actions`). Reads text from the DOM because
 * WebDriver's getText() drops the strip's ellipsis-truncated spans. */
export async function pinnedStrip(): Promise<{
  back: string;
  backKey: string;
  name: string;
  stamp: string;
  actions: string[];
}> {
  return browser.execute(
    new Function(
      `${REACHABLE_JS}
      const strip = document.querySelector(".hd-runhead");
      const part = (selector) => text(strip?.querySelector(selector));
      return {
        back: part(".hd-backlink__label"),
        backKey: part(".hd-backlink__kbd"),
        name: part(".hd-runhead__name"),
        stamp: part(".hd-runhead__stamp"),
        actions: [...(strip?.querySelectorAll(".hd-runhead__actions button") ?? [])]
          .filter(reachable)
          .map((b) => b.getAttribute("aria-label") ?? b.textContent.trim()),
      };`,
    ) as () => { back: string; backKey: string; name: string; stamp: string; actions: string[] },
  );
}

/** The page's own back link (not the pinned strip's), as shown within reach:
 * its label and the key it shows (001 FR-040). */
export async function backLinkShown(): Promise<{ label: string; key: string }> {
  return browser.execute(
    new Function(
      `${REACHABLE_JS}
      const link = [...document.querySelectorAll(".hd-backlink")].find(
        (l) => !l.closest(".hd-runhead"),
      );
      return {
        label: text(link?.querySelector(".hd-backlink__label")),
        key: text(link?.querySelector(".hd-backlink__kbd")),
      };`,
    ) as () => { label: string; key: string },
  );
}

/** Clicks a button in the pinned strip by its visible text or accessible
 * name. */
export async function clickPinned(name: string) {
  const clicked = await browser.execute((wanted: string) => {
    const button = [...document.querySelectorAll<HTMLElement>(".hd-runhead button")].find(
      (b) => b.textContent?.trim() === wanted || b.getAttribute("aria-label") === wanted,
    );
    button?.click();
    return Boolean(button);
  }, name);
  if (!clicked) throw new Error(`no "${name}" button in the pinned strip`);
  await settle();
}

/** Names ("Make Model") of every firearm currently listed. */
export async function listedNames(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll(".hd-row__name, .hd-tile__name")].map(
      (el) => el.textContent?.trim() ?? "",
    ),
  );
}

/** What a listed firearm's row thumbnail shows: its photo, its type's
 * generic drawing, or nothing yet. */
export async function rowThumbnail(name: string): Promise<"photo" | "drawing" | "empty"> {
  return browser.execute((wanted: string) => {
    const row = [...document.querySelectorAll(".hd-row")].find(
      (r) => r.querySelector(".hd-row__name")?.textContent?.trim() === wanted,
    );
    const thumb = row?.querySelector(".hd-row__thumb");
    if (thumb?.querySelector("img")) return "photo";
    if (thumb?.querySelector("svg.hd-drawing")) return "drawing";
    return "empty";
  }, name);
}

/** The record page's title-block value for a label ("Status", "Coverage"…). */
export async function titleBlock(label: string): Promise<string> {
  return browser.execute((wanted: string) => {
    const cell = [...document.querySelectorAll(".hd-titleblock__cell")].find(
      (c) =>
        c.querySelector("dt")?.firstChild?.textContent?.trim().toLowerCase() ===
        wanted.toLowerCase(),
    );
    return cell?.querySelector("dd")?.textContent?.trim() ?? "";
  }, label);
}

/** The text of the policy card titled `name` on the Insurance page, with
 * whitespace collapsed (flex layouts put line breaks between figures). */
export async function policyCardText(name: string): Promise<string> {
  const card = await $(`article.hd-policy*=${name}`);
  await card.waitForExist();
  return (await card.getText()).replace(/\s+/g, " ");
}

/** Puts a real file into a file input the way a file picker would, so the
 * app's own reading/upload path runs (WebDriver's file upload can't reach
 * a visually hidden input). */
export async function attachFile(
  inputSelector: string,
  file: { name: string; type: string; base64: string },
) {
  await browser.execute(
    (selector: string, name: string, type: string, base64: string) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
      const transfer = new DataTransfer();
      transfer.items.add(new File([bytes], name, { type }));
      const input = document.querySelector<HTMLInputElement>(selector)!;
      input.files = transfer.files;
      input.dispatchEvent(new Event("change", { bubbles: true }));
    },
    inputSelector,
    file.name,
    file.type,
    file.base64,
  );
  await settle();
}

export interface NewFirearm {
  make: string;
  model: string;
  caliber: string;
  type: "Handgun" | "Rifle" | "Shotgun" | "Other";
  serial?: string;
  noSerial?: boolean;
  valueDollars?: string;
  notes?: string;
  nickname?: string;
  acquisitionDate?: string;
  /** 001 FR-039: free text, searchable. */
  finish?: string;
  /** 002 FR-001. */
  origin?: "Domestic" | "Imported" | "Re-imported";
  /** 002 FR-003. */
  yearOfManufacture?: string;
  /** 002 FR-002 (Imported only). */
  countryOfManufacture?: string;
  /** 002 FR-002 (Imported/Re-imported only). */
  importerName?: string;
}

/** A firearm's display name as the app shows it: "Make Model", plus its
 * nickname in curly quotes when it has one (001 FR-031). */
export function displayName(firearm: { make: string; model: string; nickname?: string }) {
  const name = `${firearm.make} ${firearm.model}`;
  return firearm.nickname ? `${name} “${firearm.nickname}”` : name;
}

/** Fills the open Add firearm dialog without saving it. */
export async function fillFirearmForm(firearm: NewFirearm) {
  await fill("Make", firearm.make);
  await fill("Model", firearm.model);
  if (firearm.nickname) await fill("Nickname", firearm.nickname);
  await choose(firearm.type);
  await fill("Caliber", firearm.caliber);
  if (firearm.serial) await fill("Serial number", firearm.serial);
  if (firearm.noSerial) await toggle("This firearm has no serial number");
  if (firearm.valueDollars) await fill("Estimated replacement value", firearm.valueDollars);
  if (firearm.acquisitionDate) await fill("Date acquired", firearm.acquisitionDate);
  if (firearm.notes) await fill("Notes", firearm.notes);
  if (firearm.finish) {
    await openPhysicalGroup();
    await fill("Finish", firearm.finish);
  }
  if (
    firearm.origin ||
    firearm.countryOfManufacture ||
    firearm.importerName ||
    firearm.yearOfManufacture
  ) {
    await openOriginGroup();
  }
  if (firearm.origin) await choose(firearm.origin);
  if (firearm.countryOfManufacture)
    await fill("Country of manufacture", firearm.countryOfManufacture);
  if (firearm.importerName) await fill("Importer", firearm.importerName);
  if (firearm.yearOfManufacture) await fill("Year of manufacture", firearm.yearOfManufacture);
}

/** Adds a firearm through the Add firearm dialog, leaving the app on its
 * new record. */
export async function addFirearm(firearm: NewFirearm) {
  await clickButton("Add firearm");
  await $('[role="dialog"]').waitForExist();
  await fillFirearmForm(firearm);
  await clickButton("Add firearm");
  const expected = displayName(firearm);
  await browser.waitUntil(
    async () =>
      (await $("#record-name").isExisting()) &&
      // The nickname sits on its own line, so compare with whitespace collapsed.
      (await $("#record-name").getText()).replace(/\s+/g, " ") === expected,
    { timeout: 8000, timeoutMsg: `record for ${expected} never opened` },
  );
  await settle();
}

/** The error shown for the field labeled `label` in the open dialog: the
 * text of the element its `aria-describedby` names when it is `aria-invalid`,
 * or `null` when the field shows none. */
export async function dialogFieldError(label: string): Promise<string | null> {
  return browser.execute((label: string) => {
    const labelEl = [...document.querySelectorAll('[role="dialog"] label')].find(
      (l) => l.textContent?.trim() === label,
    ) as HTMLLabelElement | undefined;
    const field = labelEl && document.getElementById(labelEl.htmlFor);
    // A chosen path shows in an <output>, which takes no aria-invalid.
    const invalid = field?.tagName === "OUTPUT" || field?.getAttribute("aria-invalid") === "true";
    if (!field || !invalid) return null;
    for (const id of (field.getAttribute("aria-describedby") ?? "").split(" ")) {
      const el = document.getElementById(id);
      if (el?.classList.contains("hd-field__error")) return el.textContent?.trim() ?? "";
    }
    return null;
  }, label);
}

/** The passphrase of every database a spec creates. */
export const E2E_PASSPHRASE = "end to end test passphrase";

/** The sandbox's documents folder, where the harness points the app's
 * suggested location (wdio.conf.ts). Specs type locations under it rather
 * than use the native pickers, which WebDriver can't drive. */
export function scratchDocuments(): string {
  const documents = process.env.HOPLODEX_E2E_DOCUMENTS;
  if (!documents) throw new Error("HOPLODEX_E2E_DOCUMENTS is not set (see wdio.conf.ts)");
  return documents;
}

/** Waits for the chooser, the screen shown whenever no database is open. */
export async function waitForChooser() {
  await $(".hd-chooser__title").waitForExist({ timeout: 10000 });
  await settle();
}

/** Finishes the chooser plate's draw-in, stops its cycle through the
 * firearm drawings and shows the rifle, whichever drawing the startup
 * shuffle put first, so a shot of the chooser is the same every time. */
export async function settleChooserPlate() {
  await browser.execute(() => {
    document.querySelectorAll(".hd-catalog").forEach((svg) => {
      svg.getAnimations({ subtree: true }).forEach((animation) => {
        if (animation.effect?.getComputedTiming().iterations === Infinity) animation.cancel();
        else animation.finish();
      });
      svg.querySelectorAll<SVGGElement>(".entry .layer").forEach((layer) => {
        const shown = layer.dataset.drawing === "rifle";
        layer.querySelectorAll<SVGElement>(":scope > *").forEach((el) => {
          el.style.opacity = shown ? "1" : "0";
        });
      });
    });
  });
  await settle();
}

/** Waits for an open database's collection. */
export async function waitForCollection() {
  await $('nav[aria-label="Sections"]').waitForExist({ timeout: 10000 });
  await settle();
}

/** One press of the native passphrase dialog's primary button, as the E2E
 * build's stand-in for it answers (src-tauri/core/src/services/passphrase_dialog/
 * e2e.rs): the passphrase, the current one for a change, a confirmation that
 * differs, or an unticked acknowledgment; or Cancel. */
export type PassphraseAnswer =
  | string
  | {
      passphrase?: string;
      current?: string;
      confirmation?: string;
      acknowledged?: boolean;
      cancel?: true;
    };

/** Queues answers for the next native passphrase dialogs, in order: no
 * WebDriver can type into one, so an E2E build answers from this queue
 * (amended 2026-11-04 to 003 FR-007). A dialog with nothing queued cancels. */
export function answerPassphrase(...answers: PassphraseAnswer[]) {
  const queue = process.env.HOPLODEX_E2E_PASSPHRASES;
  if (!queue) throw new Error("HOPLODEX_E2E_PASSPHRASES is not set (sandbox.ts)");
  const lines = answers.map((answer) =>
    JSON.stringify(typeof answer === "string" ? { passphrase: answer } : answer),
  );
  fs.appendFileSync(queue, `${lines.join("\n")}\n`);
}

/** Queues what the next native file or folder chooser answers: the paths the
 * user picks, none for a cancel. No WebDriver can pick in one, so an E2E build
 * answers the choosers the import and export open from Rust from this queue
 * (code scanning alerts paths/cwe-73). A chooser with nothing queued cancels. */
export function answerChooser(...paths: string[]) {
  const queue = process.env.HOPLODEX_E2E_CHOOSER;
  if (!queue) throw new Error("HOPLODEX_E2E_CHOOSER is not set (sandbox.ts)");
  fs.appendFileSync(queue, `${JSON.stringify(paths)}\n`);
}

/** Picks `folder` in the chooser the open dialog's "Choose a folder…" opens
 * (the backend's, answered from the queue), and waits for the dialog to show
 * it. */
export async function chooseFolder(folder: string, button = "Choose a folder…") {
  answerChooser(folder);
  await clickButton(button);
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string) =>
          [...document.querySelectorAll('[role="dialog"] *')].some(
            (el) => el.children.length === 0 && el.textContent?.trim() === wanted,
          ),
        folder,
      ),
    { timeout: 10000, timeoutMsg: `the dialog never showed the chosen ${folder}` },
  );
}

/** What the passphrase dialog logged, a JSON object a line: `asked` (its
 * title, message, primary button and fields), `shown` (the real dialog has
 * the focus in its first field), `retry` (the refusal under a field),
 * `refused` (what kept its button disabled), `view` (what the real dialog
 * shows), `canceled` and `closed`. Never a passphrase. */
export function passphraseLog(): Record<string, unknown>[] {
  const log = process.env.HOPLODEX_E2E_PASSPHRASE_LOG;
  if (!log) throw new Error("HOPLODEX_E2E_PASSPHRASE_LOG is not set (sandbox.ts)");
  if (!fs.existsSync(log)) return [];
  const lines = fs.readFileSync(log, "utf-8").split(/\r?\n/);
  // The last piece is "" after a whole line, or a line the app is still writing.
  lines.pop();
  return lines
    .filter((line) => line.trim() !== "")
    .map((line) => JSON.parse(line) as Record<string, unknown>);
}

/** The titles of the passphrase dialogs asked for so far. */
export function passphraseTitles(): string[] {
  return passphraseLog()
    .filter((line) => "asked" in line)
    .map((line) => (line.asked as { title: string }).title);
}

/** Creates a database from the chooser, and waits for its (empty)
 * collection. Defaults: "Test", in the suggested folder (the sandbox's
 * Documents/HoploDex), with {@link E2E_PASSPHRASE}, which the native dialog's
 * stand-in answers with, the acknowledgment ticked. A `folder` is picked in
 * the chooser the backend opens. */
export async function createDatabase({
  folder,
  name = "Test",
  passphrase = E2E_PASSPHRASE,
}: { folder?: string; name?: string; passphrase?: string } = {}) {
  await waitForChooser();
  await clickButton("Create a new database…");
  await $('[role="dialog"]').waitForExist();
  await fill("Name", name);
  if (folder !== undefined) await chooseFolder(folder);
  answerPassphrase(passphrase);
  await clickButton("Create database…");
  await waitForCollection();
}

/** Answers how the open database stores photos, so that adding one doesn't ask
 * (040 FR-001): for specs about something else. */
export async function answerPhotoStorage() {
  await invokeCommand("update_photo_settings", { size: "full", details: "keep" });
}

/** Presses **Open…** on the chooser's selected database, with `passphrase`
 * queued for the native dialog it shows, without waiting for the outcome.
 * More than one answer is tried in turn, as the dialog asks again after a
 * wrong one. */
export async function submitPassphrase(...passphrases: PassphraseAnswer[]) {
  await waitForChooser();
  answerPassphrase(...passphrases);
  const open = await $(".hd-db-row--selected button[type=submit]");
  if (!(await open.isExisting())) throw new Error("no database is selected in the chooser");
  await open.click();
  await settle();
}

/** Takes over the chooser's selected database, which another computer has
 * open: **Take over…** shows the native dialog, where typing the passphrase
 * again is the confirmation (003 FR-032). */
export async function confirmTakeOver(_name: string, passphrase: string) {
  answerPassphrase(passphrase);
  await clickEl("button=Take over…");
  await settle();
}

/** Opens the chooser's selected database with `passphrase` and waits for
 * its collection. */
export async function unlock(passphrase: string) {
  await submitPassphrase(passphrase);
  await waitForCollection();
}

/** Opens the Radix menu behind `triggerSelector` (it opens on pointer
 * down, which a plain click doesn't send) and picks the item whose label
 * starts with `item`; then settles, unless told not to (an item that starts
 * work the spec interrupts). */
export async function chooseMenuItem(
  triggerSelector: string,
  item: string,
  { settles = true }: { settles?: boolean } = {},
) {
  await openMenu(triggerSelector);
  await browser.waitUntil(
    () =>
      browser.execute((label: string) => {
        const found = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((m) =>
          (m.textContent ?? "").trim().startsWith(label),
        );
        found?.click();
        return Boolean(found);
      }, item),
    { timeout: 5000, timeoutMsg: `no menu item "${item}"` },
  );
  if (settles) await settle();
}

/** Leaves the open database the way the database menu does, by locking it,
 * and waits for the chooser, where another can be opened. */
export async function switchDatabase() {
  await chooseMenuItem("button.hd-db-menu", "Lock now");
  await waitForChooser();
}

/** The chooser's rows, in order. */
export async function chooserNames(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll(".hd-chooser__list .hd-db-row__name")].map(
      (name) => name.textContent ?? "",
    ),
  );
}

/** The name of the chooser's selected row. */
export async function selectedChooserRow(): Promise<string | null> {
  return browser.execute(
    () => document.querySelector(".hd-db-row--selected .hd-db-row__name")?.textContent ?? null,
  );
}

/** Selects the chooser row for `name`. */
export async function selectChooserRow(name: string) {
  await clickEl(`button.hd-db-row__select[aria-label^="${name}, "]`);
}

/** Runs a backend command from the page, as the frontend would, for a
 * step whose own UI WebDriver can't reach (the OS's folder dialog). It names
 * the open database's session in the `HoploDex-Session` header, as the
 * frontend's scope does (spec 008 FR-004), which every command outside
 * `UNSCOPED_COMMANDS` requires; the id comes from `get_database_status`. */
/** Drops `paths` onto the window as the OS's drag and drop does: Tauri's
 * `tauri://drag-drop` event with the paths, which WebDriver can't make by
 * dragging from the desktop. An E2E build records the paths as the window's
 * handler records a real drop (main.rs), so `add_*_from_path` takes them. */
export async function dropFiles(paths: string[]) {
  await browser.execute((dropped: string[]) => {
    type Invoke = (cmd: string, args: unknown) => Promise<unknown>;
    const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
      .__TAURI_INTERNALS__;
    void internals.invoke("plugin:event|emit", {
      event: "tauri://drag-drop",
      payload: { paths: dropped, position: { x: 10, y: 10 } },
    });
  }, paths);
}

/** An error `invoke` rejects with, as the command's `CommandError`, or null. */
export async function invokeFailure(
  cmd: string,
  args: Record<string, unknown>,
): Promise<{ code: string } | null> {
  return browser.execute(
    async (name: string, data: Record<string, unknown>) => {
      const internals = (
        window as unknown as {
          __TAURI_INTERNALS__: {
            invoke: (cmd: string, args: unknown, options?: unknown) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      const status = (await internals.invoke("get_database_status", {})) as {
        sessionId?: number | null;
      };
      try {
        await internals.invoke(
          name,
          data,
          status.sessionId == null
            ? undefined
            : { headers: { "HoploDex-Session": String(status.sessionId) } },
        );
        return null;
      } catch (error) {
        return error;
      }
    },
    cmd,
    args,
  ) as Promise<{ code: string } | null>;
}

export async function invokeCommand(cmd: string, args: Record<string, unknown>) {
  return browser.execute(
    async (name: string, data: Record<string, unknown>) => {
      const internals = (
        window as unknown as {
          __TAURI_INTERNALS__: {
            invoke: (cmd: string, args: unknown, options?: unknown) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      const status = (await internals.invoke("get_database_status", {})) as {
        sessionId?: number | null;
      };
      const result = await internals.invoke(
        name,
        data,
        status.sessionId == null
          ? undefined
          : { headers: { "HoploDex-Session": String(status.sessionId) } },
      );
      // A binary answer, which WebDriver would hand back as `{}`.
      return result instanceof ArrayBuffer ? Array.from(new Uint8Array(result)) : result;
    },
    cmd,
    args,
  );
}

/** Opens the record's edit form and types into its notes, leaving them
 * unsaved. */
export async function editNotes(notes: string) {
  await clickButton("Edit");
  await $('[role="dialog"]').waitForExist();
  await fill("Notes", notes);
  // Stage the draft now instead of sleeping past its 250 ms debounce, the way
  // the window losing focus does (usePendingDraft.ts); `settle()` then waits
  // for the backend call. (The debounce itself is not counted as busy: that
  // would make every `fill` in every form wait 250 ms.)
  await browser.execute(() => window.dispatchEvent(new Event("blur")));
  await settle();
}

/** Waits for the open dialog titled `title`, and returns its text. */
export async function dialogTitled(title: string): Promise<string> {
  let text = "";
  await browser.waitUntil(
    async () => {
      text = await browser.execute((wanted: string) => {
        const dialog = [...document.querySelectorAll('[role="dialog"]')].find(
          (d) => d.querySelector(".hd-dialog__title")?.textContent?.trim() === wanted,
        );
        return dialog?.textContent ?? "";
      }, title);
      return text !== "";
    },
    { timeout: 10000, timeoutMsg: `no dialog "${title}"` },
  );
  return text;
}

/** Whether the chooser shows a notice saying `text`. */
export async function chooserSays(text: string): Promise<boolean> {
  return browser.execute(
    (wanted: string) =>
      [...document.querySelectorAll(".hd-chooser__notice")].some((n) =>
        (n.textContent ?? "").includes(wanted),
      ),
    text,
  );
}

/** Asks the app to quit as the window's close button does: the backend's
 * `app:quit-requested` event, sent from the page. */
export async function requestQuit() {
  await browser.execute(() => {
    const internals = (
      window as unknown as {
        __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
      }
    ).__TAURI_INTERNALS__;
    void internals.invoke("plugin:event|emit", { event: "app:quit-requested", payload: {} });
  });
  await settle();
}

export { $, $$, browser };
export { expect } from "@wdio/globals";
