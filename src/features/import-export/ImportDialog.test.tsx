import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { ToastContext } from "../../components/toastContext";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import * as databasesService from "../databases/databasesService";
import type { RecentDatabase } from "../databases/types";
import * as restoreService from "../restore/restoreService";
import { ImportDialog } from "./ImportDialog";
import * as importDatabaseService from "./importDatabaseService";
import * as importExportService from "./importExportService";
import type { RecordLabel } from "../mounts/types";
import type { ImportConflict, ImportResult } from "./types";

/** The scope a mocked service receives: the test render's. */
const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });
const events = vi.hoisted(() => ({
  handlers: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    events.handlers.set(name, handler);
    return Promise.resolve(() => events.handlers.delete(name));
  },
}));
vi.mock("./importExportService");
vi.mock("./importDatabaseService");
vi.mock("../databases/databasesService");
vi.mock("../restore/restoreService");

/** The chooser the backend opens answers with `paths`, each with a token. */
function picks(...paths: string[]) {
  vi.mocked(importExportService.chooseImportFiles).mockResolvedValueOnce(
    paths.map((path) => ({ token: `token:${path}`, path })),
  );
}

async function choose(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "Choose a file…" }));
}

/** Picks `path` in the backend's chooser. */
async function chooseFile(user: ReturnType<typeof userEvent.setup>, path: string) {
  picks(path);
  await choose(user);
}

const collection = { refresh: vi.fn().mockResolvedValue(undefined) } as unknown as CollectionState;

const result: ImportResult = {
  sessionId: "import-1",
  importedCount: 1,
  importedAccessoryCount: 0,
  importedPolicyCount: 0,
  importedStorageLocationCount: 0,
  updatedCount: 0,
  skippedCount: 0,
  rowErrors: [],
  warnings: [],
  derivedCalibers: [],
  snappedValues: [],
  skippedSheets: [],
  conflicts: [
    {
      conflictId: "c1",
      table: "firearms",
      row: 2,
      existingRecord: { kind: "firearm", id: 10 },
      kindName: null,
      policy: null,
      mounted: [],
      duplicateAllowed: false,
      make: "Glock",
      model: "19",
      serialNumber: "ABC123",
    },
    {
      conflictId: "c2",
      table: "firearms",
      row: 3,
      existingRecord: { kind: "firearm", id: 11 },
      kindName: null,
      policy: null,
      mounted: [],
      duplicateAllowed: true,
      make: "Glock",
      model: "26",
      serialNumber: "XYZ789",
    },
  ],
};

async function importTheFile(user: ReturnType<typeof userEvent.setup>) {
  render(
    <CollectionContext.Provider value={collection}>
      <ImportDialog open onOpenChange={vi.fn()} />
    </CollectionContext.Provider>,
  );
  await chooseFile(user, "/tmp/import.csv");
  await user.click(screen.getByRole("button", { name: "Import" }));
  await screen.findByText(/matches a firearm|match firearms/);
}

describe("ImportDialog (001 FR-026, FR-032)", () => {
  beforeEach(() => {
    vi.mocked(importExportService.importCollection).mockResolvedValue(result);
  });

  it("offers 'Add as new' only where 001 FR-032 would allow the new record", async () => {
    const user = userEvent.setup();
    await importTheFile(user);

    const blocked = screen.getByRole("radiogroup", { name: "Firearms, row 2: Glock 19" });
    expect(within(blocked).queryByRole("radio", { name: "Add as new" })).not.toBeInTheDocument();
    expect(within(blocked).getByRole("radio", { name: "Keep existing" })).toBeInTheDocument();
    expect(within(blocked).getByRole("radio", { name: "Replace existing" })).toBeInTheDocument();

    const allowed = screen.getByRole("radiogroup", { name: "Firearms, row 3: Glock 26" });
    expect(within(allowed).getByRole("radio", { name: "Add as new" })).toBeInTheDocument();
  });

  it("applying 'Add as new' to every row leaves the blocked row undecided", async () => {
    const user = userEvent.setup();
    await importTheFile(user);

    await user.click(screen.getByRole("button", { name: "Add as new" }));

    expect(
      within(screen.getByRole("radiogroup", { name: "Firearms, row 3: Glock 26" })).getByRole(
        "radio",
        {
          name: "Add as new",
        },
      ),
    ).toBeChecked();
    expect(screen.getByText("1 row still needs a decision.")).toBeInTheDocument();
  });

  it("keeps a conflict open, with the reason, when its decision couldn't be applied", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 1,
      unresolved: [
        {
          table: "firearms",
          row: 2,
          message: "nickname: That nickname is already used by Sig P226.",
        },
      ],
      warnings: [],
      replacedWarnings: [],
    });
    await importTheFile(user);

    await user.click(screen.getByRole("button", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));

    expect(await screen.findByText(/That nickname is already used/)).toBeInTheDocument();
    expect(
      screen.getByRole("radiogroup", { name: "Firearms, row 2: Glock 19" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("radiogroup", { name: "Firearms, row 3: Glock 26" }),
    ).not.toBeInTheDocument();
  });
});

// 001 FR-026: a row that matches an existing record waits
// for the user's decision, and the import applies only once every one has it.
describe("ImportDialog: deciding matching rows (001 FR-026)", () => {
  beforeEach(() => {
    vi.mocked(importExportService.resolveImportConflicts).mockReset();
  });

  it("keeps Apply decisions disabled until every matching row has a decision", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue(result);
    await importTheFile(user);
    const apply = screen.getByRole("button", { name: "Apply decisions" });
    expect(apply).toBeDisabled();
    expect(screen.getByText("2 rows still need a decision.")).toBeInTheDocument();

    await user.click(
      within(screen.getByRole("radiogroup", { name: "Firearms, row 2: Glock 19" })).getByRole(
        "radio",
        { name: "Keep existing" },
      ),
    );
    expect(apply).toBeDisabled();
    expect(screen.getByText("1 row still needs a decision.")).toBeInTheDocument();

    await user.click(
      within(screen.getByRole("radiogroup", { name: "Firearms, row 3: Glock 26" })).getByRole(
        "radio",
        { name: "Keep existing" },
      ),
    );
    expect(apply).toBeEnabled();
    expect(screen.getByText("Every row has a decision.")).toBeInTheDocument();
    expect(importExportService.resolveImportConflicts).not.toHaveBeenCalled();
  });

  it("sends Keep existing as a skip and reports the resolved row", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [result.conflicts[0]],
    });
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 1,
      unresolved: [],
      warnings: [],
      replacedWarnings: [],
    });
    await importTheFile(user);

    await user.click(screen.getByRole("radio", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));

    expect(importExportService.resolveImportConflicts).toHaveBeenCalledWith(
      SCOPE,
      expect.objectContaining({
        importSessionId: "import-1",
        resolutions: [{ conflictId: "c1", action: "skip" }],
      }),
    );
    await screen.findByRole("button", { name: "Done" });
    expect(document.querySelector(".hd-outcome__headline")).toHaveTextContent(
      "Resolved 1 matching row.",
    );
    expect(screen.queryByRole("button", { name: "Apply decisions" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Done" })).toBeInTheDocument();
  });
});

describe("ImportDialog: a resolution stopped part way (PR 229's follow-ups)", () => {
  it("says how many matching rows were saved and refreshes the collection", async () => {
    const user = userEvent.setup();
    const notify = vi.fn();
    vi.mocked(collection.refresh).mockClear();
    vi.mocked(importExportService.importCollection).mockResolvedValue(result);
    vi.mocked(importExportService.resolveImportConflicts)
      .mockReset()
      .mockRejectedValue(
        new CommandFailure({
          code: "OPERATION_STOPPED",
          message: "The operation was stopped before it finished.",
          details: { operation: "import", importedCount: 1, undecidedCount: 2, unmountedCount: 1 },
        }),
      );
    render(
      <ToastContext.Provider value={notify}>
        <CollectionContext.Provider value={collection}>
          <ImportDialog open onOpenChange={vi.fn()} />
        </CollectionContext.Provider>
      </ToastContext.Provider>,
    );
    await chooseFile(user, "/tmp/import.csv");
    await user.click(screen.getByRole("button", { name: "Import" }));
    await screen.findByText(/matches a firearm|match firearms/);
    vi.mocked(collection.refresh).mockClear();

    await user.click(screen.getByRole("button", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));

    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith(
        "The operation was stopped before it finished. 1 matching row was saved before it stopped. 2 matching rows weren't decided: import the file again to decide them. 1 mounted-on cell couldn't be applied, so that row was imported unmounted; import the file again to see why.",
        "error",
      ),
    );
    expect(collection.refresh).toHaveBeenCalledTimes(1);
  });
});

describe("ImportDialog warnings (002 US4-6, FR-009)", () => {
  it("shows a Warnings section, separate from row errors and conflicts, with the count in the tally", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
      warnings: [
        {
          table: "firearms",
          row: 4,
          message:
            "Ridgeline Arms Hi-Power (serial RA-1) already has these original maker's marks.",
        },
      ],
    });
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
    await chooseFile(user, "/tmp/import.csv");
    await user.click(screen.getByRole("button", { name: "Import" }));

    expect(await screen.findByRole("heading", { name: "Warnings" })).toBeInTheDocument();
    expect(screen.getByText("Firearms, row 4")).toBeInTheDocument();
    expect(screen.getByText(/already has these original maker's marks/)).toBeInTheDocument();
    const warningsTally = screen.getByText("warnings").closest(".hd-tally__item");
    expect(within(warningsTally as HTMLElement).getByText("1")).toBeInTheDocument();
  });

  it("drops the warnings a resolution replaces and keeps the others (038 FR-010)", async () => {
    const user = userEvent.setup();
    const unmounted = {
      table: "accessories" as const,
      row: 2,
      message: "Mounted on pistol: that firearm is disposed. Imported unmounted.",
    };
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [result.conflicts[0]],
      warnings: [unmounted, { ...unmounted, row: 3 }],
    });
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 1,
      unresolved: [],
      warnings: [],
      replacedWarnings: [unmounted],
    });
    await importTheFile(user);

    await user.click(screen.getByRole("radio", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));
    await screen.findByRole("button", { name: "Done" });

    expect(screen.queryByText("Accessories, row 2")).not.toBeInTheDocument();
    expect(screen.getByText("Accessories, row 3")).toBeInTheDocument();
    const warningsTally = screen.getByText("warnings").closest(".hd-tally__item");
    expect(within(warningsTally as HTMLElement).getByText("1")).toBeInTheDocument();
  });

  it("shows nothing when there are no warnings", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
      warnings: [],
    });
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
    await chooseFile(user, "/tmp/import.csv");
    await user.click(screen.getByRole("button", { name: "Import" }));
    await screen.findByRole("button", { name: "Done" });

    expect(screen.queryByRole("heading", { name: "Warnings" })).not.toBeInTheDocument();
    expect(screen.queryByText("warnings")).not.toBeInTheDocument();
  });
});

describe("ImportDialog report of derived and matched values (004 US4, FR-025, FR-026, SC-007)", () => {
  async function importWith(overrides: Partial<ImportResult>) {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
      ...overrides,
    });
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
    await chooseFile(user, "/tmp/import.csv");
    await user.click(screen.getByRole("button", { name: "Import" }));
    await screen.findByRole("button", { name: "Done" });
    return user;
  }

  it("lists the calibers filled in from the cartridge in row order, saying which were guessed", async () => {
    const user = await importWith({
      derivedCalibers: [
        {
          table: "firearms",
          row: 4,
          cartridge: "9x19mm Parabellum",
          caliber: "9mm",
          source: "catalog",
        },
        {
          table: "firearms",
          row: 7,
          cartridge: ".30 Custom Improved",
          caliber: ".30",
          source: "guess",
        },
      ],
    });

    await user.click(
      screen.getByRole("button", { name: /Calibers filled in from the cartridge \(2\)/ }),
    );

    const rows = screen
      .getAllByRole("listitem")
      .map((item) => [...item.querySelectorAll("span")].map((part) => part.textContent));
    expect(rows).toEqual([
      ["Firearms, row 4", "9x19mm Parabellum → 9mm (built-in)"],
      ["Firearms, row 7", ".30 Custom Improved → .30 (guessed)"],
    ]);
  });

  it('labels a snapped registration form and "Registered to" by name (005 US4)', async () => {
    const user = await importWith({
      snappedValues: [
        {
          table: "firearms",
          row: 2,
          field: "registrationForm",
          sheetValue: "FORM 4",
          recordedValue: "Form 4",
        },
        {
          table: "firearms",
          row: 3,
          field: "registeredTo",
          sheetValue: "jane doe",
          recordedValue: "Jane Doe",
        },
      ],
    });

    await user.click(
      screen.getByRole("button", { name: /Spellings matched to existing values \(2\)/ }),
    );

    const rows = screen
      .getAllByRole("listitem")
      .map((item) => [...item.querySelectorAll("span")].map((part) => part.textContent));
    expect(rows).toEqual([
      ["Firearms, row 2", "Form: “FORM 4” → “Form 4”"],
      ["Firearms, row 3", "Registered to: “jane doe” → “Jane Doe”"],
    ]);
  });

  it("lists the spellings matched to existing values", async () => {
    const user = await importWith({
      snappedValues: [
        {
          table: "firearms",
          row: 2,
          field: "make",
          sheetValue: "springfield armory",
          recordedValue: "Springfield Armory",
        },
        {
          table: "firearms",
          row: 5,
          field: "cartridge",
          sheetValue: "9X19mm Parabellum",
          recordedValue: "9x19mm Parabellum",
        },
      ],
    });

    await user.click(
      screen.getByRole("button", { name: /Spellings matched to existing values \(2\)/ }),
    );

    const rows = screen
      .getAllByRole("listitem")
      .map((item) => [...item.querySelectorAll("span")].map((part) => part.textContent));
    expect(rows).toEqual([
      ["Firearms, row 2", "make: “springfield armory” → “Springfield Armory”"],
      ["Firearms, row 5", "cartridge: “9X19mm Parabellum” → “9x19mm Parabellum”"],
    ]);
  });

  it("shows each section only when it has rows", async () => {
    await importWith({
      derivedCalibers: [
        {
          table: "firearms",
          row: 4,
          cartridge: "9x19mm Parabellum",
          caliber: "9mm",
          source: "catalog",
        },
      ],
    });

    expect(
      screen.getByRole("button", { name: /Calibers filled in from the cartridge \(1\)/ }),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Spellings matched to existing values/)).not.toBeInTheDocument();
  });

  it("shows neither section when nothing was derived or matched", async () => {
    await importWith({});

    expect(screen.queryByText(/Calibers filled in from the cartridge/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Spellings matched to existing values/)).not.toBeInTheDocument();
  });
});

// 006 contracts/ui-accessories.md §11 (006 FR-022, US5).
describe("ImportDialog files and the two tables (006 US5)", () => {
  const FIREARMS = "/data/firearms.csv";
  const ACCESSORIES = "/data/accessories.xlsx";
  const POLICIES = "/data/policies.csv";
  const LOCATIONS = "/data/storage-locations.csv";

  function renderDialog() {
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
  }

  beforeEach(() => {
    vi.mocked(importExportService.chooseImportFiles).mockReset();
    vi.mocked(importExportService.importCollection).mockReset();
    vi.mocked(importExportService.resolveImportConflicts).mockReset();
  });

  it("says that one file, or the firearm, accessory, policy and storage location files together, may be chosen", () => {
    renderDialog();

    expect(
      screen.getByText(
        /Choose one file, or the firearm, accessory, policy and storage location files together/,
      ),
    ).toBeInTheDocument();
  });

  // Code scanning alert paths/cwe-73: the files are only ever the answers to the
  // chooser the backend opens, sent back as their tokens.
  it("asks the backend's chooser for the files, with no field to type a path into", async () => {
    const user = userEvent.setup();
    picks(FIREARMS);
    renderDialog();

    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getByText("No file chosen")).toBeInTheDocument();
    await choose(user);

    expect(importExportService.chooseImportFiles).toHaveBeenCalledWith(SCOPE);
    expect(screen.getByText("1 file chosen")).toBeInTheDocument();
  });

  it("asks for a file before importing", async () => {
    const user = userEvent.setup();
    renderDialog();

    await user.click(screen.getByRole("button", { name: "Import" }));

    expect(await screen.findByText("Choose the spreadsheet to import.")).toBeInTheDocument();
    expect(importExportService.importCollection).not.toHaveBeenCalled();
  });

  it("lists the chosen files and imports them together, each with its format", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
    });
    picks(FIREARMS, ACCESSORIES);
    renderDialog();

    await choose(user);
    expect(screen.getByText(FIREARMS)).toBeInTheDocument();
    expect(screen.getByText(ACCESSORIES)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Import" }));

    expect(importExportService.importCollection).toHaveBeenCalledWith(SCOPE, {
      fileTokens: [`token:${FIREARMS}`, `token:${ACCESSORIES}`],
    });
  });

  it("adds a second file to the first", async () => {
    const user = userEvent.setup();
    picks(FIREARMS);
    picks("/data/accessories.csv");
    renderDialog();

    await choose(user);
    await choose(user);

    expect(screen.getByText(FIREARMS)).toBeInTheDocument();
    expect(screen.getByText("/data/accessories.csv")).toBeInTheDocument();
  });

  // Issue #56, 016 FR-007: the picker never takes the import past its three files.
  it("offers no more files once four are chosen, until one is removed", async () => {
    const user = userEvent.setup();
    picks(FIREARMS, ACCESSORIES, POLICIES, LOCATIONS);
    renderDialog();

    await choose(user);

    expect(screen.getByRole("button", { name: "Choose a file…" })).toBeDisabled();
    expect(
      screen.getByText(
        "Four files chosen, the most one import takes. Remove one to choose another.",
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: `Remove ${ACCESSORIES}` }));

    expect(screen.getByRole("button", { name: "Choose a file…" })).toBeEnabled();
  });

  it("adds nothing, and says so, when a pick would make more than four files", async () => {
    const user = userEvent.setup();
    picks(FIREARMS);
    picks(ACCESSORIES, POLICIES, LOCATIONS, "/data/other.csv");
    renderDialog();

    await choose(user);
    await choose(user);

    expect(
      screen.getByText(
        "An import takes at most four files: one of firearms, one of accessories, one of insurance policies and one of storage locations. Nothing was added.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText(FIREARMS)).toBeInTheDocument();
    expect(screen.queryByText(ACCESSORIES)).not.toBeInTheDocument();
    expect(screen.queryByText("/data/other.csv")).not.toBeInTheDocument();
  });

  it("adds nothing when five files are picked at once", async () => {
    const user = userEvent.setup();
    picks(FIREARMS, ACCESSORIES, POLICIES, LOCATIONS, "/data/other.csv");
    renderDialog();

    await choose(user);

    expect(screen.getByText(/An import takes at most four files/)).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Files to import" })).not.toBeInTheDocument();
  });

  it("keeps the selection when the picker is canceled", async () => {
    const user = userEvent.setup();
    picks(FIREARMS);
    picks();
    renderDialog();

    await choose(user);
    await choose(user);

    expect(screen.getByText(FIREARMS)).toBeInTheDocument();
  });

  // 011 US1-8, 011 FR-004: a file outside every grant is refused before the import helper starts.
  it("shows a file refused as out of reach in the alert banner, with the file still listed", async () => {
    const user = userEvent.setup();
    const message =
      "This copy of HoploDex is a Flatpak, and it can only reach the HoploDex folder in your Documents folder (/home/sam/Documents/HoploDex) and removable drives, so it can't use /srv/data/firearms.csv. Move the file into /home/sam/Documents/HoploDex or onto a removable drive, or give HoploDex access to /srv/data by running: flatpak override --user --filesystem=/srv/data io.github.exodious.HoploDex and then restarting HoploDex.";
    vi.mocked(importExportService.importCollection).mockRejectedValue(
      new CommandFailure({
        code: "LOCATION_OUT_OF_REACH",
        message,
        details: {
          path: "/srv/data/firearms.csv",
          folder: "/srv/data",
          grants: ["/home/sam/Documents/HoploDex", "/media", "/run/media"],
        },
      }),
    );
    picks("/srv/data/firearms.csv");
    renderDialog();

    await choose(user);
    await user.click(screen.getByRole("button", { name: "Import" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("list", { name: "Files to import" })).toHaveTextContent(
      "/srv/data/firearms.csv",
    );
    expect(screen.getByRole("button", { name: "Import" })).toBeEnabled();
  });

  it("shows the stop message that names the file, and stays on the file step", async () => {
    const user = userEvent.setup();
    const message =
      "firearms.csv and more-firearms.csv both hold firearms. Pick one firearm table and at most one accessory table.";
    vi.mocked(importExportService.importCollection).mockRejectedValue(
      new CommandFailure({ code: "VALIDATION_ERROR", message }),
    );
    picks("/data/firearms.csv", "/data/more-firearms.csv");
    renderDialog();

    await choose(user);
    await user.click(screen.getByRole("button", { name: "Import" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("button", { name: "Import" })).toBeInTheDocument();
  });

  async function importWith(overrides: Partial<ImportResult>) {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
      ...overrides,
    });
    picks(FIREARMS, ACCESSORIES);
    renderDialog();
    await choose(user);
    await user.click(screen.getByRole("button", { name: "Import" }));
    return user;
  }

  // 001 US5-3
  it("names each failed row's table, whichever table it is in", async () => {
    await importWith({
      rowErrors: [
        { table: "firearms", row: 2, message: "make: Enter the make." },
        { table: "accessories", row: 4, message: "kind: Choose a kind." },
      ],
    });

    expect(await screen.findByText("Firearms, row 2")).toBeInTheDocument();
    expect(screen.getByText("Accessories, row 4")).toBeInTheDocument();
    expect(screen.getByText("kind: Choose a kind.")).toBeInTheDocument();
  });

  it("lists the mount warnings with the other warnings, each naming its table and row", async () => {
    await importWith({
      warnings: [
        {
          table: "firearms",
          row: 3,
          message:
            "Ridgeline Arms Hi-Power (serial RA-1) already has these original maker's marks.",
        },
        {
          table: "accessories",
          row: 4,
          message:
            "Mounted on 3f2a9c1e-5b7d-4e8a-9c0f-1a2b3c4d5e6f: no firearm or accessory has this record ID. Imported unmounted.",
        },
      ],
    });

    const heading = await screen.findByRole("heading", { name: "Warnings" });
    const section = heading.closest("section") as HTMLElement;
    expect(within(section).getByText("Firearms, row 3")).toBeInTheDocument();
    expect(within(section).getByText("Accessories, row 4")).toBeInTheDocument();
    expect(within(section).getByText(/Imported unmounted\./)).toBeInTheDocument();
    expect(within(section).getAllByRole("listitem")).toHaveLength(2);
    const tally = screen.getByText("warnings").closest(".hd-tally__item") as HTMLElement;
    expect(within(tally).getByText("2")).toBeInTheDocument();
  });

  it("names the table of a snapped spelling and of a derived caliber", async () => {
    const user = await importWith({
      derivedCalibers: [
        {
          table: "accessories",
          row: 5,
          cartridge: "9x19mm Parabellum",
          caliber: "9mm",
          source: "catalog",
        },
      ],
      snappedValues: [
        {
          table: "accessories",
          row: 2,
          field: "make",
          sheetValue: "leupold",
          recordedValue: "Leupold",
        },
      ],
    });

    await user.click(
      await screen.findByRole("button", { name: /Calibers filled in from the cartridge \(1\)/ }),
    );
    expect(screen.getByText("Accessories, row 5")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: /Spellings matched to existing values \(1\)/ }),
    );
    expect(screen.getByText("Accessories, row 2")).toBeInTheDocument();
  });

  it("shows an accessory conflict by its record name, with its table and row", async () => {
    const user = await importWith({
      conflicts: [
        {
          conflictId: "c9",
          table: "accessories",
          row: 4,
          existingRecord: { kind: "accessory", id: 7 },
          duplicateAllowed: true,
          make: "Leupold",
          model: "VX-5HD",
          serialNumber: null,
          kindName: "Optic",
          policy: null,
          mounted: [],
        },
      ],
    });
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 1,
      unresolved: [],
      warnings: [],
      replacedWarnings: [],
    });

    expect(await screen.findByText("Leupold VX-5HD · Optic")).toBeInTheDocument();
    const group = screen.getByRole("radiogroup", {
      name: "Accessories, row 4: Leupold VX-5HD · Optic",
    });
    // An accessory has no uniqueness rule, so "Add as new" is always offered.
    expect(within(group).getByRole("radio", { name: "Add as new" })).toBeInTheDocument();

    await user.click(within(group).getByRole("radio", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));
    expect(importExportService.resolveImportConflicts).toHaveBeenCalledWith(
      SCOPE,
      expect.objectContaining({
        importSessionId: "import-1",
        resolutions: [{ conflictId: "c9", action: "skip" }],
      }),
    );
  });
});

describe("ImportDialog: replacing a record with a disposed row (issue #56, 006 FR-014)", () => {
  const label = (
    id: number,
    kind: "firearm" | "accessory",
    make: string,
    model: string,
    typeName: string,
  ): RecordLabel => ({
    record: { kind, id },
    make,
    model,
    nickname: null,
    typeName,
    serialNumber: null,
    status: "active",
  });
  const rifle = { kind: "firearm", id: 10 } as const;
  const optic = label(12, "accessory", "Leupold", "Mark 5HD", "Optic");
  const cap = label(15, "accessory", "Leupold", "Flip cap", "Other");
  const sling = label(16, "accessory", "Magpul", "MS1", "Sling");
  const OPTIC = "Leupold Mark 5HD · Optic";
  const CAP = "Leupold Flip cap · Other";
  const SLING = "Magpul MS1 · Sling";

  /** Row 2 marks the Ruger disposed, which carries an optic (with a cap on it)
   * and a sling; row 3 matches a Glock with nothing mounted. */
  const disposing: ImportResult = {
    ...result,
    conflicts: [
      {
        ...result.conflicts[0],
        make: "Ruger",
        model: "Precision",
        mounted: [
          { label: optic, host: rifle, depth: 1 },
          { label: cap, host: optic.record, depth: 2 },
          { label: sling, host: rifle, depth: 1 },
        ],
      },
      result.conflicts[1],
    ],
  };

  beforeEach(() => {
    vi.mocked(importExportService.importCollection).mockResolvedValue(disposing);
    vi.mocked(importExportService.resolveImportConflicts).mockReset();
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 2,
      unresolved: [],
      warnings: [],
      replacedWarnings: [],
    });
  });

  async function replaceBoth(user: ReturnType<typeof userEvent.setup>) {
    await importTheFile(user);
    for (const name of ["Firearms, row 2: Ruger Precision", "Firearms, row 3: Glock 26"]) {
      const group = screen.getByRole("radiogroup", { name });
      await user.click(within(group).getByRole("radio", { name: "Replace existing" }));
    }
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));
    return screen.findByRole("alertdialog");
  }

  it("lists what is mounted on the record, each kept by default, and only for that row", async () => {
    const user = userEvent.setup();
    const confirm = await replaceBoth(user);

    const group = within(confirm).getByRole("group", {
      name: "Mounted on Ruger Precision (Firearms, row 2)",
    });
    for (const name of [OPTIC, CAP, SLING]) {
      const choice = within(group).getByRole("radiogroup", { name });
      expect(within(choice).getByRole("radio", { name: "Keep" })).toBeChecked();
    }
    expect(within(confirm).getAllByRole("group")).toHaveLength(1);
    // Issue #56: what is replaced, and what goes with it, by kind.
    expect(
      within(confirm).getByRole("heading", { name: "Replace 2 firearms?" }),
    ).toBeInTheDocument();
    expect(confirm).toHaveTextContent(
      "This row marks Ruger Precision disposed. Accessories disposed with it take the row's type, recipient and date, with no price.",
    );
    expect(group).toHaveTextContent(
      "Kept accessories mounted on Ruger Precision will be unmounted.",
    );
    expect(group).toHaveTextContent("The accessory kept with what it is mounted on stays mounted.");
    // No price: the row has none for a record disposed with it.
    expect(within(confirm).queryByLabelText(/Price for/)).not.toBeInTheDocument();
  });

  it("sends the records chosen to go with it, and none for a row without any", async () => {
    const user = userEvent.setup();
    const confirm = await replaceBoth(user);
    const group = within(confirm).getByRole("group", {
      name: "Mounted on Ruger Precision (Firearms, row 2)",
    });

    await user.click(
      within(within(group).getByRole("radiogroup", { name: OPTIC })).getByRole("radio", {
        name: "Dispose with it",
      }),
    );
    expect(group).toHaveTextContent(
      "The kept accessory mounted on Leupold Mark 5HD · Optic will be unmounted.",
    );
    await user.click(within(confirm).getByRole("button", { name: "Replace firearms" }));

    expect(importExportService.resolveImportConflicts).toHaveBeenCalledWith(SCOPE, {
      importSessionId: "import-1",
      resolutions: [
        { conflictId: "c1", action: "overwrite", withMounted: [optic.record] },
        { conflictId: "c2", action: "overwrite" },
      ],
    });
  });

  // Issue #44: Enter on a radio only operates it, in the confirmation too.
  it("does not replace on Enter in a Keep / Dispose radio, and does on Enter at the confirm button", async () => {
    const user = userEvent.setup();
    const confirm = await replaceBoth(user);
    const group = within(confirm).getByRole("group", {
      name: "Mounted on Ruger Precision (Firearms, row 2)",
    });
    within(within(group).getByRole("radiogroup", { name: OPTIC }))
      .getByRole("radio", {
        name: "Dispose with it",
      })
      .focus();

    await user.keyboard("{Enter}");
    expect(importExportService.resolveImportConflicts).not.toHaveBeenCalled();

    within(confirm).getByRole("button", { name: "Replace firearms" }).focus();
    await user.keyboard("{Enter}");
    expect(importExportService.resolveImportConflicts).toHaveBeenCalledTimes(1);
  });

  it("asks nothing more when the rows being replaced dispose of nothing that carries records", async () => {
    vi.mocked(importExportService.importCollection).mockResolvedValue(result);
    const user = userEvent.setup();
    await importTheFile(user);
    const group = screen.getByRole("radiogroup", { name: "Firearms, row 2: Glock 19" });
    await user.click(within(group).getByRole("radio", { name: "Replace existing" }));
    await user.click(
      within(screen.getByRole("radiogroup", { name: "Firearms, row 3: Glock 26" })).getByRole(
        "radio",
        { name: "Keep existing" },
      ),
    );
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));

    const confirm = await screen.findByRole("alertdialog");
    expect(within(confirm).queryByRole("group")).not.toBeInTheDocument();
  });
});

// 008 contracts/ui.md §2 (008 FR-006, FR-008): the dialog
// while the files are read, the button that stops it, and a refused file.
describe("ImportDialog reading the files (008 US2)", () => {
  const FILE = "/data/inventory.xlsx";

  function renderDialog() {
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
  }

  /** The backend's progress event. */
  function progress(
    phase: "reading" | "importing",
    processed: number,
    total: number,
    file = phase === "reading" ? "inventory.xlsx" : "",
  ) {
    const handler = events.handlers.get("import_collection:progress");
    expect(handler, "the dialog listens for progress").toBeDefined();
    act(() => handler?.({ payload: { phase, file, processed, total } }));
  }

  /** Starts an import of `FILE` whose outcome the test settles. */
  async function startImport() {
    const user = userEvent.setup();
    let settle!: { resolve: (r: ImportResult) => void; reject: (e: unknown) => void };
    vi.mocked(importExportService.importCollection).mockReturnValue(
      new Promise<ImportResult>((resolve, reject) => {
        settle = { resolve, reject };
      }),
    );
    picks(FILE);
    renderDialog();
    await choose(user);
    await user.click(screen.getByRole("button", { name: "Import" }));
    await screen.findByRole("progressbar");
    return { user, settle };
  }

  beforeEach(() => {
    events.handlers.clear();
    vi.mocked(importExportService.chooseImportFiles).mockReset();
    vi.mocked(importExportService.importCollection).mockReset();
    vi.mocked(importExportService.cancelImport).mockReset().mockResolvedValue(null);
  });

  it("names the file being read, with a percentage, and offers Stop reading", async () => {
    await startImport();

    progress("reading", 2_000, 8_000);

    expect(await screen.findByText("Reading inventory.xlsx… 25%")).toBeInTheDocument();
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "2000");
    expect(screen.getByRole("button", { name: "Stop reading" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "Cancel" })).not.toBeInTheDocument();
  });

  it("names the file being read as it changes, when two are read together", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockReturnValue(new Promise(() => {}));
    picks("/data/firearms.csv", "C:\\data\\parts.csv");
    renderDialog();
    await choose(user);
    await user.click(screen.getByRole("button", { name: "Import" }));

    // Until the backend names one, the first file chosen: they are read in order.
    expect(await screen.findByText("Reading firearms.csv…")).toBeInTheDocument();

    progress("reading", 4_000, 10_000, "firearms.csv");
    expect(await screen.findByText("Reading firearms.csv… 40%")).toBeInTheDocument();

    progress("reading", 6_000, 10_000, "parts.csv");
    expect(await screen.findByText("Reading parts.csv… 60%")).toBeInTheDocument();
  });

  it("calls cancel_import when Stop reading is pressed", async () => {
    const { user } = await startImport();
    progress("reading", 100, 8_000);

    await user.click(screen.getByRole("button", { name: "Stop reading" }));

    expect(importExportService.cancelImport).toHaveBeenCalledTimes(1);
    expect(importExportService.cancelImport).toHaveBeenCalledWith();
  });

  it("says the import was canceled when it stops, and keeps the files chosen", async () => {
    const { user, settle } = await startImport();
    progress("reading", 100, 8_000);
    await user.click(screen.getByRole("button", { name: "Stop reading" }));

    settle.reject(
      new CommandFailure({
        code: "OPERATION_STOPPED",
        message: "The operation was stopped before it finished.",
        details: { operation: "import", importedCount: 0 },
      }),
    );

    const banner = await screen.findByRole("alert");
    expect(banner).toHaveTextContent("The import was canceled. Nothing was imported.");
    expect(banner).toHaveClass("hd-banner--error");
    expect(screen.getByRole("list", { name: "Files to import" })).toHaveTextContent(FILE);
    expect(screen.getByRole("button", { name: "Import" })).toBeEnabled();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeEnabled();
  });

  it("shows Cancel, disabled, once rows are being saved", async () => {
    await startImport();

    progress("reading", 8_000, 8_000);
    progress("importing", 3, 10);

    const cancel = await screen.findByRole("button", { name: "Cancel" });
    expect(cancel).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Stop reading" })).not.toBeInTheDocument();
    expect(screen.getByRole("progressbar", { name: "Import progress" })).toHaveAttribute(
      "aria-valuenow",
      "3",
    );
    expect(screen.queryByText(/Reading/)).not.toBeInTheDocument();
  });

  it("shows a refused file's message in the alert banner, with the files still listed", async () => {
    vi.mocked(collection.refresh).mockClear();
    const { settle } = await startImport();
    const message =
      "inventory.xlsx: more than 16 sheets. HoploDex imports at most 16 sheets per workbook.";

    settle.reject(
      new CommandFailure({
        code: "IMPORT_LIMIT_EXCEEDED",
        message,
        details: { file: "inventory.xlsx", limit: "sheets" },
      }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("list", { name: "Files to import" })).toHaveTextContent(FILE);
    expect(screen.getByRole("button", { name: "Import" })).toBeEnabled();
    await waitFor(() => expect(screen.queryByRole("progressbar")).not.toBeInTheDocument());
    expect(collection.refresh).not.toHaveBeenCalled();
  });

  it("says how many rows were kept when the mounted lists' limit stops an import after saving them", async () => {
    vi.mocked(collection.refresh).mockClear();
    const { settle } = await startImport();
    const message =
      "firearms.csv: its rows would list more than 100,000 mounted firearms and accessories " +
      "in all, counting a firearm's or accessory's again for each row that matches it. " +
      "HoploDex lists at most 100,000 for one import, and kept the rows already imported.";

    settle.reject(
      new CommandFailure({
        code: "IMPORT_LIMIT_EXCEEDED",
        message,
        details: { file: "firearms.csv", limit: "mountedEntries", importedCount: 2 },
      }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      `${message} 2 records were imported before it stopped.`,
    );
    await waitFor(() => expect(collection.refresh).toHaveBeenCalledTimes(1));
    // Importing them again would add the rows twice (PR 229's follow-ups).
    expect(screen.queryByRole("list", { name: "Files to import" })).not.toBeInTheDocument();
  });

  it("never says nothing was imported for a stop once rows are saved", async () => {
    vi.mocked(collection.refresh).mockClear();
    const { settle } = await startImport();
    progress("importing", 3, 10);

    settle.reject(
      new CommandFailure({
        code: "OPERATION_STOPPED",
        message: "The operation was stopped before it finished.",
        details: { operation: "import", importedCount: 3 },
      }),
    );

    const banner = await screen.findByRole("alert");
    expect(banner).toHaveTextContent(
      "The import was stopped. 3 records were imported before it stopped.",
    );
    expect(banner).not.toHaveTextContent("Nothing was imported");
    await waitFor(() => expect(collection.refresh).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("list", { name: "Files to import" })).not.toBeInTheDocument();
  });
});

describe("015 US1 - Get a blank spreadsheet to fill in", () => {
  function renderDialog() {
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
  }

  beforeEach(() => {
    vi.mocked(importExportService.chooseImportFiles).mockReset();
  });

  it("opens the blank spreadsheet's dialog above the Import dialog, which keeps its files when it closes (015 US1-1, US1-5, FR-011)", async () => {
    const user = userEvent.setup();
    renderDialog();
    await chooseFile(user, "/data/firearms.csv");

    expect(screen.getByText("No spreadsheet yet?")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Get a blank spreadsheet…" }));
    const template = await screen.findByRole("dialog", { name: "Get a blank spreadsheet" });
    await user.click(within(template).getByRole("button", { name: "Cancel" }));

    expect(
      screen.queryByRole("dialog", { name: "Get a blank spreadsheet" }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Import from a spreadsheet" })).toBeInTheDocument();
    expect(screen.getByText("/data/firearms.csv")).toBeInTheDocument();
  });

  it("saving the blank spreadsheet doesn't submit the Import dialog behind it (015 FR-001)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockReset();
    vi.mocked(importExportService.chooseExportFolder).mockResolvedValueOnce({
      token: "token:/out",
      path: "/out",
    });
    vi.mocked(importExportService.saveImportTemplate).mockResolvedValue({
      spreadsheetPath: "/out/hoplodex-import-template.xlsx",
      accessorySpreadsheetPath: null,
      policySpreadsheetPath: null,
      storageLocationSpreadsheetPath: null,
    });
    renderDialog();
    await chooseFile(user, "/data/firearms.csv");

    await user.click(screen.getByRole("button", { name: "Get a blank spreadsheet…" }));
    const template = await screen.findByRole("dialog", { name: "Get a blank spreadsheet" });
    await user.click(within(template).getByRole("button", { name: "Choose a folder…" }));
    await user.click(within(template).getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved a blank spreadsheet.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Done" }));

    expect(importExportService.importCollection).not.toHaveBeenCalled();
    expect(screen.getByText("/data/firearms.csv")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

describe("018 US2 - A Workbook with Other Sheets Still Imports", () => {
  const notes = {
    file: "inventory.xlsx",
    sheet: "Notes",
    message: "Its header has no firearm_type, kind or policy_number column.",
  };
  const both = {
    file: "inventory.xlsx",
    sheet: "Summary",
    message: "Its header has both firearm_type and kind; a table has only one of them.",
  };

  async function importWith(overrides: Partial<ImportResult>) {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
      ...overrides,
    });
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
    await chooseFile(user, "/tmp/inventory.xlsx");
    await user.click(screen.getByRole("button", { name: "Import" }));
    return user;
  }

  it("names each skipped sheet and why, before the rows that failed (018 US2-1, US2-7, FR-011)", async () => {
    await importWith({
      skippedSheets: [notes, both],
      rowErrors: [{ table: "firearms", row: 7, message: "Unknown firearm type: Pistols" }],
    });

    const section = (await screen.findByRole("heading", { name: "Sheets that weren’t imported" }))
      .parentElement!;
    expect(section).toHaveTextContent("so nothing on them was read");
    const rows = within(section)
      .getAllByRole("listitem")
      .map((item) => [...item.querySelectorAll("span")].map((part) => part.textContent));
    expect(rows).toEqual([
      ["inventory.xlsx, sheet “Notes”", notes.message],
      ["inventory.xlsx, sheet “Summary”", both.message],
    ]);
    // Above the row errors, and counted in no tally box.
    const failed = screen.getByRole("heading", { name: "Rows that couldn’t be imported" });
    expect(section.compareDocumentPosition(failed) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(
      [...document.querySelectorAll(".hd-tally__label")].map((label) => label.textContent),
    ).toEqual(["added", "updated", "skipped", "failed"]);
    // The summary a screen reader hears says so (018 US2-7).
    expect(screen.getByText(/2 sheets weren’t imported\./)).toHaveClass("hd-sr-only");
  });

  it("says one sheet in the singular, and nothing when no sheet was skipped (018 FR-011)", async () => {
    await importWith({ skippedSheets: [notes] });
    expect(await screen.findByText(/1 sheet wasn’t imported\./)).toBeInTheDocument();
  });

  it("lists a sheet of each of two files that share a name (018 FR-011)", async () => {
    // Two files picked from different folders can have the same name, and
    // each a "Notes" sheet: both are listed.
    await importWith({ skippedSheets: [notes, notes] });
    const section = (await screen.findByRole("heading", { name: "Sheets that weren’t imported" }))
      .parentElement!;
    expect(within(section).getAllByRole("listitem")).toHaveLength(2);
  });

  it("shows no section when every sheet was a table (018 FR-011)", async () => {
    await importWith({});
    await screen.findByRole("button", { name: "Done" });
    expect(screen.queryByRole("heading", { name: "Sheets that weren’t imported" })).toBeNull();
    expect(screen.queryByText(/imported\.$/)).toBeNull();
  });

  it("keeps the skipped sheets while the matching rows are decided (018 FR-012)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [result.conflicts[0]],
      skippedSheets: [notes],
    });
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 1,
      unresolved: [],
      warnings: [],
      replacedWarnings: [],
    });
    await importTheFile(user);
    expect(screen.getByRole("heading", { name: "Sheets that weren’t imported" })).toBeVisible();

    await user.click(screen.getByRole("radio", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));

    await screen.findByText(/Resolved 1 matching row/);
    expect(screen.getByRole("heading", { name: "Sheets that weren’t imported" })).toBeVisible();
    expect(screen.getByText("inventory.xlsx, sheet “Notes”")).toBeVisible();
  });
});

// 016 contracts/ui.md §2 and §3 (016 FR-007, FR-010, FR-013).
describe("016 policy rows in the Import dialog", () => {
  function policyConflict(overrides: Partial<ImportConflict> = {}): ImportConflict {
    return {
      conflictId: "p1",
      table: "policies",
      row: 1,
      existingRecord: null,
      duplicateAllowed: false,
      policy: {
        name: "Collector Schedule",
        insuranceCompany: "Heritage Fine Arts",
        policyNumber: "CS-771204",
      },
      make: "",
      model: "",
      serialNumber: null,
      kindName: null,
      mounted: [],
      ...overrides,
    };
  }

  function renderDialog() {
    render(
      <CollectionContext.Provider value={collection}>
        <ImportDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
  }

  async function importWith(overrides: Partial<ImportResult>) {
    const user = userEvent.setup();
    vi.mocked(importExportService.importCollection).mockResolvedValue({
      ...result,
      conflicts: [],
      ...overrides,
    });
    renderDialog();
    await chooseFile(user, "/data/policies.csv");
    await user.click(screen.getByRole("button", { name: "Import" }));
    await screen.findByRole("status");
    return user;
  }

  beforeEach(() => {
    vi.mocked(importExportService.resolveImportConflicts).mockReset();
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 1,
      unresolved: [],
      warnings: [],
      replacedWarnings: [],
    });
  });

  it("names policies in the description and the hint", () => {
    renderDialog();

    expect(
      screen.getByText(
        "Adds firearms, accessories and insurance policies from CSV or Excel files with the same columns as an export. Photos and documents aren't imported; add them to each record afterwards.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Choose one file, or the firearm, accessory, policy and storage location files together. Rows that match a firearm, accessory or policy you already have are held for you to decide on.",
      ),
    ).toBeInTheDocument();
  });

  // 016 US2-1, US2-6
  it("shows a policy row by its name, insurer and number, with Keep and Replace only", async () => {
    await importWith({ conflicts: [policyConflict()] });

    expect(screen.getByText("Collector Schedule")).toBeInTheDocument();
    expect(screen.getByText("Heritage Fine Arts · CS-771204")).toBeInTheDocument();
    expect(
      screen.getByText(/1 row matches a policy already in your collection/),
    ).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "Policy" })).toBeInTheDocument();
    const group = screen.getByRole("radiogroup", { name: "Policies, row 1: Collector Schedule" });
    expect(within(group).getByRole("radio", { name: "Keep existing" })).toBeInTheDocument();
    expect(within(group).getByRole("radio", { name: "Replace existing" })).toBeInTheDocument();
    expect(within(group).queryByRole("radio", { name: "Add as new" })).not.toBeInTheDocument();
    expect(
      screen.getByText(/A policy is kept or replaced, never added as new\./),
    ).toBeInTheDocument();
  });

  it("leaves policy rows undecided when Add as new is applied to every row", async () => {
    const user = await importWith({
      conflicts: [policyConflict(), { ...result.conflicts[1], conflictId: "f3" }],
    });

    expect(
      screen.getByText(/2 rows match firearms and policies already in your collection/),
    ).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "Firearm or policy" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add as new" }));

    const policy = screen.getByRole("radiogroup", { name: "Policies, row 1: Collector Schedule" });
    expect(within(policy).getByRole("radio", { name: "Keep existing" })).not.toBeChecked();
    expect(within(policy).getByRole("radio", { name: "Replace existing" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Apply decisions" })).toBeDisabled();
  });

  it("offers no Add as new for every row when no remaining row can be added as new", async () => {
    await importWith({ conflicts: [policyConflict()] });

    expect(screen.getByRole("button", { name: "Add as new" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Keep existing" })).toBeEnabled();
  });

  it("says nothing of policies in the conflicts note when no policy row matches", async () => {
    await importWith({ conflicts: [result.conflicts[1]] });

    expect(screen.queryByText(/A policy is kept or replaced/)).not.toBeInTheDocument();
  });

  // 016 US2-3, 025 US3-1
  it("asks before replacing a policy, counting it and saying its documents are kept", async () => {
    const user = await importWith({ conflicts: [policyConflict()] });

    const group = screen.getByRole("radiogroup", { name: "Policies, row 1: Collector Schedule" });
    await user.click(within(group).getByRole("radio", { name: "Replace existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));
    const confirm = await screen.findByRole("alertdialog");

    expect(
      within(confirm).getByRole("heading", { name: "Replace 1 insurance policy?" }),
    ).toBeInTheDocument();
    expect(confirm).toHaveTextContent(
      "Their details will be overwritten with the spreadsheet's values. Their documents are kept.",
    );
    expect(confirm).not.toHaveTextContent(/photos/);
    await user.click(within(confirm).getByRole("button", { name: "Replace policy" }));

    expect(importExportService.resolveImportConflicts).toHaveBeenCalledWith(
      SCOPE,
      expect.objectContaining({ resolutions: [{ conflictId: "p1", action: "overwrite" }] }),
    );
  });

  it("counts firearms and policies together in the replace question", async () => {
    const user = await importWith({
      conflicts: [policyConflict(), { ...result.conflicts[1], conflictId: "f3" }],
    });

    for (const name of ["Policies, row 1: Collector Schedule", "Firearms, row 3: Glock 26"]) {
      const group = screen.getByRole("radiogroup", { name });
      await user.click(within(group).getByRole("radio", { name: "Replace existing" }));
    }
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));
    const confirm = await screen.findByRole("alertdialog");

    expect(
      within(confirm).getByRole("heading", { name: "Replace 1 firearm and 1 insurance policy?" }),
    ).toBeInTheDocument();
    // 025 US3-2.
    expect(confirm).toHaveTextContent("Their photos and documents are kept.");
    expect(
      within(confirm).getByRole("button", { name: "Replace firearms and policies" }),
    ).toBeInTheDocument();
  });

  // 016 US4-1, US4-4, FR-013
  it("names a failed policy row, and the firearm row that named it, by table and row", async () => {
    await importWith({
      rowErrors: [
        { table: "policies", row: 4, message: "policy_number: Policy number is required." },
        {
          table: "firearms",
          row: 6,
          message:
            "insurance_policy_name: Gun Show Rider wasn't imported (Policies, row 4), so this firearm wasn't either.",
        },
      ],
    });

    expect(screen.getByText("Policies, row 4")).toBeInTheDocument();
    expect(screen.getByText("policy_number: Policy number is required.")).toBeInTheDocument();
    expect(screen.getByText("Firearms, row 6")).toBeInTheDocument();
  });

  it("counts imported policies in the summary a screen reader hears", async () => {
    await importWith({ importedCount: 5, importedAccessoryCount: 0, importedPolicyCount: 3 });

    expect(screen.getByText(/Imported 2 firearms and 3 insurance policies\./)).toBeInTheDocument();
  });

  // 016 FR-013: with nothing imported, the summary names the tables the import held.
  it("names firearms and policies when every row needs a decision", async () => {
    await importWith({
      importedCount: 0,
      conflicts: [policyConflict(), { ...result.conflicts[1], conflictId: "f3" }],
    });

    expect(screen.getByText(/Imported no firearms or policies\./)).toBeInTheDocument();
  });

  it("still names firearms and policies once every row is decided and applied", async () => {
    vi.mocked(importExportService.resolveImportConflicts).mockResolvedValue({
      resolvedCount: 2,
      unresolved: [],
      warnings: [],
      replacedWarnings: [],
    });
    const user = await importWith({
      importedCount: 0,
      conflicts: [policyConflict(), { ...result.conflicts[1], conflictId: "f3" }],
    });

    await user.click(screen.getByRole("button", { name: "Keep existing" }));
    await user.click(screen.getByRole("button", { name: "Apply decisions" }));

    await screen.findByRole("button", { name: "Done" });
    expect(screen.queryByRole("button", { name: "Apply decisions" })).not.toBeInTheDocument();
    expect(screen.getByText(/Imported no firearms or policies\./)).toBeInTheDocument();
  });

  it("keeps naming firearms and accessories when the import held no policy", async () => {
    await importWith({ importedCount: 0, conflicts: result.conflicts });

    expect(screen.getByText(/Imported no firearms or accessories\./)).toBeInTheDocument();
  });
});

// ── Importing from another HoploDex database (032 FR-001, contracts/ui.md
// "Import dialog") ───────────────────────────────────────────────────────

const entry = (
  o: Partial<RecentDatabase> & Pick<RecentDatabase, "path" | "name">,
): RecentDatabase => ({
  lastOpenedAt: "2026-11-01T10:00:00Z",
  available: true,
  passphraseSaved: false,
  backups: null,
  changedSinceLeftAt: null,
  ...o,
});
const OPEN_PATH = "/d/Mine.hoplodex";
const RECENT: RecentDatabase[] = [
  entry({ path: OPEN_PATH, name: "Mine", lastOpenedAt: "2026-12-01T10:00:00Z" }),
  entry({ path: "/d/Old.hoplodex", name: "Old", lastOpenedAt: "2026-06-01T10:00:00Z" }),
  entry({
    path: "/d/Dad.hoplodex",
    name: "Dad",
    lastOpenedAt: "2026-11-20T10:00:00Z",
    passphraseSaved: true,
  }),
  entry({ path: "/d/Gone.hoplodex", name: "Gone", available: false }),
];
const SOURCE = {
  sourceId: 3,
  origin: "other" as const,
  name: "Dad",
  madeAt: null,
  sizeBytes: 1,
  upgraded: false,
  closedSourceIds: [],
};

describe("ImportDialog: Another HoploDex database (032 FR-001)", () => {
  let progress: (p: { phase: "copying"; processed: number; total: number }) => void;

  beforeEach(() => {
    vi.mocked(databasesService.getChooserState)
      .mockReset()
      .mockResolvedValue({ recent: RECENT } as never);
    vi.mocked(restoreService.onRestoreSourceProgress)
      .mockReset()
      .mockImplementation((handler) => {
        progress = handler;
        return () => {};
      });
    vi.mocked(restoreService.onRestoreSourcesClosed)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(restoreService.closeRestoreSources).mockReset().mockResolvedValue(undefined);
    vi.mocked(importDatabaseService.openImportSource).mockReset().mockResolvedValue(SOURCE);
    vi.mocked(importDatabaseService.chooseImportDatabaseFile).mockReset();
    vi.mocked(importDatabaseService.listImportRecords)
      .mockReset()
      .mockResolvedValue({
        counts: { firearms: 0, accessories: 0, policies: 0 },
        total: 0,
        rows: [],
      });
  });

  function renderDialog(open = true) {
    const session = { status: { path: OPEN_PATH } } as unknown as SessionState;
    const tree = (isOpen: boolean) => (
      <SessionContext.Provider value={session}>
        <CollectionContext.Provider value={collection}>
          <ImportDialog open={isOpen} onOpenChange={vi.fn()} />
        </CollectionContext.Provider>
      </SessionContext.Provider>
    );
    const view = render(tree(open));
    return { ...view, setOpen: (isOpen: boolean) => view.rerender(tree(isOpen)) };
  }

  async function showDatabases(user: ReturnType<typeof userEvent.setup>) {
    await user.click(screen.getByRole("radio", { name: "Another HoploDex database" }));
  }

  it("opens on spreadsheet files, today's dialog unchanged, with the source choice above it", () => {
    renderDialog();

    const choice = screen.getByRole("radiogroup", { name: "Import from" });
    expect(within(choice).getByRole("radio", { name: "Spreadsheet files" })).toBeChecked();
    expect(screen.getByRole("dialog", { name: "Import from a spreadsheet" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Choose a file…" })).toBeInTheDocument();
    expect(databasesService.getChooserState).not.toHaveBeenCalled();
  });

  it("lists the databases opened here, newest first, without the open one", async () => {
    const user = userEvent.setup();
    renderDialog();
    await showDatabases(user);

    const group = await screen.findByRole("group", { name: /Databases on this computer/ });
    const radios = within(group).getAllByRole("radio");
    expect(radios.map((radio) => radio.closest("label")?.textContent ?? "")).toEqual([
      expect.stringContaining("Dad"),
      expect.stringContaining("Gone"),
      expect.stringContaining("Old"),
    ]);
    expect(radios[0].closest("label")).toHaveTextContent("(passphrase saved)");
    expect(radios[2].closest("label")).not.toHaveTextContent("(passphrase saved)");
    expect(radios[1]).toBeDisabled();
    expect(within(group).getByText("Not found at this location")).toBeInTheDocument();
    expect(within(group).queryByText(/Mine/)).not.toBeInTheDocument();
    expect(
      screen.getByRole("dialog", { name: "Import from another database" }),
    ).toBeInTheDocument();
  });

  // 037 FR-012: an exported database nobody has opened.
  it("puts a never opened database last, and preselects it only when no other can be", async () => {
    const never = entry({ path: "/d/New.hoplodex", name: "New", lastOpenedAt: undefined });
    vi.mocked(databasesService.getChooserState).mockResolvedValue({
      recent: [never, ...RECENT],
    } as never);
    const user = userEvent.setup();
    const { unmount } = renderDialog();
    await showDatabases(user);

    const radios = await screen.findAllByRole("radio", { name: /opened/ });
    expect(radios.at(-1)).toHaveAccessibleName("New never opened here");
    expect(radios.at(-1)).not.toBeChecked();
    unmount();

    vi.mocked(databasesService.getChooserState).mockResolvedValue({
      recent: [never, entry({ path: "/d/Gone.hoplodex", name: "Gone", available: false })],
    } as never);
    renderDialog();
    await showDatabases(user);
    expect(await screen.findByRole("radio", { name: /never opened here/ })).toBeChecked();
  });

  it("opens the chosen database and shows its records under its name", async () => {
    const user = userEvent.setup();
    renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });

    await user.click(screen.getByRole("button", { name: "Open" }));

    expect(importDatabaseService.openImportSource).toHaveBeenCalledWith(SCOPE, "/d/Dad.hoplodex");
    expect(await screen.findByRole("dialog", { name: "Import from Dad" })).toBeInTheDocument();
    expect(importDatabaseService.listImportRecords).toHaveBeenCalledWith(
      SCOPE,
      3,
      "",
      "firearm",
      false,
      200,
    );
    expect(screen.getByText("This database has no firearms.")).toBeInTheDocument();
  });

  it("opens a file chosen in the OS chooser, and does nothing when it is canceled", async () => {
    const user = userEvent.setup();
    renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });

    vi.mocked(importDatabaseService.chooseImportDatabaseFile).mockResolvedValueOnce(null);
    await user.click(screen.getByRole("button", { name: "Choose another database file…" }));
    expect(importDatabaseService.openImportSource).not.toHaveBeenCalled();

    vi.mocked(importDatabaseService.chooseImportDatabaseFile).mockResolvedValueOnce({
      token: "t1",
      path: "/elsewhere/Other.hoplodex",
    });
    await user.click(screen.getByRole("button", { name: "Choose another database file…" }));
    await waitFor(() =>
      expect(importDatabaseService.openImportSource).toHaveBeenCalledWith(
        SCOPE,
        "/elsewhere/Other.hoplodex",
      ),
    );
  });

  it("shows a refusal in its own message on the dialog, and nothing for a canceled passphrase", async () => {
    const user = userEvent.setup();
    renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });

    vi.mocked(importDatabaseService.openImportSource).mockRejectedValueOnce(
      new CommandFailure({
        code: "DATABASE_DAMAGED",
        message: "That file isn't a HoploDex database.",
      }),
    );
    await user.click(screen.getByRole("button", { name: "Open" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "That file isn't a HoploDex database.",
    );

    vi.mocked(importDatabaseService.openImportSource).mockRejectedValueOnce(
      new CommandFailure({ code: "PASSPHRASE_CANCELED", message: "Canceled." }),
    );
    await user.click(screen.getByRole("button", { name: "Open" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  it("shows the copy's progress while a database opens", async () => {
    const user = userEvent.setup();
    renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });
    vi.mocked(importDatabaseService.openImportSource).mockReturnValue(new Promise(() => {}));

    await user.click(screen.getByRole("button", { name: "Open" }));
    act(() => progress({ phase: "copying", processed: 1, total: 4 }));

    expect(await screen.findByText("Copying the database to read it…")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Spreadsheet files" })).toBeDisabled();
  });

  it("follows the One Enter rule: Enter on a radio only operates it, the submit button opens", async () => {
    const user = userEvent.setup();
    renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });

    screen.getByRole("radio", { name: /Old/ }).focus();
    await user.keyboard("{Enter}");
    expect(importDatabaseService.openImportSource).not.toHaveBeenCalled();

    expect(screen.getByRole("button", { name: "Open" })).toHaveAttribute("type", "submit");
  });

  it("closes the sources with the window, and when the user goes back to spreadsheets", async () => {
    const user = userEvent.setup();
    const { setOpen } = renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });

    await user.click(screen.getByRole("radio", { name: "Spreadsheet files" }));
    expect(restoreService.closeRestoreSources).toHaveBeenCalledTimes(1);

    await showDatabases(user);
    setOpen(false);
    expect(restoreService.closeRestoreSources).toHaveBeenCalledTimes(2);
  });

  it("says a running check was stopped when the backend closes the sources", async () => {
    const user = userEvent.setup();
    let closed: (reason: string) => void = () => {};
    vi.mocked(restoreService.onRestoreSourcesClosed).mockImplementation((handler) => {
      closed = handler;
      return () => {};
    });
    vi.mocked(importDatabaseService.listImportRecords).mockResolvedValue({
      counts: { firearms: 1, accessories: 0, policies: 0 },
      total: 1,
      rows: [
        {
          kind: "firearm",
          backupId: 5,
          label: "Beretta 92",
          status: "new",
          photoCount: 0,
          documentCount: 0,
          items: [],
        },
      ],
    } as never);
    vi.mocked(importDatabaseService.checkImport).mockReturnValue(new Promise(() => {}));
    renderDialog();
    await showDatabases(user);
    await screen.findByRole("group", { name: /Databases on this computer/ });
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("checkbox", { name: /Beretta 92/ }));
    await user.click(screen.getByRole("button", { name: "Import 1 record" }));

    act(() => closed("screen-lock"));

    expect(
      await screen.findByText(/The check was stopped, so nothing was imported\./),
    ).toBeInTheDocument();
  });
});
