import fs from "node:fs";
import path from "node:path";
import {
  $,
  addFirearm,
  back,
  browser,
  clickButton,
  clickEl,
  expect,
  fill,
  invokeFailure,
} from "../support/ui";
import { createDatabase, dialogHeightWhenOpened, invokeCommand, listedNames } from "../support/ui";
import {
  goTo,
  openFirearm,
  policyCardText,
  settle,
  switchDatabase,
  titleBlock,
} from "../support/ui";
import { chooseFolder, scratchDocuments, search } from "../support/ui";
import { answerPassphrase, E2E_PASSPHRASE } from "../support/ui";
import { RIFLE, createAccessory, mountedSectionShows } from "../support/accessories";
import { chooseExportFolder, chooseImportFiles, importFile, tally } from "../support/importExport";
import { saveBlankSpreadsheet } from "../support/importExport";
import { writeSheets, writeSheetsWorkbook } from "../support/spreadsheets";
import type { Cell } from "../support/spreadsheets";
import { logLines } from "../support/documentPreview";
import { expectWithinBudget } from "../support/budgets";
import { shot } from "../support/screenshots";
import { locationRow } from "../support/locations";
import { isoDaysFromNow, openRecordNamed, shownDay, titleNote } from "../support/review";

/**
 * End-to-end coverage of 001 US5's acceptance scenarios (001 spec.md),
 * driven against the real built app through its embedded WebDriver server.
 *
 * The folder and file are picked in the native choosers the backend opens,
 * which run outside the web view; an E2E build answers them from a queue the
 * spec fills (e2e/support/importExport.ts). See e2e/support/ui.ts for why
 * interactions go through page JS.
 */

/** The spreadsheet's columns, in order (001 contracts/spreadsheet-format.md). */
const COLUMNS = [
  "make",
  "model",
  "nickname",
  "serial_number",
  "no_serial_attested",
  "caliber",
  "firearm_type",
  "notes",
  "accessories",
  "status",
  "estimated_value",
  // 023 FR-020.
  "value_updated",
  "acquisition_type",
  "acquisition_source",
  "acquisition_date",
  "acquisition_price",
  "last_verified",
  "disposition_type",
  "disposition_recipient",
  "disposition_date",
  "disposition_price",
  "insurance_policy_name",
  "scheduled_coverage_amount",
  "barrel_length_in",
  "overall_length_in",
  "weight_oz",
  "capacity",
  "finish",
  "condition",
  "photo_filenames",
  // 029 FR-012.
  "storage_location",
];
const HEADER = COLUMNS.join(",");

/** One data row from named cells; every column not named is blank. */
function csvRow(cells: Record<string, string>): string {
  for (const name of Object.keys(cells)) {
    if (!COLUMNS.includes(name)) throw new Error(`unknown spreadsheet column ${name}`);
  }
  return COLUMNS.map((column) => cells[column] ?? "").join(",");
}

/** A whole import file: the header plus the given rows. */
function csvFile(...rows: string[]): string {
  return `${[HEADER, ...rows].join("\n")}\n`;
}

/** A valid Handgun row for a make/model/serial, with any extra cells. */
function firearmRow(
  make: string,
  model: string,
  serial: string,
  extra: Record<string, string> = {},
): string {
  return csvRow({
    make,
    model,
    serial_number: serial,
    no_serial_attested: "FALSE",
    caliber: "9mm",
    firearm_type: "Handgun",
    ...extra,
  });
}

describe("001 US5 - Export and Import Records (was us5-export-import)", () => {
  // Each spec's session starts at the chooser with no databases (wdio.conf.ts).
  before(async () => {
    await createDatabase();
  });

  let workDir: string;

  before(() => {
    // In the sandbox, which afterSession removes, not the system temp folder.
    workDir = fs.mkdtempSync(path.join(scratchDocuments(), "export-"));
  });

  it("exports the collection to a spreadsheet and photos folder (001 US5-1)", async () => {
    await addFirearm({
      make: "ExportE2EGlock",
      model: "19",
      caliber: "9mm",
      type: "Handgun",
      serial: "EXP-001",
    });
    await back();

    await clickButton("Export");
    await chooseExportFolder(workDir);
    await clickButton("Export");

    await $(".hd-outcome__headline*=Exported").waitForExist({
      timeout: 15000,
      timeoutMsg: "export never finished",
    });
    await expect($('[role="alert"]')).not.toExist();

    const files = fs.readdirSync(workDir);
    const spreadsheet = files.find((f) => f.endsWith(".csv"));
    expect(spreadsheet).toBeDefined();
    expect(fs.readFileSync(path.join(workDir, spreadsheet!), "utf-8")).toContain("ExportE2EGlock");
    expect(files.find((f) => f.endsWith("_photos"))).toBeDefined();

    await clickButton("Done");

    // 001 US5-2: the exported file imports again. Make it a different
    // firearm, so it is added, not matched, and drop the record ID, which a
    // match would otherwise be made by (006 FR-019).
    const exported = fs.readFileSync(path.join(workDir, spreadsheet!), "utf-8");
    const copyPath = path.join(workDir, "copy.csv");
    fs.writeFileSync(
      copyPath,
      exported
        .replace('"ExportE2EGlock","19","","EXP-001"', '"ExportE2EGlock","Copy","","EXP-002"')
        .replace(/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}/, ""),
    );
    await importFile(copyPath);
    expect(await tally("added")).toBe(1);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");
    await search("ExportE2EGlock");
    expect(await listedNames()).toContain("ExportE2EGlock Copy");

    // 001 US5-2 and US5-3: a prepared spreadsheet imports its good row, and
    // reports the failing one by table and row without discarding it.
    const preparedPath = path.join(workDir, "import-mixed.csv");
    fs.writeFileSync(
      preparedPath,
      csvFile(
        firearmRow("", "BadRow", "IMP-BAD", { estimated_value: "100.00" }),
        firearmRow("ImportE2ESig", "P226", "IMP-002", { estimated_value: "400.00" }),
      ),
    );
    await importFile(preparedPath);
    expect(await tally("added")).toBe(1);
    expect(await tally("failed")).toBe(1);
    await expect($(".hd-row-errors").$("li*=Firearms, row 2")).toExist();
    await clickButton("Done");
    await search("ImportE2ESig");
    expect(await listedNames()).toContain("ImportE2ESig P226");
    await search("");
  });

  // Code scanning alerts paths/cwe-73 on export_collection_stoppable and
  // add_document_from_path (amended 2026-11-19 to 001 FR-018, FR-019): the export writes
  // only to a folder, and the import reads only files, the user picked in the chooser
  // the backend opened, whatever the page names.
  it("exports only to a folder and imports only a file picked in the chooser (001 FR-018, FR-019)", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "not-picked-"));
    const spreadsheet = path.join(folder, "not-picked.csv");
    fs.writeFileSync(spreadsheet, csvFile(firearmRow("NotPickedE2E", "19", "NP-001")));

    const exported = await invokeFailure("export_collection", {
      input: { format: "csv", folderToken: folder, scope: "all" },
    });
    expect(exported).toMatchObject({ code: "VALIDATION_ERROR" });
    expect(fs.readdirSync(folder)).toEqual(["not-picked.csv"]);

    const imported = await invokeFailure("import_collection", {
      input: { fileTokens: [spreadsheet] },
    });
    expect(imported).toMatchObject({ code: "VALIDATION_ERROR" });
    await search("NotPickedE2E");
    expect(await listedNames()).toEqual([]);
    await search("");
  });

  it("asks in the native confirmation, naming the folder and the records, before an export to a folder that may be on another computer", async () => {
    // An E2E build takes this folder to be on a network share (sandbox.ts).
    const share = path.join(process.env.HOPLODEX_E2E_NETWORK_FOLDER!, "Exports");
    fs.mkdirSync(share, { recursive: true });
    const asked = logLines("HOPLODEX_E2E_CONSENT_LOG").length;

    await clickButton("Export");
    await chooseExportFolder(share);
    await clickButton("Export");

    // Answered "Export" by the E2E build (HOPLODEX_E2E_CONSENT), so it is written.
    await $(".hd-outcome__headline*=Exported").waitForExist({
      timeout: 15000,
      timeoutMsg: "export never finished",
    });
    const consent = logLines("HOPLODEX_E2E_CONSENT_LOG");
    expect(consent).toHaveLength(asked + 1);
    expect(consent.at(-1)).toContain("Export to a folder that may be on another computer?");
    expect(consent.at(-1)).toContain(`“${share}” may be on another computer.`);
    expect(consent.at(-1)).toMatch(/HoploDex will write \d+ records? there/);
    expect(fs.readdirSync(share).some((f) => f.endsWith(".csv"))).toBe(true);
    await clickButton("Done");

    // A folder on this computer asks nothing.
    await clickButton("Export");
    await chooseExportFolder(fs.mkdtempSync(path.join(scratchDocuments(), "local-")));
    await clickButton("Export");
    await $(".hd-outcome__headline*=Exported").waitForExist({ timeout: 15000 });
    expect(logLines("HOPLODEX_E2E_CONSENT_LOG")).toHaveLength(asked + 1);
    await clickButton("Done");
  });

  it("takes a new backup location only as a folder picked in the chooser", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "not-picked-"));
    const refused = await invokeFailure("update_backup_settings", {
      enabled: true,
      keepCount: 5,
      location: { kind: "chosen", token: folder },
    });
    expect(refused).toMatchObject({ code: "VALIDATION_ERROR" });
    const typed = await invokeFailure("update_backup_settings", {
      enabled: true,
      keepCount: 5,
      location: { kind: "custom", path: folder },
    });
    expect(typed).not.toBeNull();
  });

  // 008 US2 (008 spec.md FR-006 to FR-008; 008 contracts/ui.md §2).
  it("refuses a workbook over the import's limits and names it (008 US2, a refused file)", async () => {
    // Stands in for `import-samples/import-refused-too-many-sheets.xlsx`
    // (20 sheets; examples/human_seed.rs): this spec starts at a first run
    // with no seed, so it makes its own, with seventeen sheets, one more
    // than an import takes.
    const workbook = path.join(workDir, "too-many-sheets.xlsx");
    writeSheetsWorkbook(workbook, 17);

    await clickButton("Import");
    await chooseImportFiles(workbook);
    await clickButton("Import");

    const banner = await $('[role="alert"]');
    await banner.waitForExist({ timeout: 15000, timeoutMsg: "the refusal never appeared" });
    const text = await banner.getText();
    expect(text).toContain("too-many-sheets.xlsx");
    expect(text).toContain("more than 16 sheets. HoploDex imports at most 16 sheets per workbook.");
    // The dialog stays on the file step, ready for another file.
    await expect($('[role="dialog"]').$("button=Import")).toExist();
    await clickButton("Cancel");
  });

  it("stops reading a large file when asked, and imports nothing (008 US2, Stop reading)", async function () {
    // Three tries at most (expectWithinBudget).
    this.timeout(180000);
    // 25,000 rows, the most a table holds (028 FR-001), each with long notes and
    // accessories text within their 4,000-character limit, so every row is valid:
    // about 180 MB, under the 256 MB file limit, and slow enough to read that
    // the button can be pressed.
    const large = path.join(workDir, "large.csv");
    const long = { notes: "n".repeat(3600), accessories: "a".repeat(3600) };
    const fd = fs.openSync(large, "w");
    fs.writeSync(fd, `${HEADER}\n`);
    const batch = 1000;
    for (let start = 0; start < 25_000; start += batch) {
      let chunk = "";
      for (let i = start; i < start + batch; i += 1) {
        chunk += `${firearmRow("StopE2E", `M${i}`, `STOP-${i}`, long)}\n`;
      }
      fs.writeSync(fd, chunk);
    }
    fs.closeSync(fd);

    // Within a second is a budget; it has to stop within 15. Each try reads
    // the file again.
    await expectWithinBudget("008 US2: the reading stopped", 1000, async () => {
      await clickButton("Import");
      await chooseImportFiles(large);
      // The reading is one request in flight, so the app stays busy until it ends.
      await clickButton("Import", { settles: false });
      // The bar names the file and shows how much is read.
      await browser.waitUntil(
        async () => /Reading large\.csv… [1-9]\d*%/.test(await $(".hd-progress__label").getText()),
        { timeout: 15000, timeoutMsg: "the reading never showed a percentage" },
      );

      await clickButton("Stop reading", { settles: false });
      const stopped = Date.now();
      const banner = await $('[role="alert"]');
      await banner.waitForExist({ timeout: 15000, timeoutMsg: "the reading didn't stop" });
      const took = Date.now() - stopped;
      expect(await banner.getText()).toContain("The import was canceled. Nothing was imported.");
      await clickButton("Cancel");
      return took;
    });

    await search("StopE2E");
    expect(await listedNames()).toEqual([]);
    await search("");
  });
});

describe("Issue #116 - Export dialog shifts up a few pixels after it appears", () => {
  before(async () => {
    // The journey above leaves its database open when the whole file runs.
    if (await $("button=Create a new database…").isExisting()) await createDatabase();
  });

  // The dialog is centered and reads the export's counts and disclosure after
  // it appears. If those lengthened it then, it moved up by half the growth.
  for (const [name, term] of [
    ["the whole collection", ""],
    ["a search", "ExportE2E"],
  ] as const) {
    it(`opens as tall as it stays once its counts arrive, for ${name} (#116)`, async () => {
      await search(term);
      const { first, settled } = await dialogHeightWhenOpened(
        () => clickButton("Export", { settles: false }),
        { slow: "get_export_scope" },
      );
      expect(first).toBe(settled);
      await clickButton("Cancel");
      await search("");
    });
  }
});

// 015 (the blank import spreadsheet): saved from the Import dialog, imported
// untouched and filled in.

/** The database the 001 journey leaves open when the whole file runs, or a new one. */
async function openDatabase() {
  if (await $("button=Create a new database…").isExisting()) await createDatabase();
}

/** A data line for a template CSV file whose header line is `header`. */
function templateLine(header: string, cells: Record<string, string>): string {
  const columns = header.split(",");
  for (const name of Object.keys(cells)) {
    if (!columns.includes(name)) throw new Error(`the template has no ${name} column`);
  }
  return columns.map((column) => cells[column] ?? "").join(",");
}

const TEMPLATE = "hoplodex-import-template";

describe("015 US1 - Get a blank spreadsheet to fill in", () => {
  before(openDatabase);

  it("saves a workbook, then the CSV files, from the Import dialog, which stays open beneath (015 US1-1 to US1-5)", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "template-"));
    await clickButton("Import");
    await clickButton("Get a blank spreadsheet…");
    expect(await $('input[type="radio"][value="xlsx"]').isSelected()).toBe(true);
    await chooseExportFolder(folder);
    await clickButton("Save");
    await $(".hd-outcome__headline=Saved a blank spreadsheet.").waitForExist({ timeout: 15000 });
    const workbook = path.join(folder, `${TEMPLATE}.xlsx`);
    // By name: the path shown is the folder as Rust reached it (a link resolved on macOS).
    await expect($(`dd*=${TEMPLATE}.xlsx`)).toExist();
    expect(fs.existsSync(workbook)).toBe(true);
    await clickButton("Done");

    await clickButton("Get a blank spreadsheet…");
    await clickEl('input[type="radio"][value="csv"]');
    await chooseExportFolder(folder);
    await clickButton("Save");
    await $(".hd-outcome__headline=Saved a blank spreadsheet.").waitForExist({ timeout: 15000 });
    const firearms = path.join(folder, `${TEMPLATE}.csv`);
    const accessories = path.join(folder, `${TEMPLATE}-accessories.csv`);
    await expect($(`dd*=${TEMPLATE}-accessories.csv`)).toExist();
    expect(fs.readFileSync(firearms, "utf-8")).toMatch(
      /^"record_id","make","model",[^\n]*,"mounted_on","storage_location","label"\r?\n$/,
    );
    expect(fs.readFileSync(accessories, "utf-8")).toMatch(
      /^"record_id","kind","make",[^\n]*,"mounted_on","storage_location","label"\r?\n$/,
    );
    // 016 FR-001: and the policy table's file.
    await expect($(`dd*=${TEMPLATE}-policies.csv`)).toExist();
    expect(fs.readFileSync(path.join(folder, `${TEMPLATE}-policies.csv`), "utf-8")).toMatch(
      /^"record_id","name","policy_number",[^\n]*,"notes"\r?\n$/,
    );
    // 029 FR-012: and the storage locations table's.
    await expect($(`dd*=${TEMPLATE}-storage-locations.csv`)).toExist();
    expect(
      fs.readFileSync(path.join(folder, `${TEMPLATE}-storage-locations.csv`), "utf-8"),
    ).toMatch(/^"storage_location_name","storage_location_notes"\r?\n$/);
    await clickButton("Done");

    // 015 US1-5: the Import dialog is still open beneath it.
    await expect($('[role="dialog"]').$("button=Choose a file…")).toExist();
    await clickButton("Cancel");
  });

  // 015 FR-001: the blank spreadsheet's form is inside the Import dialog's in
  // React's tree, so its Save must not submit Import on the file chosen there.
  it("saving the blank spreadsheet with a file chosen for import leaves the Import dialog as it was (015 FR-001)", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "template-"));
    const chosen = path.join(folder, "chosen.csv");
    fs.writeFileSync(
      chosen,
      "make,model,serial_number,caliber,firearm_type\nNotImportedMake,N1,NI-1,9mm,Handgun\n",
    );
    await clickButton("Import");
    await chooseImportFiles(chosen);
    await clickButton("Get a blank spreadsheet…");
    await chooseExportFolder(folder);
    await clickButton("Save");
    await $(".hd-outcome__headline=Saved a blank spreadsheet.").waitForExist({ timeout: 15000 });
    await clickButton("Done");

    const dialog = $('[role="dialog"]');
    await expect(dialog.$(".hd-io-files__path*=chosen.csv")).toExist();
    expect(await $(".hd-tally").isExisting()).toBe(false);
    expect(await $('[role="alert"]').isExisting()).toBe(false);
    await clickButton("Cancel");
    await search("NotImportedMake");
    expect(await listedNames()).toEqual([]);
    await search("");
  });

  // 015 FR-007, FR-008: the folder is only ever the chooser's answer, and a
  // network folder is written without export's question, since nothing of the
  // collection is in the file.
  it("writes only to a folder picked in the chooser, and asks nothing before a network folder (015 FR-007, FR-008)", async () => {
    const notPicked = fs.mkdtempSync(path.join(scratchDocuments(), "not-picked-"));
    const refused = await invokeFailure("save_import_template", {
      input: { format: "csv", folderToken: notPicked },
    });
    expect(refused).toMatchObject({ code: "VALIDATION_ERROR" });
    expect(fs.readdirSync(notPicked)).toEqual([]);

    // An E2E build takes this folder to be on a network share (sandbox.ts).
    const share = path.join(process.env.HOPLODEX_E2E_NETWORK_FOLDER!, "Templates");
    fs.mkdirSync(share, { recursive: true });
    const asked = logLines("HOPLODEX_E2E_CONSENT_LOG").length;
    await saveBlankSpreadsheet(share, "xlsx");
    expect(fs.existsSync(path.join(share, `${TEMPLATE}.xlsx`))).toBe(true);
    expect(logLines("HOPLODEX_E2E_CONSENT_LOG")).toHaveLength(asked);
  });
});

describe("015 US2 - Import a filled-in template", () => {
  before(openDatabase);

  it("imports the CSV template untouched with nothing added, then filled with a firearm and an accessory mounted on it (015 US2-1, US2-2, US2-4)", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "template-"));
    await saveBlankSpreadsheet(folder, "csv");
    const firearms = path.join(folder, `${TEMPLATE}.csv`);
    const accessories = path.join(folder, `${TEMPLATE}-accessories.csv`);

    const importBoth = async () => {
      await clickButton("Import");
      await chooseImportFiles(firearms, accessories);
      await clickButton("Import");
      await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    };
    await importBoth();
    expect(await tally("added")).toBe(0);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");

    // A made-up identifier in the firearm's record_id and the accessory's mounted_on.
    const uid = "0b6c3a8e-1f2d-4c5b-9a7e-3d2f1e0c9b8a";
    const firearmHeader = fs.readFileSync(firearms, "utf-8").trim().replaceAll('"', "");
    const accessoryHeader = fs.readFileSync(accessories, "utf-8").trim().replaceAll('"', "");
    fs.appendFileSync(
      firearms,
      `${templateLine(firearmHeader, {
        record_id: uid,
        make: "TemplateE2EMake",
        model: "T1",
        serial_number: "TPL-001",
        caliber: "9mm",
        firearm_type: "Handgun",
      })}\n`,
    );
    fs.appendFileSync(
      accessories,
      `${templateLine(accessoryHeader, {
        kind: "Optic",
        make: "TemplateE2EOptic",
        model: "O1",
        mounted_on: uid,
      })}\n`,
    );
    await importBoth();
    expect(await tally("added")).toBe(2);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");

    await search("TemplateE2EMake");
    expect(await listedNames()).toEqual(["TemplateE2EMake T1"]);
    expect(await $("body").getText()).toContain("1 accessory mounted");
    await search("");
  });
});

describe("038 US1 - Mount a new accessory on a new firearm with a word", () => {
  before(openDatabase);

  it("mounts an accessory by a label with no record_id typed, and warns of a label no row has (038 US1-1, US2-1)", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "template-"));
    await saveBlankSpreadsheet(folder, "csv");
    const firearms = path.join(folder, `${TEMPLATE}.csv`);
    const accessories = path.join(folder, `${TEMPLATE}-accessories.csv`);
    const firearmHeader = fs.readFileSync(firearms, "utf-8").trim().replaceAll('"', "");
    const accessoryHeader = fs.readFileSync(accessories, "utf-8").trim().replaceAll('"', "");
    expect(firearmHeader.split(",").at(-1)).toBe("label");
    expect(accessoryHeader.split(",").at(-1)).toBe("label");
    fs.appendFileSync(
      firearms,
      `${templateLine(firearmHeader, {
        make: "LabelE2EMake",
        model: "L1",
        serial_number: "LBL-001",
        caliber: "9mm",
        firearm_type: "Handgun",
        label: "pistol1",
      })}\n`,
    );
    // Enough misspelled labels to make the report longer than the dialog.
    const misspelled = Array.from({ length: 12 }, (_, i) => [`O${i + 2}`, "pistl1"]);
    for (const [model, mountedOn] of [["O1", "pistol1"], ...misspelled]) {
      fs.appendFileSync(
        accessories,
        `${templateLine(accessoryHeader, {
          kind: "Optic",
          make: "LabelE2EOptic",
          model,
          mounted_on: mountedOn,
        })}\n`,
      );
    }

    await clickButton("Import");
    await chooseImportFiles(firearms, accessories);
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    expect(await tally("added")).toBe(14);
    expect(await tally("failed")).toBe(0);
    // The long report scrolls; it doesn't squeeze the counts.
    expect(
      await browser.execute(() => {
        const box = document.querySelector(".hd-tally")!;
        return box.scrollHeight - box.clientHeight;
      }),
    ).toBeLessThanOrEqual(1);
    expect(await $("body").getText()).toContain(
      "Mounted on pistl1: it isn't a record ID, and no row of this import has this label.",
    );
    await clickButton("Done");

    await search("LabelE2EMake");
    expect(await listedNames()).toEqual(["LabelE2EMake L1"]);
    expect(await $("body").getText()).toContain("1 accessory mounted");
    await search("");
  });
});

describe("015 US3 - Guidance that is never imported", () => {
  before(openDatabase);

  it("imports the workbook template, notes and all, with nothing added or failed (015 US3-2)", async () => {
    const folder = fs.mkdtempSync(path.join(scratchDocuments(), "template-"));
    await saveBlankSpreadsheet(folder, "xlsx");

    await importFile(path.join(folder, `${TEMPLATE}.xlsx`));
    expect(await tally("added")).toBe(0);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");
  });
});

// ── Feature 018: dates and sheets on import ─────────────────────────────────

/** The firearm columns the 018 journeys fill; import reads columns by header,
 * so the rest may be left out. */
const DATE_FIREARM_HEADER = [
  "make",
  "model",
  "serial_number",
  "no_serial_attested",
  "caliber",
  "firearm_type",
  "status",
  "acquisition_date",
  "disposition_type",
  "disposition_recipient",
  "disposition_date",
  "registered_as",
  "registration_approved",
];
const DATE_ACCESSORY_HEADER = [
  "kind",
  "make",
  "model",
  "status",
  "acquisition_date",
  "disposition_type",
  "disposition_recipient",
  "disposition_date",
];

/** A disposed, registered firearm row of the 018 header with these dates. */
function datedFirearm(
  make: string,
  serial: string,
  [acquired, disposed, approved]: Cell[],
): Cell[] {
  return [
    make,
    "D",
    serial,
    "FALSE",
    "9mm",
    "Handgun",
    "disposed",
    acquired,
    "sold",
    "Sam",
    disposed,
    "Suppressor",
    approved,
  ];
}

/** A disposed accessory row of the 018 header with these dates. */
function datedAccessory(make: string, [acquired, disposed]: Cell[]): Cell[] {
  return ["Optic", make, "M", "disposed", acquired, "sold", "Sam", disposed];
}

/** Every exported row, firearms and accessories, by its make, as header → cell. */
async function exportedByMake(workDir: string): Promise<Map<string, Record<string, string>>> {
  const folder = fs.mkdtempSync(path.join(workDir, "out-"));
  await clickButton("Export");
  await chooseExportFolder(folder);
  await clickButton("Export");
  await $(".hd-outcome__headline*=Exported").waitForExist({
    timeout: 15000,
    timeoutMsg: "export never finished",
  });
  await clickButton("Done");
  const rows = new Map<string, Record<string, string>>();
  for (const file of fs.readdirSync(folder).filter((f) => f.endsWith(".csv"))) {
    // Every field is quoted, and the 018 rows hold no quote, so a plain split reads them.
    const [header, ...lines] = fs.readFileSync(path.join(folder, file), "utf-8").trim().split("\n");
    const names = header.slice(1, -1).split('","');
    for (const line of lines.filter((l) => l.includes("E2E018"))) {
      const cells = line.slice(1, -1).split('","');
      const row = Object.fromEntries(names.map((name, i) => [name, cells[i] ?? ""]));
      rows.set(row.make, row);
    }
  }
  return rows;
}

/** The report's section with `heading`, as its list items' texts. */
async function sectionItems(heading: string): Promise<string[]> {
  return browser.execute((wanted: string) => {
    const section = [...document.querySelectorAll(".hd-io-section")].find(
      (s) => s.querySelector("h3")?.textContent?.trim() === wanted,
    );
    return [...(section?.querySelectorAll("li") ?? [])].map((li) =>
      (li.textContent ?? "").replace(/\s+/g, " ").trim(),
    );
  }, heading);
}

function csvOf(header: string[], rows: Cell[][]): string {
  return `${[header, ...rows].map((row) => row.join(",")).join("\n")}\n`;
}

let datesWorkDir: string;

async function openDatesDatabase() {
  // The journeys above leave their database open when the whole file runs.
  if (await $("button=Create a new database…").isExisting()) await createDatabase();
  datesWorkDir ??= fs.mkdtempSync(path.join(scratchDocuments(), "dates-"));
}

describe("018 US1 - Dates Typed into a Spreadsheet Program Import as Dates", () => {
  before(openDatesDatabase);

  it("imports the day each date cell holds, in every date column of both tables (018 US1-1, US1-2, US1-5)", async () => {
    const workbook = path.join(datesWorkDir, "date-cells.xlsx");
    writeSheets(workbook, [
      {
        name: "Firearms",
        rows: [
          DATE_FIREARM_HEADER,
          datedFirearm("E2E018Cell", "E018-1", [
            { date: [2024, 3, 1], format: "m/d/yyyy" },
            { date: [2024, 6, 15], format: "d-mmm-yy" },
            { date: [2024, 5, 2], format: "m/d/yyyy" },
          ]),
        ],
      },
      {
        name: "Accessories",
        rows: [
          DATE_ACCESSORY_HEADER,
          datedAccessory("E2E018CellOptic", [
            { date: [2022, 2, 28], format: "d-mmm-yy" },
            { date: [2024, 10, 1], format: "m/d/yyyy" },
          ]),
        ],
      },
    ]);

    await importFile(workbook);
    expect(await tally("added")).toBe(2);
    expect(await tally("failed")).toBe(0);
    await expect($("h3=Warnings")).not.toExist();
    await clickButton("Done");

    const exported = await exportedByMake(datesWorkDir);
    const firearm = exported.get("E2E018Cell")!;
    expect([
      firearm.acquisition_date,
      firearm.disposition_date,
      firearm.registration_approved,
    ]).toEqual(["2024-03-01", "2024-06-15", "2024-05-02"]);
    const optic = exported.get("E2E018CellOptic")!;
    expect([optic.acquisition_date, optic.disposition_date]).toEqual(["2022-02-28", "2024-10-01"]);
  });
});

describe("018 US2 - A Workbook with Other Sheets Still Imports", () => {
  before(openDatesDatabase);

  it("imports the table and names the sheet it skipped, not the empty one (018 US2-1, US2-2, US2-7)", async () => {
    const workbook = path.join(datesWorkDir, "with-notes.xlsx");
    writeSheets(workbook, [
      { name: "Notes", rows: [["Notes"], ["Bought at the spring show"]] },
      {
        name: "Firearms",
        rows: [
          DATE_FIREARM_HEADER.slice(0, 7),
          ["E2E018Sheets", "S", "E018-2", "FALSE", "9mm", "Handgun", "active"],
        ],
      },
      { name: "Empty", rows: [] },
    ]);

    await importFile(workbook);
    expect(await tally("added")).toBe(1);
    expect(await tally("failed")).toBe(0);
    expect(await sectionItems("Sheets that weren’t imported")).toEqual([
      "with-notes.xlsx, sheet “Notes”Its header has no firearm_type, kind, policy_number or storage_location_name column.",
    ]);
    await expect($(".hd-sr-only*=1 sheet wasn’t imported.")).toExist();
    await clickButton("Done");
  });
});

describe("018 US3 - Dates Written Out in Other Ways Import", () => {
  before(openDatesDatabase);

  it("imports each written form in every date column of both tables (018 US3-1)", async () => {
    const firearms = path.join(datesWorkDir, "written-firearms.csv");
    fs.writeFileSync(
      firearms,
      csvOf(DATE_FIREARM_HEADER, [
        datedFirearm("E2E018Written1", "E018-3", ["2024/03/01", "1 March 2024", "Mar 1 2024"]),
        datedFirearm("E2E018Written2", "E018-4", ["2024.3.1", "1-Mar-2024", "March 1 2024"]),
      ]),
    );
    const accessories = path.join(datesWorkDir, "written-accessories.csv");
    fs.writeFileSync(
      accessories,
      csvOf(DATE_ACCESSORY_HEADER, [
        datedAccessory("E2E018WrittenOptic", ["13/04/2024", "04/13/2024"]),
      ]),
    );

    await clickButton("Import");
    await chooseImportFiles(firearms, accessories);
    await clickButton("Import");
    await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
    expect(await tally("added")).toBe(3);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");

    const exported = await exportedByMake(datesWorkDir);
    for (const make of ["E2E018Written1", "E2E018Written2"]) {
      const row = exported.get(make)!;
      expect([row.acquisition_date, row.disposition_date, row.registration_approved]).toEqual([
        "2024-03-01",
        "2024-03-01",
        "2024-03-01",
      ]);
    }
    const optic = exported.get("E2E018WrittenOptic")!;
    expect([optic.acquisition_date, optic.disposition_date]).toEqual(["2024-04-13", "2024-04-13"]);
  });
});

describe("018 US4 - An Ambiguous Written Date Is Never Guessed Silently", () => {
  before(openDatesDatabase);

  it("fails an ambiguous date and a two-digit year, saying what to write (018 US4-1, FR-006a)", async () => {
    const file = path.join(datesWorkDir, "ambiguous.csv");
    fs.writeFileSync(
      file,
      csvOf(DATE_FIREARM_HEADER.slice(0, 8), [
        ["E2E018Ambiguous", "A", "E018-5", "FALSE", "9mm", "Handgun", "active", "03/04/2024"],
        ["E2E018Short", "A", "E018-6", "FALSE", "9mm", "Handgun", "active", "3/1/24"],
      ]),
    );

    await importFile(file);
    expect(await tally("added")).toBe(0);
    expect(await tally("failed")).toBe(2);
    expect(await sectionItems("Rows that couldn’t be imported")).toEqual([
      "Firearms, row 2acquisition_date: 03/04/2024 could be 3 April 2024 or March 4, 2024. Write it as 2024-04-03 or 2024-03-04.",
      "Firearms, row 3acquisition_date: 3/1/24 has a two-digit year. Write the year in full, as in 2024-03-01.",
    ]);
    await clickButton("Done");
  });
});

// --- 016: insurance policies through the spreadsheet ----------------------------------------

/** The policy table's columns that import reads, in export order (016
 * contracts/spreadsheet-format.md). */
const POLICY_COLUMNS = [
  "record_id",
  "name",
  "policy_number",
  "insurance_company",
  "unscheduled_coverage_limit",
  "limit_per_firearm_or_accessory",
  "mounted_accessories_share_limit",
  "covers_unattached_accessories",
  "covers_every_storage_location",
  "covered_storage_locations",
  "effective_start_date",
  "effective_end_date",
  "company_contact",
  "agent_name",
  "agent_contact",
  "notes",
];

/** A policy table: the header, then one row per named-cells object. */
function policyCsv(...rows: Record<string, string>[]): string {
  const line = (cells: Record<string, string>) =>
    POLICY_COLUMNS.map((column) => cells[column] ?? "").join(",");
  return `${[POLICY_COLUMNS.join(","), ...rows.map(line)].join("\n")}\n`;
}

/** A complete schedule-only policy row named `name`, with any extra cells. */
function policyRow(name: string, extra: Record<string, string> = {}): Record<string, string> {
  return {
    name,
    policy_number: `${name.replace(/\s+/g, "-")}-1`,
    insurance_company: "Acme Insurance",
    effective_start_date: "2020-01-01",
    effective_end_date: "2099-01-01",
    // 026: unscheduled coverage takes its three settings with it.
    ...(extra.unscheduled_coverage_limit && {
      limit_per_firearm_or_accessory: extra.unscheduled_coverage_limit,
      mounted_accessories_share_limit: "FALSE",
      covers_unattached_accessories: "TRUE",
      // 029 FR-012: and where it applies.
      covers_every_storage_location: "TRUE",
    }),
    ...extra,
  };
}

/** Leaves whatever is open for a new, empty database named `name`. */
async function freshDatabase(name: string) {
  if (!(await $("button=Create a new database…").isExisting())) await switchDatabase();
  await createDatabase({ name });
}

/** Imports `files`, picked together, and waits for the tally. */
async function importFiles(...files: string[]) {
  await clickButton("Import");
  await chooseImportFiles(...files);
  await clickButton("Import");
  await $(".hd-tally").waitForExist({ timeout: 15000, timeoutMsg: "import never finished" });
}

/** The choices offered on the conflict row at `place` ("Policies, row 2"). */
async function choicesFor(place: string): Promise<string[]> {
  return browser.execute((wanted: string) => {
    const row = [...document.querySelectorAll(".hd-conflicts tbody tr")].find(
      (r) => r.querySelector("td")?.textContent?.trim() === wanted,
    );
    return [...(row?.querySelectorAll(".hd-segmented__face") ?? [])].map(
      (face) => face.textContent?.trim() ?? "",
    );
  }, place);
}

/** The place ("Policies, row 3") of the conflict row naming `name`. */
async function placeOf(name: string): Promise<string> {
  const place = await browser.execute((wanted: string) => {
    const row = [...document.querySelectorAll(".hd-conflicts tbody tr")].find(
      (r) => r.querySelector(".hd-conflicts__name")?.textContent?.trim() === wanted,
    );
    return row?.querySelector("td")?.textContent?.trim() ?? null;
  }, name);
  if (!place) throw new Error(`no conflict row names ${name}`);
  return place;
}

/** Picks `choice` on the conflict row at `place`. */
async function decide(place: string, choice: string) {
  const picked = await browser.execute(
    (wanted: string, label: string) => {
      const row = [...document.querySelectorAll(".hd-conflicts tbody tr")].find(
        (r) => r.querySelector("td")?.textContent?.trim() === wanted,
      );
      const input = [...(row?.querySelectorAll('input[type="radio"]') ?? [])].find(
        (radio) =>
          radio.closest("label")?.querySelector(".hd-segmented__face")?.textContent?.trim() ===
          label,
      ) as HTMLInputElement | undefined;
      input?.click();
      return Boolean(input);
    },
    place,
    choice,
  );
  if (!picked) throw new Error(`no "${choice}" on ${place}`);
  await settle();
}

// 016 US1 leaves its target database open with what it imported, and 016 US2 brings
// the export's policy file back into it.
let policyWorkDir: string;
let policyExport: string[];

describe("016 US1 - Move a Collection With Its Policies", () => {
  before(async () => {
    policyWorkDir = fs.mkdtempSync(path.join(scratchDocuments(), "policies-"));
    const workDir = policyWorkDir;
    await freshDatabase("Policy source");
    const policies = path.join(workDir, "policies.csv");
    fs.writeFileSync(
      policies,
      policyCsv(
        policyRow("PolE2E Blanket", {
          unscheduled_coverage_limit: "5000",
          limit_per_firearm_or_accessory: "2500",
          mounted_accessories_share_limit: "TRUE",
        }),
        policyRow("PolE2E Rider", { agent_contact: "agent@example.com" }),
      ),
    );
    const firearms = path.join(workDir, "firearms.csv");
    fs.writeFileSync(
      firearms,
      csvFile(
        firearmRow("PolE2EGlock", "19", "POL-001", {
          insurance_policy_name: "PolE2E Rider",
          scheduled_coverage_amount: "800",
        }),
      ),
    );
    await importFiles(firearms, policies);
    expect(await tally("added")).toBe(3);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");
  });

  it("exports the policies as a third CSV file and imports all three into an empty database (016 US1-2, US1-3)", async () => {
    const out = fs.mkdtempSync(path.join(policyWorkDir, "out-"));
    await clickButton("Export");
    await chooseExportFolder(out);
    await clickButton("Export");
    await $(".hd-outcome__headline*=Exported").waitForExist({
      timeout: 15000,
      timeoutMsg: "export never finished",
    });
    await expect($(".hd-outcome__headline*=2 insurance policies")).toExist();
    await expect($(".hd-paths").$("dt=Policies")).toExist();
    // Saved only in a run with --screenshots (025 contracts/ui.md).
    await shot("025-export-result");
    await clickButton("Done");

    const files = fs.readdirSync(out);
    const policyFile = files.find((f) => f.endsWith("-policies.csv"));
    expect(policyFile).toBeDefined();
    policyExport = files.filter((f) => f.endsWith(".csv")).map((f) => path.join(out, f));
    expect(policyExport).toHaveLength(2);

    await freshDatabase("Policy target");
    await importFiles(...policyExport);
    expect(await tally("added")).toBe(3);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");

    await goTo("Insurance");
    expect(await policyCardText("PolE2E Rider")).toContain("PolE2EGlock 19");
    expect(await policyCardText("PolE2E Rider")).toContain("agent@example.com");
    expect(await policyCardText("PolE2E Blanket")).toContain("PolE2E-Blanket-1");
    // 026 US3-1: its settings came through the export and the import.
    expect(await policyCardText("PolE2E Blanket")).toMatch(
      /paying at most \$2,500 for each\.\s+A firearm and its mounted accessories count together\./,
    );
    await goTo("Collection");
    await openFirearm("PolE2EGlock 19");
    await expect($(".hd-coverage*=PolE2E Rider")).toExist();
    await back();
  });
});

describe("016 US2 - Bring Edited Policies Back", () => {
  it("asks to keep or replace each matching policy row, and replaces one (016 US2-1, US2-3, US2-6)", async () => {
    const policyFile = policyExport.find((f) => f.endsWith("-policies.csv"))!;
    const edited = path.join(policyWorkDir, "edited-policies.csv");
    fs.writeFileSync(
      edited,
      fs.readFileSync(policyFile, "utf-8").replace("agent@example.com", "new-agent@example.com"),
    );

    await importFiles(edited);
    expect(await tally("added")).toBe(0);
    expect(await tally("need a decision")).toBe(2);
    for (const place of ["Policies, row 2", "Policies, row 3"]) {
      expect(await choicesFor(place)).toEqual(["Keep existing", "Replace existing"]);
    }
    // Saved only in a run with --screenshots (016 contracts/ui.md §3).
    await shot("016-import-policy-conflicts", { fullPage: true });
    const riderRow = await placeOf("PolE2E Rider");
    const blanketRow = riderRow === "Policies, row 2" ? "Policies, row 3" : "Policies, row 2";
    await decide(riderRow, "Replace existing");
    await decide(blanketRow, "Keep existing");
    await clickButton("Apply decisions");
    const confirm = await $('[role="alertdialog"]');
    await confirm.waitForExist();
    await expect(confirm.$("h2*=Replace 1 insurance policy?")).toExist();
    await shot("025-replace-policy-confirm");
    await clickButton("Replace policy");
    await $('[role="alertdialog"]').waitForExist({ reverse: true });
    await clickButton("Done");

    await goTo("Insurance");
    expect(await policyCardText("PolE2E Rider")).toContain("new-agent@example.com");
    expect(await policyCardText("PolE2E Rider")).toContain("PolE2EGlock 19");
    await goTo("Collection");
  });
});

describe("016 US3 - Know What Leaves the Database", () => {
  let workDir: string;

  before(async () => {
    workDir = fs.mkdtempSync(path.join(scratchDocuments(), "disclosure-"));
    await freshDatabase("Policy disclosure");
  });

  const POLICY_SENTENCE =
    "Insurance policies go too, with their policy numbers, the company’s and agent’s contacts and their documents.";

  it("names policy numbers and contacts only when the export holds a policy (016 US3-1, US3-3)", async () => {
    await clickButton("Export");
    await expect($('[role="note"]')).not.toHaveText(expect.stringContaining("Insurance policies"));
    await clickButton("Cancel");

    const policies = path.join(workDir, "policies.csv");
    fs.writeFileSync(
      policies,
      policyCsv(
        policyRow("DiscE2E Blanket", { unscheduled_coverage_limit: "5000" }),
        policyRow("DiscE2E Rider"),
        policyRow("DiscE2E Other"),
      ),
    );
    const firearms = path.join(workDir, "firearms.csv");
    fs.writeFileSync(
      firearms,
      csvFile(
        firearmRow("DiscE2EGlock", "19", "DSC-001", {
          insurance_policy_name: "DiscE2E Rider",
          scheduled_coverage_amount: "500",
        }),
        firearmRow("DiscE2ESig", "P226", "DSC-002", {
          insurance_policy_name: "DiscE2E Other",
          scheduled_coverage_amount: "400",
        }),
      ),
    );
    await importFiles(policies, firearms);
    expect(await tally("added")).toBe(5);
    await clickButton("Done");

    await search("DiscE2EGlock");
    await clickButton("Export");
    await expect(
      $("label*=Entire collection (2 firearms, 0 accessories and 3 insurance policies)"),
    ).toExist();
    await expect(
      $("label*=Current results (1 firearm, 0 accessories and 2 insurance policies)"),
    ).toExist();
    await expect($('[role="note"]')).toHaveText(expect.stringContaining(POLICY_SENTENCE));
    // Saved only in a run with --screenshots (016 contracts/ui.md §1).
    await shot("016-export-dialog-policies");
    await clickButton("Cancel");
    await search("");
  });
});

describe("016 US4 - Bad Policy Rows Fail Cleanly", () => {
  it("reports each bad policy row, and the firearm row that named one, by table and row (016 US4-1, US4-2, US4-4)", async () => {
    const workDir = fs.mkdtempSync(path.join(scratchDocuments(), "bad-policies-"));
    await freshDatabase("Policy errors");
    const policies = path.join(workDir, "policies.csv");
    fs.writeFileSync(
      policies,
      policyCsv(
        policyRow("BadE2E Rider", { policy_number: "" }),
        policyRow("BadE2E First", { unscheduled_coverage_limit: "1000" }),
        policyRow("BadE2E Second", { unscheduled_coverage_limit: "1000" }),
      ),
    );
    const firearms = path.join(workDir, "firearms.csv");
    fs.writeFileSync(
      firearms,
      csvFile(
        firearmRow("BadE2EGlock", "19", "BAD-001", {
          insurance_policy_name: "BadE2E Rider",
          scheduled_coverage_amount: "500",
        }),
      ),
    );

    await importFiles(policies, firearms);

    expect(await tally("added")).toBe(1);
    expect(await tally("failed")).toBe(3);
    const errors = $(".hd-row-errors");
    await expect(errors.$("li*=policy_number: Policy number is required.")).toExist();
    await expect(
      errors.$("li*=These dates overlap the unscheduled coverage of BadE2E First"),
    ).toExist();
    await expect(
      errors.$(
        "li*=BadE2E Rider wasn't imported (Policies, row 2), so this firearm wasn't either.",
      ),
    ).toExist();
    await clickButton("Done");
    await goTo("Insurance");
    await expect($("article.hd-policy*=BadE2E First")).toExist();
    await expect($("article.hd-policy*=BadE2E Second")).not.toExist();
    await goTo("Collection");
  });
});

// 025 US1 and US2: the journey through the real app. Rust tests the layout,
// names and failures (export_test.rs); this shows the documents leave through
// the dialog, byte for byte, each named by its record's row.
describe("025 US1 - An export is a complete copy of the collection", () => {
  before(async () => {
    await freshDatabase("Document export");
  });

  it("writes every record's documents and names each in its row (025 US1-1, US1-2, US2-1)", async () => {
    const firearm = (await invokeCommand("create_firearm", {
      input: {
        make: "DocE2EColt",
        model: "Python",
        serialNumber: "DOC-001",
        noSerialAttested: false,
        caliber: ".357 Magnum",
        firearmTypeId: 1,
        status: "active",
      },
    })) as { id: number };
    const accessory = (await invokeCommand("create_accessory", {
      input: { accessoryKindId: 1, make: "DocE2EVortex", model: "Razor", status: "active" },
    })) as { id: number };
    const policy = (await invokeCommand("create_insurance_policy", {
      input: {
        name: "DocE2E Rider",
        policyNumber: "DOC-1",
        insuranceCompany: "Acme Insurance",
        effectiveStartDate: "2020-01-01",
        effectiveEndDate: "2099-01-01",
      },
    })) as { id: number };
    const attached = [
      { kind: "firearm", id: firearm.id, written: `${firearm.id}_bill of sale.txt` },
      { kind: "accessory", id: accessory.id, written: `a${accessory.id}_warranty.txt` },
      { kind: "policy", id: policy.id, written: `p${policy.id}_declarations.txt` },
    ];
    const contentOf = (kind: string) => Buffer.from(`The ${kind}'s paperwork.\n`);
    for (const { kind, id, written } of attached) {
      await invokeCommand("add_document", {
        owner: { kind, id },
        fileBytes: [...contentOf(kind)],
        originalFilename: written.slice(written.indexOf("_") + 1),
      });
    }

    const workDir = fs.mkdtempSync(path.join(scratchDocuments(), "documents-"));
    await clickButton("Export");
    await expect($('[role="note"]')).toHaveText(
      expect.stringContaining("The spreadsheet, the photos and the documents will be written to"),
    );
    await chooseExportFolder(workDir);
    await clickButton("Export");
    await $(".hd-outcome__headline*=Exported").waitForExist({
      timeout: 15000,
      timeoutMsg: "export never finished",
    });
    await expect($(".hd-outcome__headline*=3 documents")).toExist();
    await expect($(".hd-paths").$("dt=Documents")).toExist();
    await shot("025-export-result-documents");
    await clickButton("Done");

    const files = fs.readdirSync(workDir);
    const folder = path.join(
      workDir,
      files.find((f) => f.endsWith("_documents"))!,
    );
    expect(fs.readdirSync(folder).sort()).toEqual(attached.map((a) => a.written).sort());
    const tableOf = (kind: string) => {
      const suffix = { firearm: "", accessory: "-accessories", policy: "-policies" }[kind];
      const base = files.find((f) => f.endsWith("_photos"))!.slice(0, -"_photos".length);
      return fs.readFileSync(path.join(workDir, `${base}${suffix}.csv`), "utf-8");
    };
    for (const { kind, written } of attached) {
      expect(fs.readFileSync(path.join(folder, written))).toEqual(contentOf(kind));
      // The last cell of the table's one row.
      expect(tableOf(kind).trimEnd().endsWith(`,"${written}"`)).toBe(true);
    }
  });
});

describe("023 US6 - Dates Travel With the Spreadsheet", () => {
  it("imports a value's and a verification's days, and an export carries them to another database (023 US6-1, US6-2, SC-006)", async () => {
    const work = fs.mkdtempSync(path.join(scratchDocuments(), "dates-"));
    await freshDatabase("Dates source");
    const appraised = isoDaysFromNow(-200);
    const seen = isoDaysFromNow(-90);
    const firearms = path.join(work, "firearms.csv");
    fs.writeFileSync(
      firearms,
      csvFile(
        firearmRow("DatesE2E", "Pistol", "DT-001", {
          estimated_value: "650",
          value_updated: appraised,
          last_verified: seen,
        }),
        firearmRow("DatesE2E", "Revolver", "DT-002", { estimated_value: "400" }),
      ),
    );
    await importFiles(firearms);
    expect(await tally("added")).toBe(2);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");

    const checkDates = async () => {
      await goTo("Collection");
      await openRecordNamed("DatesE2E Pistol");
      expect(await titleNote("Replacement value")).toBe(
        `Updated ${await shownDay(appraised)} Still current`,
      );
      expect(await titleBlock("Last verified")).toBe(await shownDay(seen));
      await back();
      // 023 US6-2: a value with no day given is dated the import's day.
      await openRecordNamed("DatesE2E Revolver");
      expect(await titleNote("Replacement value")).toBe(
        `Updated ${await shownDay(isoDaysFromNow(0))} Still current`,
      );
      expect(await titleBlock("Last verified")).toBe("Never");
      await back();
    };
    await checkDates();

    const out = fs.mkdtempSync(path.join(work, "out-"));
    await clickButton("Export");
    await chooseExportFolder(out);
    await clickButton("Export");
    await $(".hd-outcome__headline*=Exported").waitForExist({
      timeout: 15000,
      timeoutMsg: "export never finished",
    });
    await clickButton("Done");
    const exported = fs
      .readdirSync(out)
      .filter((f) => f.endsWith(".csv"))
      .map((f) => path.join(out, f));

    await freshDatabase("Dates target");
    await importFiles(...exported);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");
    await checkDates();
  });
});

/** Opens the Import dialog on "Another HoploDex database" and opens the one
 * listed first (the newest), answering its passphrase in the native dialog. */
async function openOtherDatabase(name?: string) {
  await clickButton("Import");
  await clickEl('input[type="radio"][value="database"]');
  await $(".hd-restore-backups").waitForExist();
  if (name) await clickEl(`label*=${name}`);
  answerPassphrase(E2E_PASSPHRASE);
  await clickButton("Open");
  await $(".hd-checklist").waitForExist({
    timeout: 15000,
    timeoutMsg: "the other database never opened",
  });
}

/** The selection screen's rows as "label | ticked", for the first level. */
const checklistRows = () =>
  browser.execute(() =>
    [...document.querySelectorAll(".hd-checklist > li")].map(
      (li) =>
        `${li.querySelector("label")?.textContent?.trim().split("\n")[0]} | ${li.querySelector('[role="checkbox"]')?.getAttribute("aria-checked")}`,
    ),
  );

/** Ticks the row whose label starts with `label`. */
async function tickRow(label: string) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const row = [...document.querySelectorAll(".hd-checklist > li")].find((li) =>
          (li.querySelector("label")?.textContent ?? "").trim().startsWith(wanted),
        );
        const box = row?.querySelector<HTMLElement>('[role="checkbox"]');
        box?.click();
        return Boolean(box);
      }, label),
    { timeout: 5000, timeoutMsg: `no row "${label}" to tick` },
  );
  await settle();
}

describe("032 US1 - Copy records from another database", () => {
  it("copies a firearm with what is mounted on it, then lists it as already here (032 US1-1, US1-2, US2-1)", async () => {
    // The other database: one rifle with an optic mounted on it.
    // The earlier stories leave a database open.
    await switchDatabase();
    await createDatabase({ name: "Other" });
    await addFirearm(RIFLE);
    await back();
    await createAccessory({
      kind: "Optic",
      make: "Nikon",
      model: "P3",
      serialNumber: "N1",
      mountedOn: { kind: "firearm", id: 1 },
    });
    await switchDatabase();
    await createDatabase({ name: "Mine" });

    await openOtherDatabase();
    expect((await checklistRows()).join("; ")).toContain("LaRue PredatAR | false");
    await tickRow("LaRue PredatAR");
    // The optic comes with it, ticked with it.
    expect(
      await browser.execute(() =>
        document
          .querySelector('.hd-checklist__nested [role="checkbox"]')
          ?.getAttribute("aria-checked"),
      ),
    ).toBe("true");
    await shot("import-database-selection");
    await clickEl('.hd-dialog__footer button[type="submit"]');
    await $(".hd-checklist").waitForExist({ reverse: true, timeout: 15000 });

    expect(await listedNames()).toContain("LaRue PredatAR");
    await openFirearm("LaRue PredatAR");
    await mountedSectionShows("Nikon");

    // The same record is now already here, and "Hide" takes it off the list.
    await back();
    await openOtherDatabase();
    expect((await checklistRows()).join("; ")).toContain("LaRue PredatAR | false");
    expect(await $(".hd-checklist").getText()).toContain("Already here");
    // Ticked, a record already here asks what to do with it.
    await tickRow("LaRue PredatAR");
    expect(await $(".hd-checklist__answer").getText()).toContain(
      "This record is already here. Replace it, or add it as a new record?",
    );
    await shot("import-database-already-here");
    await clickEl('.hd-bulk input[type="radio"][value="hide"]');
    await $(".hd-checklist").waitForExist({
      reverse: true,
      timeout: 5000,
      timeoutMsg: "Hide did not take the record already here off the list",
    });
    expect(await $(".hd-form-note").getText()).toContain("already here");
    await clickButton("Cancel");
  });

  it("asks again after a wrong passphrase and opens with the right one (032 US1-4)", async () => {
    await clickButton("Import");
    await clickEl('input[type="radio"][value="database"]');
    await $(".hd-restore-backups").waitForExist();
    answerPassphrase("not the passphrase at all", E2E_PASSPHRASE);
    await clickButton("Open");
    await $(".hd-checklist").waitForExist({
      timeout: 15000,
      timeoutMsg: "the other database never opened after the retry",
    });
    await clickButton("Cancel");
  });

  it("keeps one height from the list of databases to the records (#400)", async () => {
    const height = () =>
      browser.execute(() => document.querySelector<HTMLElement>('[role="dialog"]')!.offsetHeight);
    await clickButton("Import");
    await clickEl('input[type="radio"][value="database"]');
    await $(".hd-restore-backups").waitForExist();
    const listing = await height();
    // All the window allows, so there is room to choose records.
    expect(listing).toBe(await browser.execute(() => window.innerHeight - 48));
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Open");
    await $(".hd-checklist").waitForExist({
      timeout: 15000,
      timeoutMsg: "the other database never opened",
    });
    await settle();
    expect(await height()).toBe(listing);
    // The dialog's fixed height scrolls its body, and doesn't squeeze the list.
    expect(
      await browser.execute(() => {
        const list = document.querySelector(".hd-checklist")!;
        return list.scrollHeight - list.clientHeight;
      }),
    ).toBe(0);
    await clickButton("Cancel");
  });
});

describe("029 US3 - Carry Storage Locations Through the Spreadsheet", () => {
  it("imports the locations, what is kept in them and where a policy applies, and an export carries them on (029 US3-1, US3-2, FR-012, FR-013)", async () => {
    const workDir = fs.mkdtempSync(path.join(scratchDocuments(), "locations-"));
    await freshDatabase("Location source");
    const locations = path.join(workDir, "locations.csv");
    fs.writeFileSync(
      locations,
      '"storage_location_name","storage_location_notes"\nLocE2E Home,Main safe\nLocE2E Cabin,\n',
    );
    const policies = path.join(workDir, "policies.csv");
    fs.writeFileSync(
      policies,
      policyCsv(
        policyRow("LocE2E Blanket", {
          unscheduled_coverage_limit: "5000",
          covers_every_storage_location: "FALSE",
          covered_storage_locations: '"LocE2E Home\nLocE2E Cabin"',
        }),
      ),
    );
    const firearms = path.join(workDir, "firearms.csv");
    fs.writeFileSync(
      firearms,
      csvFile(
        firearmRow("LocE2EGlock", "19", "LOC-001", { storage_location: "LocE2E Home" }),
        // A location the locations file doesn't have is made by the row naming it.
        firearmRow("LocE2ESig", "P226", "LOC-002", { storage_location: "LocE2E Shed" }),
      ),
    );
    await importFiles(locations, policies, firearms);
    // Two firearms and the policy, and the two locations the file lists (the
    // third, made by a firearm's row, is not counted by itself).
    expect(await tally("added")).toBe(3);
    expect(await tally("locations added")).toBe(2);
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");

    await goTo("Locations");
    expect(await locationRow("LocE2E Home")).toContain("Main safe");
    expect(await locationRow("LocE2E Home")).toContain("1 firearm");
    expect(await locationRow("LocE2E Home")).toContain("LocE2E Blanket");
    expect(await locationRow("LocE2E Shed")).toContain("1 firearm");
    expect(await locationRow("LocE2E Shed")).not.toContain("LocE2E Blanket");

    const out = fs.mkdtempSync(path.join(workDir, "out-"));
    await clickButton("Export");
    await expect($('[role="note"]')).toHaveText(expect.stringContaining("storage locations"));
    await chooseExportFolder(out);
    await clickButton("Export");
    await $(".hd-outcome__headline*=Exported").waitForExist({
      timeout: 15000,
      timeoutMsg: "export never finished",
    });
    await expect($(".hd-outcome__headline*=3 storage locations")).toExist();
    await expect($(".hd-paths").$("dt=Storage locations")).toExist();
    await clickButton("Done");
    const exported = fs.readdirSync(out).filter((f) => f.endsWith("-storage-locations.csv"));
    expect(exported).toHaveLength(1);
    expect(fs.readFileSync(path.join(out, exported[0]), "utf-8")).toContain("LocE2E Home");

    // The files import into an empty database and bring the same places.
    await freshDatabase("Location target");
    await importFiles(
      ...fs
        .readdirSync(out)
        .filter((f) => f.endsWith(".csv"))
        .map((f) => path.join(out, f)),
    );
    expect(await tally("failed")).toBe(0);
    await clickButton("Done");
    await goTo("Locations");
    expect(await locationRow("LocE2E Home")).toContain("Main safe");
    expect(await locationRow("LocE2E Home")).toContain("1 firearm");
  });
});

describe("037 US1 - Export the collection to a new database", () => {
  it("copies the collection into a new database, leaves this one open, and the new one opens with its passphrase (037 US1-1 to US1-5)", async () => {
    const out = fs.mkdtempSync(path.join(scratchDocuments(), "export-database-"));
    await freshDatabase("Export source");
    await addFirearm(RIFLE);
    await back();

    await clickButton("Export");
    await clickEl('input[type="radio"][value="database"]');
    await fill("Name", "Exported copy");
    await chooseFolder(out);
    await shot("export-database");
    // The passphrase is chosen in the native dialog, which the E2E build answers from its queue.
    answerPassphrase(E2E_PASSPHRASE);
    await clickButton("Export");
    await browser.waitUntil(
      async () =>
        (await $(".hd-outcome__headline*=Exported 1 firearm").isExisting()) ||
        (await $(".hd-banner--error").isExisting()),
      {
        timeout: 15000,
        timeoutMsg: `the export to a new database never finished: ${await $('[role="dialog"]').getText()}`,
      },
    );
    // Say what the dialog refused, rather than only that the tally is missing.
    if (await $(".hd-banner--error").isExisting())
      throw new Error(await $(".hd-banner--error").getText());
    await expect($(".hd-paths")).toHaveText(expect.stringContaining("Exported copy.hoplodex"));
    await shot("export-database-done");
    await clickButton("Done");
    expect(fs.existsSync(path.join(out, "Exported copy.hoplodex"))).toBe(true);

    // This database is still open and unchanged.
    expect(await listedNames()).toContain("LaRue PredatAR");

    // The new one is listed, opens with the passphrase chosen, and holds the same record.
    // Never opened, it comes last in the list, so it is picked by name (037 FR-012).
    await openOtherDatabase("Exported copy");
    expect((await checklistRows()).join("; ")).toContain("LaRue PredatAR | false");
    expect(await $(".hd-checklist").getText()).toContain("Already here");
    await clickButton("Cancel");
  });
});
