// What the storage location specs share (029).

import { $, browser, clickButton, fill, openMenu, pressEscape, settle } from "./ui";

/** The text of the Storage locations table's row for `name`, whitespace collapsed. */
export async function locationRow(name: string): Promise<string | null> {
  return browser.execute((wanted: string) => {
    const row = [...document.querySelectorAll<HTMLElement>("table.hd-locations tbody tr")].find(
      (r) => r.querySelector(".hd-locations__name")?.textContent?.trim() === wanted,
    );
    return row ? (row.textContent ?? "").replace(/\s+/g, " ").trim() : null;
  }, name);
}

/** Clicks the button named `label` in the row of the location `name`. */
export async function clickRowButton(name: string, label: string) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string, text: string) => {
          const row = [
            ...document.querySelectorAll<HTMLElement>("table.hd-locations tbody tr"),
          ].find((r) => r.querySelector(".hd-locations__name")?.textContent?.trim() === wanted);
          const button = [...(row?.querySelectorAll("button") ?? [])].find(
            (b) => b.textContent?.trim() === text || b.getAttribute("aria-label") === text,
          );
          button?.click();
          return Boolean(button);
        },
        name,
        label,
      ),
    { timeout: 5000, timeoutMsg: `no "${label}" button in the row of "${name}"` },
  );
  await settle();
}

/** The titles of the groups the list shows, in order. */
export async function groupTitles(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll<HTMLElement>(".hd-group__title")].map((t) =>
      (t.firstChild?.textContent ?? t.textContent ?? "").trim(),
    ),
  );
}

/** Adds a storage location from the Locations page. */
export async function addLocation(name: string, notes?: string) {
  await clickButton("Add storage location");
  await $('[role="dialog"]').waitForExist();
  await fill("Name", name);
  if (notes) await fill("Notes", notes);
  await clickButton("Add storage location");
}

/** The value of the record page's fact `label` ("Storage location" on an accessory). */
export async function factValue(label: string): Promise<string> {
  return browser.execute((wanted: string) => {
    const term = [...document.querySelectorAll<HTMLElement>(".hd-facts dt")].find(
      (dt) => dt.textContent?.trim() === wanted,
    );
    return (term?.nextElementSibling?.textContent ?? "").trim();
  }, label);
}

/** Checks the locations named `names` in the multi-select labelled `label`,
 * then closes its list (029 research.md §6). */
export async function pickLocations(label: string, names: string[]) {
  const id = await browser.execute((wanted: string) => {
    const labelEl = [...document.querySelectorAll("label")].find(
      (l) => l.textContent?.replace("*", "").trim() === wanted,
    );
    return labelEl?.getAttribute("for") ?? null;
  }, label);
  if (!id) throw new Error(`no multi-select labelled "${label}"`);
  await openMenu(`[id="${id}"]`);
  for (const name of names) {
    await browser.waitUntil(
      () =>
        browser.execute((wanted: string) => {
          const item = [
            ...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"]'),
          ].find((i) => (i.textContent ?? "").trim() === wanted);
          item?.click();
          return Boolean(item);
        }, name),
      { timeout: 5000, timeoutMsg: `no location "${name}" in "${label}"` },
    );
  }
  await pressEscape();
  await settle();
}
