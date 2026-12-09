// Helpers for 023's journeys: the record page's notes, the days the app shows,
// and records made with dates through the backend (setup, not timed).

import { $, browser, invokeCommand, openMenu, settle } from "./ui";

/** A local calendar date `days` from today, as YYYY-MM-DD. */
export function isoDaysFromNow(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() + days);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** `iso` as the app shows a day (`formatDate`), in the web view's locale. */
export async function shownDay(iso: string): Promise<string> {
  return browser.execute(
    (day: string) =>
      new Intl.DateTimeFormat(undefined, {
        year: "numeric",
        month: "short",
        day: "numeric",
        timeZone: "UTC",
      }).format(new Date(`${day}T00:00:00Z`)),
    iso,
  );
}

/** The quiet line under a title block cell's value, "" when there is none
 * (023 contracts/ui-review-dates.md §2). */
export async function titleNote(label: string): Promise<string> {
  return browser.execute((wanted: string) => {
    const cell = [...document.querySelectorAll(".hd-titleblock__cell")].find(
      (c) =>
        c.querySelector("dt")?.firstChild?.textContent?.trim().toLowerCase() ===
        wanted.toLowerCase(),
    );
    return (cell?.querySelector(".hd-titleblock__note")?.textContent ?? "")
      .replace(/\s+/g, " ")
      .trim();
  }, label);
}

/** Opens, from the list page shown, the record whose name starts with `name`. */
export async function openRecordNamed(name: string) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const button = [...document.querySelectorAll<HTMLElement>(".hd-row__name")].find((b) =>
          (b.textContent ?? "").trim().startsWith(wanted),
        );
        button?.click();
        return Boolean(button);
      }, name),
    { timeout: 5000, timeoutMsg: `no record named "${name}" in the list` },
  );
  await $("#record-name").waitForExist();
  await settle();
}

/** An Optic made through the backend with its dates. */
export async function createDatedOptic(input: {
  make: string;
  model: string;
  estimatedValue?: number;
  valueUpdatedOn?: string;
  verifiedOn?: string;
}): Promise<number> {
  const kinds = (await invokeCommand("list_accessory_kinds", {})) as {
    kinds: { id: number; name: string }[];
  };
  const optic = kinds.kinds.find((kind) => kind.name === "Optic")!;
  const created = (await invokeCommand("create_accessory", {
    input: {
      accessoryKindId: optic.id,
      make: input.make,
      model: input.model,
      status: "active",
      estimatedValue: input.estimatedValue ?? null,
      valueUpdatedOn: input.valueUpdatedOn ?? null,
      verifiedOn: input.verifiedOn ?? null,
      mountedOn: null,
    },
  })) as { id: number };
  return created.id;
}

/** The selection bar's status text, "" when it isn't shown (023 FR-007). */
export async function selectionStatus(): Promise<string> {
  return browser.execute(() =>
    (document.querySelector<HTMLElement>(".hd-selection-bar__text")?.textContent ?? "")
      .replace(/\s+/g, " ")
      .trim(),
  );
}

/** The selection box of the record named `name` ("Select <name>", 023
 * contracts/ui-review-dates.md §4), found through its label as the selection
 * names it. */
export async function selectionBox(name: string): Promise<WebdriverIO.Element> {
  const id = await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const label = [...document.querySelectorAll("label")].find(
          (l) => l.textContent?.trim() === `Select ${wanted}`,
        );
        return label?.htmlFor || false;
      }, name),
    { timeout: 5000, timeoutMsg: `no selection box for "${name}"` },
  );
  return $(`[id="${id}"]`).getElement();
}

/** Chooses `choice` in the Filter menu's `group` ("Value updated", "Last
 * verified"), whose choices can read alike (023 contracts/ui-review-dates.md §6). */
export async function filterBy(group: string, choice: string) {
  await openMenu('button[aria-haspopup="menu"][aria-label^="Filter"]');
  await browser.waitUntil(
    () =>
      browser.execute(
        (heading: string, text: string) => {
          const section = [
            ...document.querySelectorAll<HTMLElement>('[role="menu"] [role="group"]'),
          ].find((g) => {
            const id = g.getAttribute("aria-labelledby");
            return id !== null && document.getElementById(id)?.textContent?.trim() === heading;
          });
          const item = [
            ...(section?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? []),
          ].find((m) => (m.textContent ?? "").trim() === text);
          item?.click();
          return Boolean(item);
        },
        group,
        choice,
      ),
    { timeout: 5000, timeoutMsg: `no "${choice}" under "${group}" in the Filter menu` },
  );
  await settle();
}

/** The quiet lines under each listed record's name, in list order, as they
 * read on screen (a marked line's note for a screen reader left out). */
export async function listedLines(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll<HTMLElement>(".hd-row__names .hd-mountline")].map((p) => {
      const line = p.cloneNode(true) as HTMLElement;
      line.querySelectorAll(".hd-sr-only").forEach((note) => note.remove());
      return (line.textContent ?? "").trim();
    }),
  );
}

/** The listed date lines marked as past their period, with the note a screen
 * reader hears (039 FR-009). */
export async function overdueLines(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll<HTMLElement>(".hd-row__names .hd-mountline--overdue")].map((p) =>
      (p.textContent ?? "").trim(),
    ),
  );
}

/** Each labeled field's input box in the open dialog, rounded: the inputs of
 * one row share a top and a width and keep apart (023
 * contracts/ui-review-dates.md §3). */
export async function inputBoxes(
  labels: string[],
): Promise<({ top: number; left: number; right: number } | null)[]> {
  return browser.execute(
    (wanted: string[]) =>
      wanted.map((text) => {
        const label = [
          ...document.querySelectorAll<HTMLLabelElement>('[role="dialog"] label'),
        ].find((l) => l.textContent?.trim() === text);
        const box = label && document.getElementById(label.htmlFor)?.closest(".hd-input");
        if (!box) return null;
        const { top, left, right } = box.getBoundingClientRect();
        return { top: Math.round(top), left: Math.round(left), right: Math.round(right) };
      }),
    labels,
  );
}

/** The Changed tag a one-click action left in a title block cell's label, "" when
 * there is none (036 FR-013). */
export async function changedTag(label: string): Promise<string> {
  return browser.execute((wanted: string) => {
    const cell = [...document.querySelectorAll(".hd-titleblock__cell")].find(
      (c) =>
        c.querySelector("dt")?.firstChild?.textContent?.trim().toLowerCase() ===
        wanted.toLowerCase(),
    );
    return (cell?.querySelector("dt .hd-changed")?.textContent ?? "").trim();
  }, label);
}

/** What the audit bar says: its position ("2 of 3") and its status line. */
export async function auditBar(): Promise<{ position: string; status: string }> {
  return browser.execute(() => ({
    position: document.querySelector(".hd-audit-bar__position")?.textContent?.trim() ?? "",
    status: document.querySelector(".hd-audit-bar__result")?.textContent?.trim() ?? "",
  }));
}
