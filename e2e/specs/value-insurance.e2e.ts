import fs from "node:fs";
import path from "node:path";
import {
  $,
  $$,
  addFirearm,
  back,
  browser,
  choose,
  clickButton,
  expect,
  fill,
  listedNames,
  settle,
} from "../support/ui";
import { goTo, isButtonDisabled, openFirearm, policyCardText, selectOption } from "../support/ui";
import { titleBlock } from "../support/ui";
import { E2E_PASSPHRASE, chooseMenuItem, unlock, waitForChooser } from "../support/ui";
import { waitForCollection } from "../support/ui";
import { HANG, openListedBackup } from "../support/restore";
import { createDatabase, dialogHeightWhenOpened, switchDatabase, toggle } from "../support/ui";
import { createAccessory } from "../support/accessories";
import { addLocation, clickRowButton, locationRow, pickLocations } from "../support/locations";
import { invokeCommand } from "../support/ui";
import { clickEl, dropFiles, pressEscape, scratchDocuments, search } from "../support/ui";
import { resizeWindow, shot } from "../support/screenshots";
import { sidewaysOverflow, zoomTo } from "../support/zoom";
import {
  createDatedOptic,
  inputBoxes,
  openRecordNamed,
  shownDay,
  titleNote,
} from "../support/review";

/**
 * End-to-end coverage of 001 US3 (001 spec.md), driven against the real
 * built app through its embedded WebDriver server: one journey through
 * the story's scenarios, plus the policy form's field error. Coverage is
 * implicit: a firearm is scheduled on a policy with its own amount, or left
 * unscheduled and covered by the one blanket policy in force (001 FR-036). The
 * rules each scenario states (the over-limit total, expiry warnings, the
 * deletion choices, notes, Escape) are tested in Rust and Vitest, citing
 * their scenario; this spec keeps what needs the real app. See
 * e2e/support/ui.ts for why interactions go through page JS.
 */

/** A local calendar date `days` from today, as YYYY-MM-DD. */
function isoDaysFromNow(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() + days);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

interface NewPolicy {
  name: string;
  policyNumber: string;
  /** Blank for a schedule-only policy; a limit gives it unscheduled coverage. */
  unscheduledLimitDollars?: string;
  /** With unscheduled coverage: the limit per firearm or accessory (the
   * unscheduled limit unless given), and whether unattached accessories are
   * covered (they are unless given). */
  perRecordLimitDollars?: string;
  unattached?: "Covered" | "Not covered";
  /** With unscheduled coverage: the locations it applies at; every location
   * unless given (029 FR-007). */
  where?: string[];
  startDate: string;
  endDate: string;
}

/** Fills and submits the Add policy dialog. */
async function submitPolicy(opts: NewPolicy) {
  await goTo("Insurance");
  await clickButton("Add policy");
  await fill("Policy name", opts.name);
  await fill("Policy number", opts.policyNumber);
  await fill("Insurance company", "Acme Insurance");
  if (opts.unscheduledLimitDollars) {
    await toggle("This policy has unscheduled coverage");
    await fill("Unscheduled coverage limit", opts.unscheduledLimitDollars);
    await fill(
      "Limit per firearm or accessory",
      opts.perRecordLimitDollars ?? opts.unscheduledLimitDollars,
    );
    await choose("Separate");
    await choose(opts.unattached ?? "Covered");
    if (opts.where) {
      await choose("Only chosen locations");
      await pickLocations("Locations", opts.where);
    } else {
      await choose("Every location");
    }
  }
  await fill("Coverage starts", opts.startDate);
  await fill("Coverage ends", opts.endDate);
  await clickButton("Add policy");
}

async function addPolicy(opts: NewPolicy) {
  await submitPolicy(opts);
  await $(`article.hd-policy*=${opts.name}`).waitForExist();
  await goTo("Collection");
}

async function addFirearmWithValue(opts: {
  make: string;
  model: string;
  serial: string;
  valueDollars: string;
}) {
  await addFirearm({ ...opts, caliber: "9mm", type: "Handgun" });
}

/** Schedules the open record's firearm on a policy, or (with `null`) leaves it
 * unscheduled, from the record's Insurance panel. */
async function assignCoverage(opts: { policyName: string | null; amountDollars?: string }) {
  await clickButton((await $("button=Edit coverage").isExisting()) ? "Edit coverage" : "Assign");
  await selectOption("Policy", opts.policyName ?? "Not scheduled");
  if (opts.amountDollars) await fill("Scheduled amount", opts.amountDollars);
  await clickButton("Save coverage");
  await $('[role="dialog"]').waitForExist({ reverse: true });
  await settle();
}

/** The collection's total estimated value, in dollars, from the page header. */
async function collectionTotal(): Promise<number> {
  await goTo("Collection");
  const text = await $(".hd-page-sub").getText();
  const match = /\$([\d,]+(?:\.\d\d)?)/.exec(text);
  return Number(match![1].replace(/,/g, ""));
}

async function openCoverage(name: string) {
  await goTo("Collection");
  await openFirearm(name);
}

/** The error shown for the field labeled `label` in the open dialog: the
 * text of the element its `aria-describedby` names when it is `aria-invalid`,
 * or `null` when the field shows none. */
async function dialogFieldError(label: string): Promise<string | null> {
  return browser.execute((label: string) => {
    const labelEl = [...document.querySelectorAll('[role="dialog"] label')].find(
      (l) => l.textContent?.trim() === label,
    ) as HTMLLabelElement | undefined;
    const field = labelEl && document.getElementById(labelEl.htmlFor);
    if (!field || field.getAttribute("aria-invalid") !== "true") return null;
    for (const id of (field.getAttribute("aria-describedby") ?? "").split(" ")) {
      const el = document.getElementById(id);
      if (el?.classList.contains("hd-field__error")) return el.textContent?.trim() ?? "";
    }
    return null;
  }, label);
}

describe("001 US3 - Track Value and Insurance Coverage (was us3-value-insurance)", () => {
  // Each spec's session starts at the chooser with no databases (wdio.conf.ts).
  before(async () => {
    await createDatabase();
  });

  it("flags, covers and schedules firearms, keeps the total current, and moves them when their policy is deleted (001 US3-1 to US3-3, US3-5, US3-9, US3-11 and US3-13)", async () => {
    // 001 US3-1, US3-13: no blanket policy in force, so an unscheduled firearm is uninsured.
    await addFirearmWithValue({
      make: "InsE2EGlock",
      model: "19",
      serial: "INS-U-1",
      valueDollars: "500",
    });

    expect(await titleBlock("Coverage")).toBe("Uninsured");
    await expect($(".hd-coverage*=No unscheduled coverage is in force")).toExist();

    await goTo("Insurance");
    const gaps = await $("section*=Not covered").getText();
    expect(gaps).toContain("InsE2EGlock 19");

    // 001 US3-11, US3-13: a blanket policy covers it at once, without editing the firearm.
    await addPolicy({
      name: "InsE2E Blanket A",
      policyNumber: "A-1",
      unscheduledLimitDollars: "100000",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(365),
    });

    await openCoverage("InsE2EGlock 19");
    expect(await titleBlock("Coverage")).toBe("Covered");
    await expect($(".hd-coverage*=Covered by InsE2E Blanket A")).toExist();

    // A firearm added afterwards needs no assignment step either.
    await back();
    await addFirearmWithValue({
      make: "InsE2ESig",
      model: "P226",
      serial: "INS-B-1",
      valueDollars: "500",
    });
    expect(await titleBlock("Coverage")).toBe("Covered");

    // 001 US3-2 to US3-3: scheduled below its value it is under-insured, then clears.
    await addPolicy({
      name: "InsE2E Rider",
      policyNumber: "R-1",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(365),
    });
    await openCoverage("InsE2EGlock 19");
    await assignCoverage({ policyName: "InsE2E Rider", amountDollars: "300" });

    expect(await titleBlock("Coverage")).toBe("Under-insured");
    await expect($(".hd-coverage*=$200 short of its value")).toExist();
    await goTo("Insurance");
    expect(await policyCardText("InsE2E Rider")).toContain("$200 short");

    await openCoverage("InsE2EGlock 19");
    await assignCoverage({ policyName: "InsE2E Rider", amountDollars: "600" });

    expect(await titleBlock("Coverage")).toBe("Covered");
    await goTo("Insurance");
    expect(await policyCardText("InsE2E Rider")).not.toContain("short");

    // 001 US3-5: the collection total follows an add, an edit and a disposal.
    const before = await collectionTotal();

    await addFirearmWithValue({
      make: "InsE2ERuger",
      model: "10-22",
      serial: "INS-T-1",
      valueDollars: "200",
    });
    expect(await collectionTotal()).toBeCloseTo(before + 200, 2);

    await openFirearm("InsE2ERuger 10-22");
    await clickButton("Edit");
    await fill("Estimated replacement value", "300");
    await clickButton("Save changes");
    expect(await collectionTotal()).toBeCloseTo(before + 300, 2);

    await openFirearm("InsE2ERuger 10-22");
    await clickButton("Mark disposed");
    await choose("Sold");
    await fill("Transferred to", "Jane Doe");
    await fill("Date", "2025-01-01");
    await fill("Price received", "250");
    await clickButton("Mark as disposed");
    expect(await collectionTotal()).toBeCloseTo(before, 2);

    // 001 US3-9: deleting the Rider moves its firearm to another policy, which
    // the Insurance page and the firearm's record both show afterwards.
    await addPolicy({
      name: "InsE2E Rider Two",
      policyNumber: "R-2",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(200),
    });
    await goTo("Insurance");
    await expect($(".hd-page-sub*=estimated replacement value")).toExist();
    await clickInPolicyCard("InsE2E Rider", "Delete InsE2E Rider");
    await expect($('[role="alertdialog"]*=InsE2EGlock 19')).toExist();
    // Nothing can be deleted until the firearm has been dealt with.
    expect(await isButtonDisabled("Delete policy")).toBe(true);

    await choose("Move to another policy");
    await selectOption("Move to", "InsE2E Rider Two");
    await expect($('[role="alertdialog"]*=actually covers this firearm.')).toExist();
    await clickButton("Delete policy");
    await waitForPolicyGone("InsE2E Rider");

    // The firearm kept its $600 scheduled amount, now on the other policy.
    expect(await policyCardText("InsE2E Rider Two")).toContain("InsE2EGlock 19");
    await openCoverage("InsE2EGlock 19");
    expect(await titleBlock("Coverage")).toBe("Covered");
    await expect($(".hd-coverage*=$600")).toExist();
  });

  // InsurancePolicyForm's field error: the backend refuses an overlap and the
  // message lands on the Coverage starts field.
  it("blocks unscheduled coverage overlapping another policy's, naming it on the Coverage starts field (001 US3-12)", async () => {
    // Years away from the journey's policies, so the two never overlap.
    await addPolicy({
      name: "InsE2E Overlap Base",
      policyNumber: "OB-1",
      unscheduledLimitDollars: "50000",
      startDate: "2010-01-01",
      endDate: "2011-01-01",
    });

    await submitPolicy({
      name: "InsE2E Overlap New",
      policyNumber: "ON-1",
      unscheduledLimitDollars: "50000",
      startDate: "2010-06-01",
      endDate: "2012-01-01",
    });
    await $('[role="dialog"]*=InsE2E Overlap Base').waitForExist();
    expect(await dialogFieldError("Coverage starts")).toContain("InsE2E Overlap Base");
    // The add form holds input, so Cancel asks first (014 FR-021a).
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ timeout: 5000 });
    await clickButton("Discard");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await expect($("article.hd-policy*=InsE2E Overlap New")).not.toExist();
  });
});

describe("014 US3 - Save Only When There Is Something to Save", () => {
  // The firearm the journey above scheduled at $600.
  it("enables Save coverage only while the amount differs, and Enter saves nothing without a change (014 US3-1 to US3-4, US3-7)", async () => {
    await openCoverage("InsE2EGlock 19");
    await clickButton("Edit coverage");
    await $('[role="dialog"]').waitForExist();
    const save = await $('[role="dialog"] button[type="submit"]');
    expect(await save.getAttribute("aria-disabled")).toBe("true");
    expect(await save.getAttribute("title")).toBe("No changes to save");

    await fill("Scheduled amount", "700");
    await browser.waitUntil(async () => (await save.getAttribute("aria-disabled")) === null, {
      timeout: 5000,
      timeoutMsg: "Save coverage never became available",
    });
    expect(await $('[role="dialog"]').getText()).toContain("Changed");

    await fill("Scheduled amount", "600");
    await browser.waitUntil(async () => (await save.getAttribute("aria-disabled")) === "true", {
      timeout: 5000,
      timeoutMsg: "Save coverage stayed available with nothing to save",
    });
    // Enter in the field submits only through an enabled Save (#44).
    await browser.execute(() => {
      const field = document.querySelector<HTMLInputElement>('[role="dialog"] input[inputmode]');
      field?.focus();
      field?.form?.requestSubmit();
    });
    await settle();
    expect(await $('[role="dialog"]').isExisting()).toBe(true);

    // Nothing differs, so Cancel closes at once (014 US4-9).
    await clickButton("Cancel");
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });
});

describe("Issue #116 - Dialogs that load their content open at the size they keep", () => {
  before(async () => {
    // The journey above leaves its database open when the whole file runs.
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  // The Delete policy question is centered and lists what is scheduled under
  // the policy, which it reads after it appears: it moved by half of that.
  it("opens the Delete policy question as tall as it stays once what is scheduled is read (#116)", async () => {
    await goTo("Collection");
    await addFirearmWithValue({
      make: "InsE2EDialog",
      model: "116",
      serial: "INS-D-1",
      valueDollars: "500",
    });
    await back();
    await addPolicy({
      name: "InsE2E Dialog Rider",
      policyNumber: "D-1",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(365),
    });
    await openCoverage("InsE2EDialog 116");
    await assignCoverage({ policyName: "InsE2E Dialog Rider", amountDollars: "500" });
    await goTo("Insurance");

    const { first, settled } = await dialogHeightWhenOpened(
      () => clickInPolicyCard("InsE2E Dialog Rider", "Delete InsE2E Dialog Rider"),
      { slow: "get_policy_deletion_impact" },
    );

    expect(first).toBe(settled);
    await clickButton("Cancel");
  });
});

describe("Issue #270 - Going back to a record page returns to where it was scrolled", () => {
  before(async () => {
    // The journeys above leave their database open when the whole file runs.
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  /** Clicks the link button named `name` on the page. */
  async function followLink(name: string) {
    await browser.waitUntil(
      () =>
        browser.execute((wanted: string) => {
          const link = [...document.querySelectorAll<HTMLElement>("button.hd-link")].find((b) =>
            b.textContent?.includes(wanted),
          );
          link?.click();
          return Boolean(link);
        }, name),
      { timeout: 5000, timeoutMsg: `no link "${name}" on the page` },
    );
    await settle();
  }

  const scrollY = () => browser.execute(() => Math.round(window.scrollY));

  it("restores the firearm's scroll position after its record loads, by Escape and by a link back to it (#270)", async () => {
    await goTo("Collection");
    await addFirearmWithValue({
      make: "InsE2EScroll",
      model: "270",
      serial: "INS-S-1",
      valueDollars: "500",
    });
    await back();
    await addPolicy({
      name: "InsE2E Scroll Rider",
      policyNumber: "S-1",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(365),
    });
    await openCoverage("InsE2EScroll 270");
    await assignCoverage({ policyName: "InsE2E Scroll Rider", amountDollars: "500" });

    await browser.execute(() => window.scrollTo(0, document.documentElement.scrollHeight));
    await settle();
    const saved = await scrollY();
    expect(saved).toBeGreaterThan(100);

    // Escape goes back from the policy to the firearm, scrolled as it was left.
    await followLink("InsE2E Scroll Rider");
    await $("article.hd-policy*=InsE2E Scroll Rider").waitForExist();
    await browser.keys(["Escape"]);
    await $("#record-name*=InsE2EScroll").waitForExist();
    await settle();
    expect(await scrollY()).toBe(saved);

    // So does the policy's link to the firearm, already on the back trail (#120).
    await followLink("InsE2E Scroll Rider");
    await $("article.hd-policy*=InsE2E Scroll Rider").waitForExist();
    await followLink("InsE2EScroll 270");
    await $("#record-name*=InsE2EScroll").waitForExist();
    await settle();
    expect(await scrollY()).toBe(saved);
  });
});

describe("009 US2 - A Policy Name Means One Policy", () => {
  before(async () => {
    // The journeys above leave their database open when the whole file runs.
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  // 009 US2-1, 009 FR-007, 009 FR-008: the form's field error at Name, with
  // focus there, then a different name saves.
  it("refuses a policy renamed to another's name in other case and spaces, at the Name field, then saves a different name (009 US2-1)", async () => {
    const term = { startDate: "2020-01-01", endDate: isoDaysFromNow(365) };
    // Schedule-only, so the blanket-overlap rule has no say.
    await addPolicy({ name: "InsE2E Homeowners rider", policyNumber: "H-1", ...term });
    await addPolicy({ name: "InsE2E Collector schedule", policyNumber: "C-1", ...term });
    await goTo("Insurance");

    await clickInPolicyCard("InsE2E Collector schedule", "Edit");
    await fill("Policy name", " inse2e HOMEOWNERS rider ");
    await clickButton("Save changes");

    await browser.waitUntil(async () => (await dialogFieldError("Policy name")) !== null, {
      timeoutMsg: "the Policy name field shows no error",
    });
    expect(await dialogFieldError("Policy name")).toContain(
      "\u201cInsE2E Homeowners rider\u201d is already the name of another policy.",
    );
    expect(await focusedFieldLabel()).toBe("Policy name");
    expect(await dialogFieldError("Policy number")).toBeNull();
    expect(await policyNames()).toContain("InsE2E Collector schedule");

    await fill("Policy name", "InsE2E Collector schedule 2026");
    await clickButton("Save changes");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await waitForPolicyGone("InsE2E Collector schedule");
    expect(await policyNames()).toContain("InsE2E Collector schedule 2026");
    expect(await policyCardText("InsE2E Collector schedule 2026")).toContain("C-1");
  });
});

/** The exact names of the policy cards on the page. */
async function policyNames(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll(".hd-policy__name")].map((n) => n.textContent?.trim() ?? ""),
  );
}

/** The label text of the field that has focus in the open dialog, or `null`. */
async function focusedFieldLabel(): Promise<string | null> {
  return browser.execute(() => {
    const active = document.activeElement as HTMLElement | null;
    const dialog = document.querySelector('[role="dialog"]');
    if (!active?.id || !dialog?.contains(active)) return null;
    const label = [...dialog.querySelectorAll("label")].find((l) => l.htmlFor === active.id);
    return label?.textContent?.trim() ?? null;
  });
}

/** Waits for the policy card with exactly this name to leave the page.
 * (Substring selectors can't tell "InsE2E Rider" from "InsE2E Rider Old".) */
async function waitForPolicyGone(name: string) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string) =>
          ![...document.querySelectorAll(".hd-policy__name")].some(
            (n) => n.textContent?.trim() === wanted,
          ),
        name,
      ),
    { timeoutMsg: `the deleted policy "${name}" is still listed` },
  );
}

/** Clicks a button — by visible text or accessible name — inside the
 * policy card titled `policyName`. */
async function clickInPolicyCard(policyName: string, button: string) {
  const clicked = await browser.execute(
    (name: string, wanted: string) => {
      const card = [...document.querySelectorAll("article.hd-policy")].find(
        (a) => a.querySelector(".hd-policy__name")?.textContent?.trim() === name,
      );
      const target = [...(card?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find(
        (b) => b.textContent?.trim() === wanted || b.getAttribute("aria-label") === wanted,
      );
      target?.click();
      return Boolean(target);
    },
    policyName,
    button,
  );
  if (!clicked) throw new Error(`no "${button}" button on the ${policyName} card`);
  await settle();
}

/** The coverage overview's line on the records with no estimated value, or ""
 * when it isn't shown (020 FR-002). */
async function unvaluedLine(): Promise<string> {
  return browser.execute(
    () => document.querySelector(".hd-overview__unvalued")?.textContent?.trim() ?? "",
  );
}

/** Waits for the Insurance page's line to read `text` ("" for none): the
 * collection reloads after each change, then the page follows it. */
async function waitForUnvaluedLine(text: string) {
  await goTo("Insurance");
  await $(".hd-page-title=Insurance").waitForExist();
  await browser.waitUntil(async () => (await unvaluedLine()) === text, {
    timeoutMsg: `the no-value line never read "${text}" (it read "${await unvaluedLine()}")`,
  });
}

const UNVALUED_SECTION = 'section[aria-labelledby="unvalued-title"]';

/** The text of the "No estimated value" section, or "" when it isn't shown. */
async function unvaluedSection(): Promise<string> {
  return browser.execute(
    (selector: string) =>
      (document.querySelector<HTMLElement>(selector)?.innerText ?? "").replace(/\s+/g, " "),
    UNVALUED_SECTION,
  );
}

/** Opens the record named `name` from the "No estimated value" section. */
async function openUnvalued(name: string) {
  const clicked = await browser.execute(
    (selector: string, wanted: string) => {
      const button = [...document.querySelectorAll<HTMLElement>(`${selector} button`)].find(
        (b) => b.textContent?.trim() === wanted,
      );
      button?.click();
      return Boolean(button);
    },
    UNVALUED_SECTION,
    name,
  );
  if (!clicked) throw new Error(`no "${name}" under No estimated value`);
  await $("#record-name").waitForExist();
  await settle();
}

describe("020 US1 - See that the totals leave out records with no value", () => {
  before(async () => {
    // The journeys above leave their database open when the whole file runs.
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  it("counts and lists the current records with no estimated value, and follows each change (020 US1-1 to US1-4, US1-6)", async () => {
    // 020 US1-4: every record the stories above added has a value.
    await waitForUnvaluedLine("");
    expect(await unvaluedSection()).toBe("");

    // Setup: an accessory recorded through the backend, then a firearm through
    // the dialog, whose save reloads the collection.
    await createAccessory({
      kind: "Optic",
      make: "UnvE2E",
      model: "Scope",
      serialNumber: "UNV-A-1",
    });
    await goTo("Collection");
    await addFirearm({
      make: "UnvE2E",
      model: "Pistol",
      serial: "UNV-F-1",
      caliber: "9mm",
      type: "Handgun",
    });

    // 020 US1-1, US1-2: counted under the bar, and listed with their serials.
    await waitForUnvaluedLine(
      "1 firearm and 1 accessory have no estimated value, so these totals leave them out.",
    );
    const listed = await unvaluedSection();
    expect(listed).toContain("No estimated value");
    expect(listed).toContain("UnvE2E Pistol");
    expect(listed).toContain("UNV-F-1");
    expect(listed).toContain("UnvE2E Scope · Optic");
    expect(listed).toContain("UNV-A-1");

    // 020 US1-3, US1-6: a disposed firearm leaves the count and the list.
    await goTo("Collection");
    await openFirearm("UnvE2E Pistol");
    await clickButton("Mark disposed");
    await choose("Sold");
    await fill("Transferred to", "Jane Doe");
    await fill("Date", "2025-01-01");
    await fill("Price received", "250");
    await clickButton("Mark as disposed");
    await waitForUnvaluedLine("1 accessory has no estimated value, so these totals leave it out.");
    expect(await unvaluedSection()).not.toContain("UnvE2E Pistol");

    // 020 US1-2: the list links to the record; 020 US1-4, US1-6: once it has a
    // value, nothing about missing values is shown.
    await openUnvalued("UnvE2E Scope · Optic");
    expect(await $("#record-name").getText()).toContain("UnvE2E Scope");
    await clickButton("Edit");
    await fill("Estimated value", "50");
    await clickButton("Save");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await waitForUnvaluedLine("");
    expect(await unvaluedSection()).toBe("");
  });
});

describe("020 US2 - A record valued at $0 on purpose", () => {
  before(async () => {
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  it("neither counts nor lists an accessory valued at $0, and shows it as Valued at $0 (020 US2-1 to US2-3)", async () => {
    // Setup: the $0 accessory through the backend, then a valued firearm
    // through the dialog to reload the collection.
    await createAccessory({
      kind: "Sling",
      make: "UnvE2E",
      model: "Factory sling",
      estimatedValue: 0,
    });
    await goTo("Collection");
    await addFirearmWithValue({
      make: "UnvE2E",
      model: "Carbine",
      serial: "UNV-F-2",
      valueDollars: "300",
    });

    // 020 US2-1, US2-3: $0 is a value, so nothing is missing.
    await goTo("Insurance");
    await browser.waitUntil(async () => await $(".hd-overview").isExisting(), {
      timeoutMsg: "the coverage overview never showed",
    });
    expect(await unvaluedLine()).toBe("");
    expect(await unvaluedSection()).toBe("");

    // 020 US2-2: the Accessories list and the record say so.
    await goTo("Accessories");
    const row = await $(".hd-row*=Factory sling");
    await row.waitForExist();
    expect(await row.getText()).toContain("Valued at $0");
    expect(await row.getText()).not.toContain("No value set");
    await browser.execute(() =>
      [...document.querySelectorAll<HTMLElement>(".hd-row__name")]
        .find((b) => b.textContent?.includes("Factory sling"))!
        .click(),
    );
    await $("#record-name").waitForExist();
    await settle();
    await expect(
      $(".hd-coverage*=Valued at $0, so there's nothing to check coverage against."),
    ).toExist();
  });
});

describe("026 US1 - See What the Limit per Record Leaves Uncovered", () => {
  before(async () => {
    // A database of its own: only one unscheduled coverage can be in force.
    if (!(await $("button=Create a new database…").isExisting())) await switchDatabase();
    await createDatabase({ name: "Unscheduled limits" });
  });

  it("flags a record over the limit per record set in the form, and opens it from the policy card's warning line (026 US1-1, US1-8)", async () => {
    await addPolicy({
      name: "LimitE2E Home",
      policyNumber: "L-1",
      unscheduledLimitDollars: "15000",
      perRecordLimitDollars: "2500",
      unattached: "Not covered",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(365),
    });
    await addFirearmWithValue({
      make: "LimitE2E",
      model: "Rifle",
      serial: "LIM-1",
      valueDollars: "4000",
    });
    expect(await titleBlock("Coverage")).toBe("Under-insured");
    await expect($(".hd-coverage*=pays at most $2,500 for each firearm or accessory")).toExist();

    await goTo("Insurance");
    const line = await $("article.hd-policy .hd-policy__over button[aria-expanded]");
    await line.waitForExist();
    expect(await line.getAttribute("aria-expanded")).toBe("false");
    expect(await policyCardText("LimitE2E Home")).toContain("Over the $2,500 limit: 1 firearm");
    await clickEl("article.hd-policy .hd-policy__over button[aria-expanded]");
    expect(await line.getAttribute("aria-expanded")).toBe("true");
    expect(await policyCardText("LimitE2E Home")).toContain("$1,500");
    await shot("026-over-limit");

    await clickInPolicyCard("LimitE2E Home", "LimitE2E Rifle");
    await expect($("#record-name*=LimitE2E Rifle")).toExist();
  });
});

describe("026 US2 - Say Whether Unscheduled Coverage Includes Unattached Accessories", () => {
  it("shows a spare accessory uninsured until it is mounted on a firearm (026 US2-1, US2-2)", async () => {
    // The journey above left its coverage, which doesn't cover spares, in force.
    const optic = await createAccessory({
      kind: "Optic",
      make: "LimitE2E",
      model: "Spare",
      estimatedValue: 900,
    });
    // A save through the dialog reloads the collection.
    await goTo("Collection");
    await addFirearmWithValue({
      make: "LimitE2E",
      model: "Carbine",
      serial: "LIM-2",
      valueDollars: "1000",
    });
    await goTo("Accessories");
    const row = await $(".hd-row*=LimitE2E Spare");
    await row.waitForExist();
    expect(await row.getText()).toContain("Uninsured");
    await goTo("Insurance");
    expect(await $("section*=Not covered").getText()).toContain(
      "doesn't cover accessories that aren't mounted on a firearm",
    );

    const firearms = (await invokeCommand("list_firearms", { input: {} })) as {
      groups: { firearms: { id: number; model: string }[] }[];
    };
    const carbine = firearms.groups
      .flatMap((group) => group.firearms)
      .find((firearm) => firearm.model === "Carbine")!;
    await invokeCommand("mount_record", {
      input: {
        item: { kind: "accessory", id: optic },
        host: { kind: "firearm", id: carbine.id },
      },
    });
    await goTo("Collection");
    await addFirearmWithValue({
      make: "LimitE2E",
      model: "Reload",
      serial: "LIM-3",
      valueDollars: "100",
    });
    await goTo("Accessories");
    await browser.waitUntil(
      async () => (await $(".hd-row*=LimitE2E Spare").getText()).includes("Covered"),
      { timeoutMsg: "the mounted optic never showed Covered" },
    );
  });
});

// 024: the Insurance page's search, on two policies of its own beside
// whatever the stories above left.

/** The policy cards' names, in the order listed. */
const policyCards = () =>
  browser.execute(() =>
    [...document.querySelectorAll(".hd-policy__name")].map((n) => n.textContent?.trim() ?? ""),
  );

/** The Policies heading's count: "5", or "1 of 5" while searching. */
const policyCount = () =>
  browser.execute(
    () => document.querySelector("#policies-title .hd-section-title__count")?.textContent ?? "",
  );

const policySearch = () =>
  browser.execute(
    () => document.querySelector<HTMLInputElement>('input[type="search"]')?.value ?? null,
  );

async function waitForCards(expected: string[]) {
  await browser.waitUntil(
    async () => JSON.stringify(await policyCards()) === JSON.stringify(expected),
    {
      timeout: 10000,
      timeoutMsg: `the cards never became ${JSON.stringify(expected)}`,
    },
  );
}

const SEARCH_ALPHA = "SearchE2E Alpha";
const SEARCH_BETA = "SearchE2E Beta";

describe("024 US1 - Find a policy by its details", () => {
  before(async () => {
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
    for (const [name, policyNumber] of [
      [SEARCH_ALPHA, "QJX-4471"],
      [SEARCH_BETA, "WVK-9920"],
    ]) {
      await addPolicy({ name, policyNumber, startDate: "2020-01-01", endDate: "2099-01-01" });
    }
    await goTo("Insurance");
  });

  it('is reached with "/", lists the policy whose number matches, and clears with Escape (024 US1-1, US1-3, US1-4, US3-1, US3-2)', async () => {
    await $$(".hd-policy")[0].waitForExist();
    const all = await policyCards();
    const overview = () =>
      browser.execute(() => document.querySelector(".hd-overview")?.textContent ?? "");
    const totals = await overview();

    await browser.keys("/");
    await expect($('input[type="search"]')).toBeFocused();
    await search("x-447");
    await waitForCards([SEARCH_ALPHA]);
    expect(await policyCount()).toBe(`1 of ${all.length}`);
    await expect($(".hd-results-note*=1 policy matches")).toExist();
    expect(await overview()).toBe(totals);
    await shot("024-insurance-search");

    await search("no such policy");
    await waitForCards([]);
    await expect($(".hd-empty__text*=Search looks through every policy detail")).toExist();
    // The compact box must not keep .hd-empty's half-window min-height (which one wins
    // depends on the order the bundle emits the two stylesheets).
    expect(
      await browser.execute(
        () => getComputedStyle(document.querySelector(".hd-empty--compact")!).minHeight,
      ),
    ).toBe("0px");

    await pressEscape();
    await waitForCards(all);
    expect(await policySearch()).toBe("");
    expect(await policyCount()).toBe(`${all.length}`);
  });
});

describe("024 US2 - Find a policy by a document's name", () => {
  it("follows a document attached to a policy and then deleted (024 US2-1 to US2-3)", async () => {
    const all = await policyCards();
    await search("quillfeather");
    await waitForCards([]);
    await search("");
    await waitForCards(all);

    const dir = path.join(scratchDocuments(), "policy-search-drops");
    fs.mkdirSync(dir, { recursive: true });
    const letter = path.join(dir, "quillfeather appraisal.txt");
    fs.writeFileSync(letter, "An appraisal for the insurer.");
    await clickButton(SEARCH_BETA);
    await $(".hd-policy-page__grid .hd-record__side .hd-panel").waitForExist();
    await dropFiles([letter]);
    await $(".hd-doc__name=quillfeather appraisal.txt").waitForExist({
      timeout: 10000,
      timeoutMsg: "the dropped document was never attached",
    });

    await back();
    await search("quillfeather");
    await waitForCards([SEARCH_BETA]);

    await clickButton(SEARCH_BETA);
    await $(".hd-doc__name=quillfeather appraisal.txt").waitForExist();
    await clickEl('button[aria-label="Delete quillfeather appraisal.txt"]');
    await clickButton("Delete document");
    await $(".hd-doc__name=quillfeather appraisal.txt").waitForExist({ reverse: true });
    await back();
    await waitForCards([]);
  });
});

describe("024 US3 - The search behaves like the other two", () => {
  it("keeps the search while a listed policy is opened and left (024 US3-3)", async () => {
    await search("wvk-99");
    await waitForCards([SEARCH_BETA]);
    await clickButton(SEARCH_BETA);
    await $(".hd-policy-page__grid").waitForExist();
    await back();
    await waitForCards([SEARCH_BETA]);
    expect(await policySearch()).toBe("wvk-99");
    await search("");
  });
});

/** The form's value and date inputs sit level, equally wide and apart, at its
 * normal width and at the window's smallest (800px), where a label wraps. */
async function expectInputsLevel(valueLabel: string) {
  for (const width of [800, 1200]) {
    await resizeWindow(width, 800);
    const boxes = await inputBoxes([valueLabel, "Value updated", "Last verified"]);
    const [value, updated, verified] = boxes.map((box) => box!);
    expect([updated.top, verified.top]).toEqual([value.top, value.top]);
    expect(value.right).toBeLessThan(updated.left);
    expect(updated.right).toBeLessThan(verified.left);
    // Within a pixel of each other, as the rounded edges of equal columns are.
    for (const box of [updated, verified]) {
      expect(Math.abs(box.right - box.left - (value.right - value.left))).toBeLessThanOrEqual(1);
    }
  }
}

describe("023 US1 - See How Old a Value Is", () => {
  before(async () => {
    // The journeys above leave their database open when the whole file runs.
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  it("dates a value when it is set, confirmed or changed, and keeps an appraisal's day (023 US1-1, US1-3, US1-4, US1-7)", async () => {
    // 023 US1-1: a new firearm's value is dated today.
    await goTo("Collection");
    await addFirearm({
      make: "DateE2E",
      model: "Rifle",
      serial: "DT-F-1",
      caliber: ".308",
      type: "Rifle",
      valueDollars: "1200",
    });
    const today = await shownDay(isoDaysFromNow(0));
    expect(await titleNote("Replacement value")).toBe(`Updated ${today} Still current`);

    // 023 US1-3, US1-7: a changed amount fills in today, which an appraisal's
    // day can replace before saving.
    const appraisal = isoDaysFromNow(-30);
    await clickButton("Edit");
    await expectInputsLevel("Estimated replacement value");
    await fill("Estimated replacement value", "1300");
    expect(await $("aria/Value updated").getValue()).toBe(isoDaysFromNow(0));
    await fill("Value updated", appraisal);
    await clickButton("Save changes");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(await titleNote("Replacement value")).toBe(
      `Updated ${await shownDay(appraisal)} Still current`,
    );

    // 023 US1-4: Still current on a value last updated over a year ago.
    await createDatedOptic({
      make: "DateE2E",
      model: "Scope",
      estimatedValue: 400,
      valueUpdatedOn: isoDaysFromNow(-400),
    });
    await goTo("Accessories");
    await openRecordNamed("DateE2E Scope");
    expect(await titleNote("Replacement value")).toBe(
      `Updated ${await shownDay(isoDaysFromNow(-400))} Still current`,
    );
    await clickButton("Still current");
    await browser.waitUntil(
      async () => (await titleNote("Replacement value")) === `Updated ${today}`,
      { timeoutMsg: "Still current never dated the value today" },
    );
    await clickButton("Edit");
    await expectInputsLevel("Estimated value");
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });
});

describe("023 US2 - Find the Values Most in Need of a Fresh Look", () => {
  before(async () => {
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  it("says on the Insurance page how many values are older than the period (023 US2-3)", async () => {
    // Every value the journeys above set is dated within the year but this one.
    await createDatedOptic({
      make: "StaleE2E",
      model: "Optic",
      estimatedValue: 250,
      valueUpdatedOn: isoDaysFromNow(-800),
    });
    // A record added through the dialog reloads the collection.
    await goTo("Collection");
    await addFirearm({
      make: "StaleE2E",
      model: "Reload",
      serial: "ST-F-1",
      caliber: "9mm",
      type: "Handgun",
      valueDollars: "300",
    });
    await goTo("Insurance");
    await browser.waitUntil(
      async () =>
        (await staleLine()) ===
        "1 accessory has a value not updated in over a year, so these totals may be out of date.",
      { timeoutMsg: `the out-of-date line read "${await staleLine()}"` },
    );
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

describe("029 US2 - Insure Each Location with Its Own Unscheduled Coverage", () => {
  before(async () => {
    // A database of its own: every policy here applies at chosen locations.
    if (!(await $("button=Create a new database…").isExisting())) await switchDatabase();
    await createDatabase({ name: "Location coverage" });
  });

  it("covers a record by the policy at its location, and refuses to delete the only location of a policy (029 US2-1, US2-2, US2-4, FR-003, FR-008, FR-009)", async () => {
    await goTo("Locations");
    await addLocation("CovHome");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await addLocation("CovCabin");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    // Two policies in force on the same days, one at each location (029 FR-008).
    const dates = { startDate: "2020-01-01", endDate: isoDaysFromNow(365) };
    await addPolicy({
      name: "CovE2E Home",
      policyNumber: "C-1",
      unscheduledLimitDollars: "10000",
      where: ["CovHome"],
      ...dates,
    });
    await addPolicy({
      name: "CovE2E Cabin",
      policyNumber: "C-2",
      unscheduledLimitDollars: "10000",
      where: ["CovCabin"],
      ...dates,
    });
    await goTo("Locations");
    expect(await locationRow("CovHome")).toContain("CovE2E Home");
    expect(await locationRow("CovCabin")).toContain("CovE2E Cabin");

    // A firearm with no location has no coverage; moving it to a location gives it that one's (029 FR-009).
    await goTo("Collection");
    await addFirearmWithValue({
      make: "CovE2E",
      model: "Rifle",
      serial: "COV-1",
      valueDollars: "4000",
    });
    expect(await titleBlock("Coverage")).toBe("Uninsured");
    await clickButton("Edit");
    await selectOption("Storage location", "CovCabin");
    await clickButton("Save changes");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await browser.waitUntil(async () => (await titleBlock("Coverage")) === "Covered", {
      timeoutMsg: "moving the firearm to CovCabin didn't cover it",
    });
    await expect($(".hd-coverage*=CovE2E Cabin")).toExist();

    // CovCabin is the only place CovE2E Cabin applies, so it can't be deleted (029 FR-003).
    await goTo("Locations");
    await clickRowButton("CovCabin", "Delete CovCabin");
    await $('[role="alertdialog"]').waitForExist();
    await browser.waitUntil(
      async () => (await $('[role="alertdialog"]').getText()).includes("applies only at this"),
      { timeoutMsg: "the Delete question never named the policy" },
    );
    expect(await isButtonDisabled("Delete storage location")).toBe(true);
    await shot("029-delete-only-location");
    await clickButton("Cancel");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
  });
});

// 039 US2: a database of its own, since the summary's amounts are the whole
// collection's. Shapes, words and the other states are Vitest
// (CoverageSummary.test.tsx).
describe("039 US2 - A coverage summary at the top of the collection", () => {
  before(async () => {
    if (!(await $("button=Create a new database…").isExisting())) await switchDatabase();
    await createDatabase({ name: "Coverage summary" });
  });

  it("sums each coverage state over firearms and accessories, names a lapsing policy, ignores a search and opens Insurance (039 US2-1, US2-3, US2-4)", async () => {
    await createDatedOptic({ make: "SumE2E", model: "Optic", estimatedValue: 150 });
    // Schedule-only and ending soon: no unscheduled coverage, and one notice.
    await addPolicy({
      name: "SumE2E Rider",
      policyNumber: "S-1",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(10),
    });
    for (const [model, valueDollars, amountDollars] of [
      ["Covered", "1000", "1000"],
      ["Under", "600", "400"],
      ["Uninsured", "300", undefined],
    ] as const) {
      await goTo("Collection");
      await addFirearmWithValue({
        make: "SumE2E",
        model,
        serial: `SUM-${model}`,
        valueDollars,
      });
      if (amountDollars) await assignCoverage({ policyName: "SumE2E Rider", amountDollars });
    }
    await goTo("Collection");

    const legend = () =>
      browser.execute(() =>
        [...document.querySelectorAll(".hd-summary__legend li")].map((li) =>
          (li.textContent ?? "").replace(/\s+/g, " ").trim(),
        ),
      );
    const expected = [
      "Covered$1,0001 firearm",
      "Under-insured$200short1 firearm",
      "Uninsured$4501 firearm and 1 accessory",
    ];
    await browser.waitUntil(async () => (await legend()).join() === expected.join(), {
      timeoutMsg: `the legend read ${(await legend()).join()}`,
    });
    await expect($(".hd-summary__notice*=“SumE2E Rider” expires in 10 days")).toExist();

    await search("Under");
    await browser.waitUntil(async () => (await listedNames()).join() === "SumE2E Under");
    expect(await legend()).toEqual(expected);
    await search("");

    await clickButton("Review insurance");
    await expect($("h1=Insurance")).toBeDisplayed();
  });
});

// 033 FR-008: the longest amounts make the policy tables wider than a card gets
// where two or three share a row, or in the narrowest page.
describe("033 US3 - The Layout Holds at Every Zoom", () => {
  before(async () => {
    if (!(await $("button=Create a new database…").isExisting())) await switchDatabase();
    await createDatabase({ name: "Wide schedule" });
    await addPolicy({
      name: "WideE2E Schedule",
      policyNumber: "W-1",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(400),
    });
    await addPolicy({
      name: "WideE2E Blanket",
      policyNumber: "W-2",
      unscheduledLimitDollars: "99999999",
      perRecordLimitDollars: "1",
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(400),
    });
    // The long name squeezes the other columns, which mustn't break the short
    // shortfall's badge.
    for (const [model, valueDollars, amountDollars] of [
      ["Presentation", "99999999", "1"],
      ["Exhibition", "99999999", undefined],
      [
        "Grade Limited Edition Engraved Anniversary Presentation Special Issue",
        "99999999",
        "99999599",
      ],
    ] as const) {
      await goTo("Collection");
      await addFirearmWithValue({
        make: "Commemorative",
        model,
        serial: `LONG-SERIAL-00000000000000000001-${model.length}`,
        valueDollars,
      });
      if (amountDollars) {
        await assignCoverage({ policyName: "WideE2E Schedule", amountDollars });
      }
    }
  });
  after(async () => {
    await zoomTo(100);
    await resizeWindow(1200, 800);
  });

  it("keeps the policy tables of the longest amounts inside their cards (033 US3-1)", async () => {
    for (const policy of [null, "WideE2E Schedule", "WideE2E Blanket"]) {
      await zoomTo(100);
      await goTo("Insurance");
      if (policy) await clickEl(`button.hd-policy__open=${policy}`);
      if (policy !== "WideE2E Schedule") {
        await clickEl(".hd-policy__over button[aria-expanded]");
      }
      for (const [width, zoom] of [
        [1000, 100], // two cards to a row
        [1112, 100], // two, the status badge at its widest just short of four columns
        [1120, 100], // two, each just wide enough for four columns
        [1440, 100], // three
        [800, 200], // 400 CSS px
      ]) {
        await zoomTo(zoom);
        await resizeWindow(width, 800);
        const overhangs = await tableOverhangs();
        expect(overhangs.length).toBe(policy ? 1 : 2);
        for (const [, past] of overhangs) expect(past).toBeLessThan(0);
        expect(await sidewaysOverflow()).toEqual([]);
      }
      // At the default window size, "$400 short" stays on one line.
      await zoomTo(100);
      await resizeWindow(1200, 800);
      if (policy !== "WideE2E Blanket") {
        const height = await browser.execute(
          () =>
            [...document.querySelectorAll(".hd-mini-table__status .hd-badge")]
              .find((badge) => badge.textContent!.trim() === "$400 short")!
              .getBoundingClientRect().height,
        );
        expect(height).toBeLessThan(30);
      }
    }
  });

  it("wraps words with no space to break at inside their cards (033 US3-1)", async () => {
    const word = "Supercalifragilisticexpialidociousantidisestablishmentarian";
    // Listed in the schedule table, then over the blanket's limit per record.
    for (const [make, amountDollars] of [
      ["Unbroken", "1"],
      ["Loose", undefined],
    ] as const) {
      await goTo("Collection");
      await addFirearmWithValue({
        make,
        model: word,
        serial: `${word}${make}`,
        valueDollars: "99999999",
      });
      if (amountDollars) {
        await assignCoverage({ policyName: "WideE2E Schedule", amountDollars });
      }
    }
    // Lapsing soon, so the Collection's summary names it too.
    await addPolicy({
      name: `${word}Rider`,
      policyNumber: `${word}2`,
      startDate: "2020-01-01",
      endDate: isoDaysFromNow(20),
    });
    // The toast names a record too.
    await goTo("Collection");
    await zoomTo(200);
    await resizeWindow(800, 800); // 400 CSS px
    await addFirearmWithValue({
      make: "Toasted",
      model: word,
      serial: `${word}Toasted`,
      valueDollars: "1",
    });
    await expect($(".hd-toast*=Toasted")).toExist();
    const toast = await browser.execute(() => {
      const toast = [...document.querySelectorAll(".hd-toast")].find((each) =>
        each.textContent!.includes("Toasted"),
      )!;
      const box = toast.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(toast.querySelector("span")!);
      return {
        onScreen: box.left >= 0 && box.right <= document.documentElement.clientWidth,
        textInside: [...range.getClientRects()].every(
          (rect) => rect.left >= box.left && rect.right <= box.right,
        ),
        close: Math.round(toast.querySelector(".hd-toast__close")!.getBoundingClientRect().width),
      };
    });
    expect(toast).toEqual({ onScreen: true, textInside: true, close: 26 });
    // The toasts aren't what the rest of this measures.
    await browser.execute(() =>
      document.querySelectorAll<HTMLElement>(".hd-toast__close").forEach((b) => b.click()),
    );
    await $(".hd-toast").waitForExist({ reverse: true });
    await goTo("Insurance");
    await clickEl(".hd-policy__over button[aria-expanded=false]");
    for (const [width, zoom] of [
      [1000, 100],
      [1200, 100],
      [1440, 100],
      [800, 200], // 400 CSS px
    ]) {
      await zoomTo(zoom);
      await resizeWindow(width, 800);
      expect(await textPastItsBox()).toEqual([]);
      expect(await sidewaysOverflow()).toEqual([]);
    }
    await goTo("Collection");
    await expect($(".hd-summary__notice")).toExist();
    expect(await textPastItsBox()).toEqual([]);
    expect(await sidewaysOverflow()).toEqual([]);
  });

  it("keeps the Not covered list of the longest amounts inside the page (033 US3-1)", async () => {
    await goTo("Collection");
    await addFirearmWithValue({
      make: "Commemorative",
      model: "Unscheduled",
      serial: "LONG-SERIAL-000000000000000000000001",
      valueDollars: "99999999",
    });
    // Without the blanket, nothing takes it in.
    await goTo("Insurance");
    await clickInPolicyCard("WideE2E Blanket", "Delete WideE2E Blanket");
    await clickButton("Delete policy");
    await waitForPolicyGone("WideE2E Blanket");
    await zoomTo(200);
    await resizeWindow(800, 800); // 400 CSS px
    await expect($("li*=Commemorative Unscheduled")).toExist();
    expect(await sidewaysOverflow()).toEqual([]);
  });

  it("keeps ordinary words whole in the lists (033 US3-1)", async () => {
    await createAccessory({
      kind: "Optic",
      make: "Trijicon",
      model: "Commemorative Reflector",
      serialNumber: "A-1",
      estimatedValue: 99999999,
    });
    // A save through the dialog reloads the lists.
    await goTo("Collection");
    await addFirearmWithValue({
      make: "Commemorative",
      model: "Bicentennial",
      serial: "WORDS-1",
      valueDollars: "99999999",
    });
    // The longest word the Type column shows.
    await goTo("Collection");
    await addFirearm({
      make: "Typed",
      model: "Record",
      serial: "WORDS-2",
      caliber: "9mm",
      type: "Suppressor",
    });
    // 400 CSS px, the narrowest window, and ones with every column.
    for (const [width, percent] of [
      [800, 200],
      [800, 100],
      [920, 100], // the Type column's narrowest
      [950, 100],
      [1030, 100],
    ]) {
      await zoomTo(percent);
      await resizeWindow(width, 800);
      for (const screen of ["Collection", "Accessories"] as const) {
        await goTo(screen);
        await browser.waitUntil(async () => (await $$(".hd-row__name").length) > 0);
        const found = [await splitWords(), await textPastItsBox(), await sidewaysOverflow()];
        expect([screen, width, percent, ...found]).toEqual([screen, width, percent, [], [], []]);
      }
    }
  });
});

/** The words on the screen that are split over two lines; a line may end at a
 * hyphen or a slash. Serial numbers, and runs of 30 characters or more, are
 * unbroken strings, which may be split. */
function splitWords() {
  return browser.execute(() => {
    const found: string[] = [];
    const walker = document.createTreeWalker(document.querySelector("main")!, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const node = walker.currentNode;
      if (node.parentElement!.closest(".hd-sr-only, .hd-serial")) continue;
      for (const word of node.textContent!.matchAll(/[^\s/-]+/g)) {
        if (word[0].length >= 30) continue;
        const range = document.createRange();
        range.setStart(node, word.index);
        range.setEnd(node, word.index + word[0].length);
        const lines = [...range.getClientRects()].filter((r) => r.width > 1);
        if (new Set(lines.map((r) => Math.round(r.top))).size > 1) found.push(word[0]);
      }
    }
    return found;
  });
}

/** How far each policy table's content ends past its card, or past its
 * disclosure for the over-limit list; negative is inside. */
function tableOverhangs() {
  return browser.execute(() =>
    [...document.querySelectorAll("article.hd-policy table")].map((table) => {
      const box = table.closest(".hd-disclosure") ?? table.closest("article")!;
      const drawn = [table, ...table.querySelectorAll("*")].filter(
        (el) => !el.closest(".hd-sr-only, th:has(> .hd-sr-only)"),
      );
      const right = Math.max(...drawn.map((el) => el.getBoundingClientRect().right));
      return [
        table.classList.contains("hd-mini-table--scheduled") ? "sched" : "over",
        Math.round((right - box.getBoundingClientRect().right) * 10) / 10,
        Math.round(table.closest(".hd-policy__block")!.getBoundingClientRect().width),
      ] as const;
    }),
  );
}

/** Each element whose text draws past the right edge of its cell, list row,
 * disclosure, card or page, with how far. */
function textPastItsBox() {
  return browser.execute(() => {
    const found: string[] = [];
    const walker = document.createTreeWalker(document.querySelector("main")!, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const el = walker.currentNode.parentElement!;
      if (el.closest(".hd-sr-only")) continue;
      const box = el.closest("td, th, li, .hd-disclosure, article, .hd-summary, main")!;
      const range = document.createRange();
      range.selectNodeContents(walker.currentNode);
      const right = Math.max(0, ...[...range.getClientRects()].map((rect) => rect.right));
      const past = Math.round(right - box.getBoundingClientRect().right);
      if (past > 1) found.push(`${box.tagName} ${el.className || el.tagName} ${past}`);
    }
    return found;
  });
}

// 031 US4, US5: a policy deleted since the backup, restored from it.

const RESTORE_SCHEDULE = "Restore from a schedule-only policy";

/** A new database holding a schedule-only policy `policy`, with a firearm
 * scheduled on it for each of `firearms`. */
async function createScheduled(
  name: string,
  policy: string,
  firearms: { model: string; amountDollars: string }[],
) {
  await chooseMenuItem("button.hd-db-menu", "Lock now");
  await waitForChooser();
  await createDatabase({ folder: `${scratchDocuments()}/${name}`, name });
  await addPolicy({
    name: policy,
    policyNumber: RESTORE_SCHEDULE,
    startDate: "2020-01-01",
    endDate: isoDaysFromNow(365),
  });
  for (const [index, { model, amountDollars }] of firearms.entries()) {
    await addFirearmWithValue({
      make: "Restored",
      model,
      serial: `RS-${index + 1}`,
      valueDollars: "500",
    });
    await assignCoverage({ policyName: policy, amountDollars });
    await goTo("Collection");
  }
}

/** Locks, which makes the backup, and unlocks. */
async function makeBackup() {
  await chooseMenuItem("button.hd-db-menu", "Lock now");
  await waitForChooser();
  await unlock(E2E_PASSPHRASE);
  await waitForCollection();
}

async function deleteFirearm(name: string) {
  await openCoverage(name);
  await clickButton("Delete");
  await $('[role="alertdialog"]').waitForExist({ timeout: HANG });
  await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
  await waitForCollection();
}

/** Opens, from the Database menu, the list of what was deleted since the
 * backup. */
async function openDeleted() {
  await chooseMenuItem("button.hd-db-menu", "Restore records from a backup\u2026");
  await openListedBackup(1, E2E_PASSPHRASE, ".hd-restore-deleted");
}

/** Opens the first deleted record of the list's group `title`. */
async function openDeletedRecord(title: string) {
  await clickEl(`section[aria-label="${title}"] li button`);
  await $(".hd-restore-compare").waitForExist({ timeout: HANG });
}

/** Presses Restore and closes the dialog once the record is back. */
async function restoreAndClose() {
  await clickButton("Restore");
  await $('.hd-restore p[role="status"]').waitForExist({ timeout: HANG });
  await pressEscape();
  await $('[role="dialog"]').waitForExist({ reverse: true, timeout: HANG });
}

describe("031 US4 - Decide about a policy that is gone", () => {
  const policy = "Gone Rider";
  const firearm = "Restored One";

  before(async () => {
    await createScheduled("Policy gone", policy, [{ model: "One", amountDollars: "600" }]);
    await makeBackup();
    await deleteFirearm(firearm);
    await goTo("Insurance");
    await clickInPolicyCard(policy, `Delete ${policy}`);
    await clickButton("Delete policy");
    await waitForPolicyGone(policy);
  });

  async function openQuestion() {
    await openDeleted();
    await openDeletedRecord("Firearms");
    await $(".hd-restore-question").waitForExist({ timeout: HANG });
    // Neither answer is chosen for them, and Restore waits for one.
    expect(await $$(".hd-restore-question input:checked")).toBeElementsArrayOfSize(0);
    expect(await isButtonDisabled("Restore")).toBe(true);
  }

  it("brings the firearm back unscheduled when the policy is ignored (031 US4-1)", async () => {
    await openQuestion();
    await clickEl(".hd-restore-question label:nth-of-type(1) input");
    await restoreAndClose();

    await openCoverage(firearm);
    expect(await titleBlock("Coverage")).toBe("Uninsured");
    await goTo("Insurance");
    expect(await $(`article.hd-policy*=${policy}`).isExisting()).toBe(false);
  });

  it("brings back the policy too, with the firearm scheduled on it (031 US4-2)", async () => {
    await deleteFirearm(firearm);
    await openQuestion();
    await clickEl(".hd-restore-question label:nth-of-type(2) input");
    await restoreAndClose();

    await goTo("Insurance");
    expect(await policyCardText(policy)).toContain(firearm);
    await openCoverage(firearm);
    expect(await titleBlock("Coverage")).toBe("Covered");
    await expect($(".hd-coverage*=$600")).toExist();
  });
});

describe("031 US5 - Restore an insurance policy on its own", () => {
  const policy = "Back Again Rider";
  const letter = "rider schedule.txt";

  it("restores a deleted policy with its document, scheduling only the chosen records (031 US5-2, US5-3)", async () => {
    await createScheduled("Policy back", policy, [
      { model: "Chosen", amountDollars: "600" },
      { model: "Left", amountDollars: "700" },
    ]);
    const dir = path.join(scratchDocuments(), "restore-policy-drops");
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, letter), "The rider's schedule.");
    await goTo("Insurance");
    await clickButton(policy);
    await $(".hd-policy-page__grid .hd-record__side .hd-panel").waitForExist({ timeout: HANG });
    await dropFiles([path.join(dir, letter)]);
    await $(`.hd-doc__name=${letter}`).waitForExist({ timeout: HANG });
    await makeBackup();

    await goTo("Insurance");
    await clickInPolicyCard(policy, `Delete ${policy}`);
    await choose("Leave unscheduled");
    await toggle("2 firearms will lose their scheduled coverage");
    await clickButton("Delete policy");
    await waitForPolicyGone(policy);

    await openDeleted();
    await openDeletedRecord("Insurance policies");
    const offered = '[aria-label="Records it covered"] [role="checkbox"]';
    await $$(offered)[0].waitForExist({ timeout: HANG });
    expect(await $$(`${offered}[aria-checked="true"]`)).toBeElementsArrayOfSize(2);
    // Leave one out.
    await browser.execute(() => {
      const label = [
        ...document.querySelectorAll<HTMLLabelElement>('[aria-label="Records it covered"] label'),
      ].find((l) => l.textContent?.includes("Restored Left"))!;
      document.getElementById(label.htmlFor)!.click();
    });
    expect(await $$(`${offered}[aria-checked="true"]`)).toBeElementsArrayOfSize(1);
    await restoreAndClose();

    await goTo("Insurance");
    const card = await policyCardText(policy);
    expect(card).toContain("Restored Chosen");
    expect(card).not.toContain("Restored Left");
    await clickButton(policy);
    await $(`.hd-doc__name=${letter}`).waitForExist({ timeout: HANG });
    await openCoverage("Restored Chosen");
    await expect($(".hd-coverage*=$600")).toExist();
    await openCoverage("Restored Left");
    expect(await titleBlock("Coverage")).toBe("Uninsured");
  });
});
