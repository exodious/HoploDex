import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import userEvent from "@testing-library/user-event";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { CommandFailure } from "../../services/tauriClient";
import { ExportDialog } from "./ExportDialog";
import * as importExportService from "./importExportService";
import type { ExportScope } from "./types";
import { DEFAULT_SORT } from "../browse/types";

/** The scope a mocked service receives: the test render's. */
const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("./importExportService");

/** Picks `path` in the chooser the backend opens, which answers with a token. */
async function chooseFolder(user: ReturnType<typeof userEvent.setup>, path: string) {
  vi.mocked(importExportService.chooseExportFolder).mockResolvedValueOnce({
    token: `token:${path}`,
    path,
  });
  await user.click(screen.getByRole("button", { name: "Choose a folder…" }));
}

const browse = {
  query: "",
  groupBy: undefined,
  includeDisposed: false,
  photos: "any",
  documents: "any",
  valueUpdated: "any",
  lastVerified: "any",
  storageLocation: "any",
  view: "list",
  sort: DEFAULT_SORT,
} as const;

/** 006 contracts/tauri-commands.md `get_export_scope`'s output. */
function scope(overrides: Partial<ExportScope> = {}): ExportScope {
  return {
    firearmCount: 3,
    accessoryCount: 2,
    policyCount: 0,
    includesRegistration: false,
    includesAccessories: true,
    includesStorageLocations: false,
    ...overrides,
  };
}

/** The dialog reads its counts and disclosure from `get_export_scope`
 * (006 contracts/ui-accessories.md §11), not from the collection's
 * list or `list_firearms`. */
function mockScope(forAll: ExportScope, forFiltered: ExportScope = forAll) {
  vi.mocked(importExportService.getExportScope).mockImplementation(async (_scope, input) =>
    input.scope === "filtered" ? forFiltered : forAll,
  );
}

function dialogElement(browseState: Parameters<typeof ExportDialog>[0]["browse"], open = true) {
  return (
    <CollectionContext.Provider value={{ firearms: [] } as unknown as CollectionState}>
      <ExportDialog open={open} onOpenChange={vi.fn()} browse={browseState} />
    </CollectionContext.Provider>
  );
}

/** Renders the dialog open and waits for it to show, which it does once the
 * counts are read (#116). */
async function renderDialog(browseState: Parameters<typeof ExportDialog>[0]["browse"] = browse) {
  render(dialogElement(browseState));
  await screen.findByRole("dialog", { name: "Export collection" });
}

beforeEach(() => {
  vi.mocked(importExportService.exportCollection).mockReset();
  vi.mocked(importExportService.getExportScope).mockReset();
  mockScope(scope({ includesAccessories: false }));
});

describe("ExportDialog disclosure (Constitution V: what leaves the device, and where)", () => {
  it("describes the export as not encrypted and points to encrypted backups (003 FR-031)", async () => {
    await renderDialog();

    const dialog = screen.getByRole("dialog", { name: "Export collection" });
    const description = document.getElementById(dialog.getAttribute("aria-describedby") ?? "");
    expect(description).toHaveTextContent(
      "Exports the collection to a spreadsheet. The file is not encrypted: anyone who can open it can read it. For encrypted backups of the whole database, see Database settings.",
    );
    expect(screen.getByText("not encrypted", { selector: "strong" })).toBeInTheDocument();
  });

  it("says, before anything is chosen, that the export is unencrypted and leaves HoploDex", async () => {
    await renderDialog();

    const note = screen.getByRole("note");
    expect(note).toHaveTextContent(/unencrypted/i);
    expect(note).toHaveTextContent(/spreadsheet/i);
    expect(note).toHaveTextContent(/photos/i);
    expect(note).toHaveTextContent(/outside HoploDex/i);
    expect(note).toHaveTextContent(/folder you choose/i);
  });

  it("says the documents are written with the spreadsheet and the photos, and asks nothing more (025 US2-1, US2-3)", async () => {
    const user = userEvent.setup();
    await renderDialog();
    const note = screen.getByRole("note");
    expect(note).toHaveTextContent(
      "The spreadsheet, the photos and the documents will be written to the folder you choose,",
    );

    await chooseFolder(user, "/tmp/a");

    expect(note).toHaveTextContent(
      "The spreadsheet, the photos and the documents will be written to /tmp/a,",
    );
    expect(screen.getAllByRole("note")).toHaveLength(1);
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("names the chosen destination folder in the notice before the user confirms", async () => {
    const user = userEvent.setup();
    await renderDialog();

    await chooseFolder(user, "/home/sam/Documents/backups");

    const note = screen.getByRole("note");
    expect(note).toHaveTextContent("/home/sam/Documents/backups");
    expect(note).toHaveTextContent(/unencrypted/i);
    expect(note).toHaveTextContent(/outside HoploDex/i);
    // Nothing has been written yet: this is the notice, not the outcome.
    expect(importExportService.exportCollection).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Export" })).toBeInTheDocument();
  });

  it("follows the folder as it changes", async () => {
    const user = userEvent.setup();
    await renderDialog();

    await chooseFolder(user, "/tmp/a");
    expect(screen.getByRole("note")).toHaveTextContent("/tmp/a");

    await chooseFolder(user, "/tmp/b");
    expect(screen.getByRole("note")).toHaveTextContent("/tmp/b");
    expect(screen.getByRole("note")).not.toHaveTextContent("/tmp/a");
  });
});

describe("ExportDialog registration disclosure (005 FR-020, US4-2)", () => {
  const PLAIN = "including serial numbers and values.";
  const WITH_REGISTRATION = "including serial numbers, values and registration details.";
  const filtered = { ...browse, query: "glock" };
  const none = scope({ includesAccessories: false, includesRegistration: false });
  const registered = scope({ includesAccessories: false, includesRegistration: true });

  it("ends with serial numbers and values when no firearm is registered", async () => {
    mockScope(none);
    await renderDialog();
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(PLAIN));
  });

  it("adds registration details when the export includes a registered firearm", async () => {
    mockScope(registered);
    await renderDialog();
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(WITH_REGISTRATION));
  });

  it("follows the scope: the current results decide it once they are chosen", async () => {
    const user = userEvent.setup();
    mockScope(registered, none);
    await renderDialog(filtered);
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(WITH_REGISTRATION));

    await user.click(await screen.findByRole("radio", { name: /Current results/ }));
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(PLAIN));

    await user.click(screen.getByRole("radio", { name: /Entire collection/ }));
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(WITH_REGISTRATION));
  });

  it("adds registration details when the current results hold a registered firearm", async () => {
    const user = userEvent.setup();
    mockScope(none, registered);
    await renderDialog(filtered);
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(PLAIN));

    await user.click(await screen.findByRole("radio", { name: /Current results/ }));
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(WITH_REGISTRATION));
  });
});

// 006 contracts/ui-accessories.md §11 (006 FR-020, FR-021).
describe("ExportDialog with accessories (006 US5)", () => {
  const filtered = { ...browse, query: "glock" };

  /** The sentence of the privacy note that holds `phrase`. */
  function sentenceWith(phrase: string): string | undefined {
    const text = screen.getByRole("note").textContent ?? "";
    return text.split(/(?<=\.)\s+/).find((sentence) => sentence.includes(phrase));
  }

  it("reads the whole collection's counts from get_export_scope", async () => {
    mockScope(scope({ firearmCount: 3, accessoryCount: 2 }));
    await renderDialog();

    expect(
      await screen.findByText(/3 firearms, 2 accessories and 0 insurance policies/),
    ).toBeInTheDocument();
    expect(importExportService.getExportScope).toHaveBeenCalledWith(
      SCOPE,
      expect.objectContaining({ scope: "all" }),
    );
  });

  // 001 US5, filtered export edge case
  it("shows each scope's own counts, asking for the filtered one with the current filter", async () => {
    mockScope(
      scope({ firearmCount: 3, accessoryCount: 2 }),
      scope({ firearmCount: 5, accessoryCount: 4 }),
    );
    await renderDialog(filtered);

    expect(
      await screen.findByRole("radio", {
        name: /Entire collection.*3 firearms, 2 accessories and 0 insurance policies/,
      }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole("radio", {
        name: /Current results.*5 firearms, 4 accessories and 0 insurance policies/,
      }),
    ).toBeInTheDocument();
    expect(importExportService.getExportScope).toHaveBeenCalledWith(SCOPE, {
      scope: "filtered",
      filter: expect.objectContaining({ query: "glock" }),
    });
  });

  it("hints that the current results include what is mounted on them, only for that scope", async () => {
    const user = userEvent.setup();
    await renderDialog(filtered);
    const hint =
      "Includes everything mounted on these firearms, the insurance policies they’re scheduled under, and every policy with unscheduled coverage.";
    expect(screen.queryByText(hint)).not.toBeInTheDocument();

    await user.click(await screen.findByRole("radio", { name: /Current results/ }));
    expect(screen.getByText(hint)).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: /Entire collection/ }));
    expect(screen.queryByText(hint)).not.toBeInTheDocument();
  });

  it("names accessories, with their serial numbers, values, photos and documents, when the export includes one", async () => {
    mockScope(scope({ includesAccessories: true, includesRegistration: false }));
    await renderDialog();

    await waitFor(() =>
      expect(screen.getByRole("note")).toHaveTextContent(
        "accessories, with their serial numbers, values, photos and documents",
      ),
    );
  });

  // 029 FR-013
  it("names storage locations and their notes only when the export includes one", async () => {
    mockScope(scope({ includesStorageLocations: true }));
    await renderDialog();
    await waitFor(() =>
      expect(screen.getByRole("note")).toHaveTextContent(
        "storage locations, with their names and notes, and where each firearm and accessory is kept",
      ),
    );

    cleanup();
    mockScope(scope({ includesStorageLocations: false }));
    await renderDialog();
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(/serial numbers/));
    expect(screen.getByRole("note")).not.toHaveTextContent(/storage locations/);
  });

  it("words the accessories and the registration details in one sentence", async () => {
    mockScope(scope({ includesAccessories: true, includesRegistration: true }));
    await renderDialog();

    await waitFor(() =>
      expect(screen.getByRole("note")).toHaveTextContent(
        "accessories, with their serial numbers, values, photos and documents",
      ),
    );
    const sentence = sentenceWith(
      "accessories, with their serial numbers, values, photos and documents",
    );
    expect(sentence).toContain("registration details");
  });

  it("says nothing of accessories when the scope has none", async () => {
    mockScope(scope({ accessoryCount: 0, includesAccessories: false }));
    await renderDialog();

    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(/serial numbers/));
    expect(screen.getByRole("note")).not.toHaveTextContent(/accessories/i);
  });

  it("follows the scope for the accessories disclosure", async () => {
    const user = userEvent.setup();
    mockScope(
      scope({ includesAccessories: true }),
      scope({ accessoryCount: 0, includesAccessories: false }),
    );
    await renderDialog(filtered);
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(/accessories, with/));

    await user.click(await screen.findByRole("radio", { name: /Current results/ }));
    await waitFor(() => expect(screen.getByRole("note")).not.toHaveTextContent(/accessories/i));
  });

  it("lists both file names when a CSV export wrote an accessory file", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue({
      spreadsheetPath: "/out/hoplodex-export-20261001-120000.csv",
      accessorySpreadsheetPath: "/out/hoplodex-export-20261001-120000-accessories.csv",
      photosFolderPath: "/out/hoplodex-export-20261001-120000_photos",
      documentsFolderPath: "/out/hoplodex-export-20261001-120000_documents",
      exportedFirearmCount: 3,
      exportedAccessoryCount: 2,
      exportedPhotoCount: 1,
      exportedDocumentCount: 1,
      exportedPolicyCount: 0,
      exportedStorageLocationCount: 0,
      policySpreadsheetPath: null,
      storageLocationSpreadsheetPath: null,
    });
    await renderDialog();

    await chooseFolder(user, "/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByText("/out/hoplodex-export-20261001-120000.csv")).toBeInTheDocument();
    expect(
      screen.getByText("/out/hoplodex-export-20261001-120000-accessories.csv"),
    ).toBeInTheDocument();
  });

  it("lists one spreadsheet when there is no accessory file (a workbook, or no accessory)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue({
      spreadsheetPath: "/out/hoplodex-export-20261001-120000.xlsx",
      accessorySpreadsheetPath: null,
      photosFolderPath: "/out/hoplodex-export-20261001-120000_photos",
      documentsFolderPath: "/out/hoplodex-export-20261001-120000_documents",
      exportedFirearmCount: 3,
      exportedAccessoryCount: 2,
      exportedPhotoCount: 1,
      exportedDocumentCount: 1,
      exportedPolicyCount: 0,
      exportedStorageLocationCount: 0,
      policySpreadsheetPath: null,
      storageLocationSpreadsheetPath: null,
    });
    await renderDialog();

    await chooseFolder(user, "/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(
      await screen.findByText("/out/hoplodex-export-20261001-120000.xlsx"),
    ).toBeInTheDocument();
    expect(screen.queryByText(/-accessories\.csv/)).not.toBeInTheDocument();
  });
});

// 016 contracts/ui.md §1 (016 FR-005, FR-006).
describe("ExportDialog with insurance policies (016 US3)", () => {
  const POLICY_SENTENCE =
    "Insurance policies go too, with their policy numbers, the company’s and agent’s contacts and their documents.";

  it("counts the policies the scope exports (016 US3-2)", async () => {
    mockScope(scope({ firearmCount: 49, accessoryCount: 24, policyCount: 5 }));
    await renderDialog();

    expect(
      await screen.findByText("Exports 49 firearms, 24 accessories and 5 insurance policies."),
    ).toBeInTheDocument();
  });

  it("counts one policy in the singular", async () => {
    mockScope(scope({ firearmCount: 1, accessoryCount: 1, policyCount: 1 }));
    await renderDialog();

    expect(
      await screen.findByText("Exports 1 firearm, 1 accessory and 1 insurance policy."),
    ).toBeInTheDocument();
  });

  // 016 US3-1, SC-004: whenever, and only when, the scope exports a policy.
  it("names policy numbers and contacts in its own sentence when the scope holds a policy", async () => {
    mockScope(scope({ policyCount: 2 }));
    await renderDialog();

    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(POLICY_SENTENCE));
  });

  it("says nothing of policies when the scope holds none", async () => {
    mockScope(scope({ policyCount: 0 }));
    await renderDialog();

    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(/serial numbers/));
    expect(screen.getByRole("note")).not.toHaveTextContent(/polic/i);
  });

  it("names policies when the scope couldn't be read, rather than leave them out", async () => {
    vi.mocked(importExportService.getExportScope).mockRejectedValue(
      new CommandFailure({ code: "INTERNAL_ERROR", message: "no" }),
    );
    await renderDialog();

    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(POLICY_SENTENCE));
  });

  it("follows the chosen scope for the policies sentence (016 US3-3)", async () => {
    const user = userEvent.setup();
    mockScope(scope({ policyCount: 3 }), scope({ policyCount: 0 }));
    await renderDialog({ ...browse, query: "glock" });
    await waitFor(() => expect(screen.getByRole("note")).toHaveTextContent(POLICY_SENTENCE));

    await user.click(await screen.findByRole("radio", { name: /Current results/ }));
    await waitFor(() => expect(screen.getByRole("note")).not.toHaveTextContent(/polic/i));
  });

  it("describes the whole collection as including insurance policies", async () => {
    mockScope(scope({ policyCount: 3 }));
    await renderDialog({ ...browse, query: "glock" });

    expect(
      await screen.findByText(
        "Every firearm, accessory and insurance policy, including disposed ones.",
      ),
    ).toBeInTheDocument();
  });

  // 016 FR-006.
  it("counts the exported policies and lists the policy file", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue({
      spreadsheetPath: "/out/x.csv",
      accessorySpreadsheetPath: null,
      policySpreadsheetPath: "/out/x-policies.csv",
      storageLocationSpreadsheetPath: null,
      photosFolderPath: "/out/x_photos",
      documentsFolderPath: "/out/x_documents",
      exportedFirearmCount: 49,
      exportedAccessoryCount: 24,
      exportedPolicyCount: 5,
      exportedStorageLocationCount: 0,
      exportedPhotoCount: 61,
      exportedDocumentCount: 5,
    });
    mockScope(scope({ policyCount: 5 }));
    await renderDialog();

    await chooseFolder(user, "/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(
      await screen.findByText(
        "Exported 49 firearms, 24 accessories, 5 insurance policies, 61 photos and 5 documents.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Firearms")).toBeInTheDocument();
    expect(screen.getByText("Policies")).toBeInTheDocument();
    expect(screen.getByText("/out/x-policies.csv")).toBeInTheDocument();
    // 025 FR-008: the documents folder, after the photos'.
    expect(screen.getByText("Documents").nextElementSibling).toHaveTextContent("/out/x_documents");
  });

  it("leaves policies out of the headline when none were exported", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue({
      spreadsheetPath: "/out/x.xlsx",
      accessorySpreadsheetPath: null,
      policySpreadsheetPath: null,
      storageLocationSpreadsheetPath: null,
      photosFolderPath: "/out/x_photos",
      documentsFolderPath: "/out/x_documents",
      exportedFirearmCount: 3,
      exportedAccessoryCount: 2,
      exportedPolicyCount: 0,
      exportedStorageLocationCount: 0,
      exportedPhotoCount: 1,
      exportedDocumentCount: 1,
    });
    await renderDialog();

    await chooseFolder(user, "/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(
      await screen.findByText("Exported 3 firearms, 2 accessories, 1 photo and 1 document."),
    ).toBeInTheDocument();
  });
});

// Code scanning alert paths/cwe-73 on export_collection_stoppable: the folder is
// only ever the answer to the chooser the backend opens, sent back as its token.
describe("ExportDialog folder from the backend's chooser", () => {
  it("has no field to type a folder into, and asks for one before exporting", async () => {
    const user = userEvent.setup();
    await renderDialog();

    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getByText("No folder chosen")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByText("Choose the folder to save the export in.")).toBeInTheDocument();
    expect(importExportService.exportCollection).not.toHaveBeenCalled();
  });

  it("asks the backend for the folder and sends only its token", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue({
      spreadsheetPath: "/out/a.csv",
      accessorySpreadsheetPath: null,
      photosFolderPath: "/out/a_photos",
      documentsFolderPath: "/out/a_documents",
      exportedFirearmCount: 1,
      exportedAccessoryCount: 0,
      exportedPhotoCount: 0,
      exportedDocumentCount: 0,
      exportedPolicyCount: 0,
      exportedStorageLocationCount: 0,
      policySpreadsheetPath: null,
      storageLocationSpreadsheetPath: null,
    });
    await renderDialog();

    await chooseFolder(user, "/out");
    expect(importExportService.chooseExportFolder).toHaveBeenCalledWith(SCOPE);
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(importExportService.exportCollection).toHaveBeenCalledWith(SCOPE, {
      format: "csv",
      folderToken: "token:/out",
      scope: "all",
      filter: undefined,
    });
  });

  it("keeps the folder when the chooser is canceled", async () => {
    const user = userEvent.setup();
    await renderDialog();
    await chooseFolder(user, "/out");

    vi.mocked(importExportService.chooseExportFolder).mockResolvedValueOnce(null);
    await user.click(screen.getByRole("button", { name: "Choose a folder…" }));

    expect(screen.getByRole("note")).toHaveTextContent("/out");
  });

  it("keeps the folder after a failed export, for another try", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockRejectedValue(
      new CommandFailure({ code: "DISK_FULL", message: "The disk is full." }),
    );
    await renderDialog();
    await chooseFolder(user, "/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    expect(screen.getByRole("note")).toHaveTextContent("/out");
  });
});

// 011 US1-8, 011 FR-004: inside a Flatpak a destination outside every grant is refused before
// anything is written (011 contracts/tauri-commands.md, "Commands that check reach").
describe("ExportDialog refused as out of reach (011 US1-8, 011 FR-004)", () => {
  it("shows the backend's message and stays open for another folder", async () => {
    const user = userEvent.setup();
    const message =
      "This copy of HoploDex is a Flatpak, and it can only reach the HoploDex folder in your Documents folder (/home/sam/Documents/HoploDex) and removable drives, so it can't use /srv/out. Move the file into /home/sam/Documents/HoploDex or onto a removable drive, or give HoploDex access to /srv/out by running: flatpak override --user --filesystem=/srv/out io.github.exodious.HoploDex and then restarting HoploDex.";
    vi.mocked(importExportService.exportCollection).mockRejectedValue(
      new CommandFailure({
        code: "LOCATION_OUT_OF_REACH",
        message,
        details: {
          path: "/srv/out",
          folder: "/srv/out",
          grants: ["/home/sam/Documents/HoploDex", "/media", "/run/media"],
        },
      }),
    );
    await renderDialog();

    await chooseFolder(user, "/srv/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("button", { name: "Export" })).toBeEnabled();
  });
});

// 001 spec.md US5, the filtered-export edge case: only the
// current search results are exported when the user asks for them.
describe("ExportDialog exporting the current results (001 US5, filtered export)", () => {
  const filtered = { ...browse, query: "glock" };
  const exported = {
    spreadsheetPath: "/out/hoplodex-export-20261001-120000.csv",
    accessorySpreadsheetPath: null,
    photosFolderPath: "/out/hoplodex-export-20261001-120000_photos",
    documentsFolderPath: "/out/hoplodex-export-20261001-120000_documents",
    exportedFirearmCount: 1,
    exportedAccessoryCount: 0,
    exportedPhotoCount: 0,
    exportedDocumentCount: 0,
    exportedPolicyCount: 0,
    exportedStorageLocationCount: 0,
    policySpreadsheetPath: null,
    storageLocationSpreadsheetPath: null,
  };

  // 022 US3-5, FR-012: the spreadsheet lists them in the page's order.
  it("sends the page's sort with the current results", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue(exported);
    const sort = { by: "estimated_value", direction: "desc" } as const;
    await renderDialog({ ...filtered, sort });
    await chooseFolder(user, "/out");
    await user.click(await screen.findByRole("radio", { name: /Current results/ }));

    await user.click(screen.getByRole("button", { name: "Export" }));

    await screen.findByText("/out/hoplodex-export-20261001-120000.csv");
    expect(importExportService.exportCollection).toHaveBeenCalledWith(
      SCOPE,
      expect.objectContaining({ scope: "filtered", filter: expect.objectContaining({ sort }) }),
    );
  });

  // 022 FR-012: a grouped page exports group by group.
  it("sends the page's grouping with its sort", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue(exported);
    const sort = { by: "estimated_value", direction: "desc" } as const;
    await renderDialog({ ...filtered, groupBy: "type", sort });
    await chooseFolder(user, "/out");
    await user.click(await screen.findByRole("radio", { name: /Current results/ }));

    await user.click(screen.getByRole("button", { name: "Export" }));

    await screen.findByText("/out/hoplodex-export-20261001-120000.csv");
    expect(importExportService.exportCollection).toHaveBeenCalledWith(SCOPE, {
      format: "csv",
      folderToken: "token:/out",
      scope: "filtered",
      filter: {
        query: "glock",
        includeDisposed: false,
        photos: "any",
        documents: "any",
        groupBy: "type",
        sort,
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      },
    });
  });

  // 022 contracts/ui-sort.md §6: the sort narrows nothing.
  it("doesn't offer the current results for a sort alone", async () => {
    await renderDialog({ ...browse, sort: { by: "acquisition_date", direction: "desc" } });
    expect(screen.queryByRole("radio", { name: /Current results/ })).not.toBeInTheDocument();
  });

  it("sends scope filtered with the page's search when the current results are chosen", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue(exported);
    await renderDialog(filtered);
    await chooseFolder(user, "/out");
    await user.click(await screen.findByRole("radio", { name: /Current results/ }));

    await user.click(screen.getByRole("button", { name: "Export" }));

    await screen.findByText("/out/hoplodex-export-20261001-120000.csv");
    expect(importExportService.exportCollection).toHaveBeenCalledTimes(1);
    expect(importExportService.exportCollection).toHaveBeenCalledWith(SCOPE, {
      format: "csv",
      folderToken: "token:/out",
      scope: "filtered",
      filter: {
        query: "glock",
        includeDisposed: false,
        photos: "any",
        documents: "any",
        sort: DEFAULT_SORT,
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      },
    });
  });

  it("sends scope all, with no filter, when the entire collection stays chosen", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportCollection).mockResolvedValue(exported);
    await renderDialog(filtered);
    await chooseFolder(user, "/out");

    await user.click(screen.getByRole("button", { name: "Export" }));

    await screen.findByText("/out/hoplodex-export-20261001-120000.csv");
    expect(importExportService.exportCollection).toHaveBeenCalledWith(SCOPE, {
      format: "csv",
      folderToken: "token:/out",
      scope: "all",
      filter: undefined,
    });
  });
});

// #116: a centered dialog that opens and then grows moves, so the counts and the
// disclosure that lengthen it are read before it shows.
describe("ExportDialog opens at the size it keeps (#116)", () => {
  const filtered = { ...browse, query: "glock" };
  /** A `get_export_scope` that answers when the test says so. */
  function holdScopes() {
    const answers: Record<"all" | "filtered", (scope: ExportScope) => void> = {
      all: () => {},
      filtered: () => {},
    };
    vi.mocked(importExportService.getExportScope).mockImplementation(
      (_scope, input) =>
        new Promise((resolve) => {
          answers[input.scope] = resolve;
        }),
    );
    return answers;
  }

  it("shows nothing until the counts are read, then opens with them in its first render", async () => {
    const answers = holdScopes();
    render(dialogElement(browse));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await act(async () => answers.all(scope({ firearmCount: 3, accessoryCount: 2 })));

    const dialog = screen.getByRole("dialog", { name: "Export collection" });
    expect(
      within(dialog).getByText("Exports 3 firearms, 2 accessories and 0 insurance policies."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("note")).toHaveTextContent("and accessories, with");
  });

  it("waits for the current results' counts too when a filter is active", async () => {
    const answers = holdScopes();
    render(dialogElement(filtered));

    await act(async () => answers.all(scope({ firearmCount: 3, accessoryCount: 2 })));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await act(async () => answers.filtered(scope({ firearmCount: 1, accessoryCount: 0 })));
    const dialog = screen.getByRole("dialog", { name: "Export collection" });
    expect(
      within(dialog).getByRole("radio", {
        name: /Entire collection.*3 firearms, 2 accessories and 0 insurance policies/,
      }),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByRole("radio", {
        name: /Current results.*1 firearm, 0 accessories and 0 insurance policies/,
      }),
    ).toBeInTheDocument();
  });

  it("opens with the note naming everything when reading the counts fails", async () => {
    vi.mocked(importExportService.getExportScope).mockRejectedValue(new Error("no"));
    render(dialogElement(browse));

    const dialog = await screen.findByRole("dialog", { name: "Export collection" });
    expect(within(dialog).getByRole("note")).toHaveTextContent("and accessories, with");
  });

  it("opens anyway when reading is slow, and fills the counts in when they come", async () => {
    const answers = holdScopes();
    render(dialogElement(browse));

    expect(await screen.findByRole("dialog", { name: "Export collection" })).toBeInTheDocument();
    expect(screen.queryByText(/^Exports \d+ firearm/)).not.toBeInTheDocument();
    await act(async () => answers.all(scope({ firearmCount: 3, accessoryCount: 2 })));
    expect(
      screen.getByText("Exports 3 firearms, 2 accessories and 0 insurance policies."),
    ).toBeInTheDocument();
  });

  it("reads again at the next opening, and shows nothing stale while it does", async () => {
    mockScope(scope({ firearmCount: 3, accessoryCount: 2 }));
    const view = render(dialogElement(browse));
    await screen.findByRole("dialog", { name: "Export collection" });

    view.rerender(dialogElement(browse, false));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    const answers = holdScopes();
    view.rerender(dialogElement(browse));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await act(async () => answers.all(scope({ firearmCount: 4, accessoryCount: 2 })));
    expect(
      screen.getByText("Exports 4 firearms, 2 accessories and 0 insurance policies."),
    ).toBeInTheDocument();
    expect(importExportService.getExportScope).toHaveBeenCalledTimes(2);
  });
});

// 021 FR-012, contracts/ui-filters.md §6: "Current results" follows the photo filter.
describe("ExportDialog with the photo filter (021 US3-9)", () => {
  const description = async () => {
    const option = await screen.findByRole("radio", { name: /Current results/ });
    return option.closest("label")?.textContent ?? "";
  };

  it("offers the current results for a documents filter alone and sends it (034 US3-8, FR-010)", async () => {
    await renderDialog({ ...browse, documents: "without" });
    expect(await description()).toContain("Active firearms without documents.");
    expect(importExportService.getExportScope).toHaveBeenCalledWith(
      expect.anything(),
      expect.objectContaining({
        scope: "filtered",
        filter: expect.objectContaining({ documents: "without", photos: "any" }),
      }),
    );
  });

  it("offers the current results for a photo filter alone and sends it", async () => {
    await renderDialog({ ...browse, photos: "without" });
    expect(await description()).toContain("Active firearms without photos.");
    expect(importExportService.getExportScope).toHaveBeenCalledWith(expect.anything(), {
      scope: "filtered",
      filter: {
        query: undefined,
        includeDisposed: false,
        photos: "without",
        documents: "any",
        sort: DEFAULT_SORT,
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      },
    });
  });

  it.each([
    [{ photos: "with" as const }, "Active firearms with photos."],
    // 034 FR-010: after the photos words, before the dates'.
    [{ documents: "with" as const }, "Active firearms with documents."],
    [{ documents: "without" as const }, "Active firearms without documents."],
    [
      { photos: "with" as const, documents: "without" as const },
      "Active firearms with photos without documents.",
    ],
    [
      { query: "colt", documents: "with" as const },
      "Firearms matching “colt” with documents, not counting disposed ones.",
    ],
    [{ photos: "with" as const, includeDisposed: true }, "Firearms with photos."],
    [{ query: "colt" }, "Firearms matching “colt”, not counting disposed ones."],
    [
      { query: "colt", photos: "with" as const },
      "Firearms matching “colt” with photos, not counting disposed ones.",
    ],
    [
      { query: "colt", photos: "without" as const, includeDisposed: true },
      "Firearms matching “colt” without photos.",
    ],
  ])("describes %o as %s", async (state, text) => {
    await renderDialog({ ...browse, ...state });
    expect(await description()).toContain(text);
  });
});

// 023 FR-015: "Current results" follows the date filters too.
describe("ExportDialog with the date filters (023 US2-5)", () => {
  const description = async () => {
    const option = await screen.findByRole("radio", { name: /Current results/ });
    return option.closest("label")?.textContent ?? "";
  };

  it("offers the current results for a date filter alone and sends it", async () => {
    await renderDialog({ ...browse, valueUpdated: "over" });
    expect(await description()).toContain("Active firearms whose value is out of date.");
    expect(importExportService.getExportScope).toHaveBeenCalledWith(expect.anything(), {
      scope: "filtered",
      filter: expect.objectContaining({
        valueUpdated: "over",
        lastVerified: "any",
        storageLocation: "any",
      }),
    });
  });

  it.each([
    [{ lastVerified: "over" as const }, "Active firearms due for a check."],
    [
      { photos: "with" as const, valueUpdated: "over" as const, lastVerified: "over" as const },
      "Active firearms with photos whose value is out of date and due for a check.",
    ],
  ])("describes %o as %s", async (state, text) => {
    await renderDialog({ ...browse, ...state });
    expect(await description()).toContain(text);
  });
});

/** Picks `path` as the new database's folder, in the chooser the backend opens. */
async function chooseDatabaseFolder(user: ReturnType<typeof userEvent.setup>, path: string) {
  vi.mocked(importExportService.chooseExportDatabaseFolder).mockResolvedValueOnce({
    token: `database:${path}`,
    path,
  });
  await user.click(screen.getByRole("button", { name: "Choose a folder…" }));
}

describe("ExportDialog to a new database (037)", () => {
  const written = {
    path: "/out/Copy.hoplodex",
    name: "Copy",
    firearms: 3,
    accessories: 2,
    policies: 1,
    storageLocations: 0,
    photos: 4,
    documents: 1,
    unmounted: [],
  };

  beforeEach(() => {
    vi.mocked(importExportService.exportToNewDatabase).mockReset();
    vi.mocked(importExportService.chooseExportDatabaseFolder).mockReset();
  });

  async function chooseDatabase(user: ReturnType<typeof userEvent.setup>) {
    await user.click(screen.getByRole("radio", { name: "A new HoploDex database" }));
  }

  it("keeps spreadsheets as the first choice and swaps the format and warning for a name and folder (037 FR-001, FR-002)", async () => {
    const user = userEvent.setup();
    await renderDialog();
    expect(screen.getByRole("radio", { name: "Spreadsheet files" })).toBeChecked();
    expect(screen.getByText("Format")).toBeInTheDocument();

    await chooseDatabase(user);

    expect(screen.queryByText("Format")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Name/ })).toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent(/encrypted with its own passphrase/);
    expect(screen.getByRole("note")).not.toHaveTextContent(/unencrypted/);
  });

  it("exports the chosen scope with the name and the folder's token, and says what was copied and where (037 FR-012)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportToNewDatabase).mockResolvedValue(written);
    await renderDialog();
    await chooseDatabase(user);

    await user.type(screen.getByRole("textbox", { name: /Name/ }), "Copy");
    await chooseDatabaseFolder(user, "/out");
    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(importExportService.exportToNewDatabase).toHaveBeenCalledWith(SCOPE, {
      name: "Copy",
      folderToken: "database:/out",
      scope: "all",
      filter: undefined,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Exported 3 firearms, 2 accessories, 1 insurance policy, 4 photos and 1 document to “Copy”.",
    );
    expect(screen.getByText("/out/Copy.hoplodex")).toBeInTheDocument();
    expect(screen.getByText(/doesn’t keep/)).toBeInTheDocument();
  });

  it("says how many items arrived unmounted (037 FR-009)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportToNewDatabase).mockResolvedValue({
      ...written,
      unmounted: ["Leupold: It was mounted on Colt. It arrives unmounted."],
    });
    await renderDialog();
    await chooseDatabase(user);
    await user.type(screen.getByRole("textbox", { name: /Name/ }), "Copy");
    await chooseDatabaseFolder(user, "/out");

    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByText(/1 item arrived unmounted/)).toBeInTheDocument();
    expect(screen.getByText(/Leupold: It was mounted on Colt/)).toBeInTheDocument();
  });

  it("asks for a name and a folder before it asks the backend anything", async () => {
    const user = userEvent.setup();
    await renderDialog();
    await chooseDatabase(user);

    await user.click(screen.getByRole("button", { name: "Export" }));
    expect(await screen.findByText("Enter a name.")).toBeInTheDocument();

    await user.type(screen.getByRole("textbox", { name: /Name/ }), "Copy");
    await user.click(screen.getByRole("button", { name: "Export" }));
    expect(await screen.findByText("Choose the folder for the new database.")).toBeInTheDocument();
    expect(importExportService.exportToNewDatabase).not.toHaveBeenCalled();
  });

  it("stays as it was, without an error, when the passphrase dialog is canceled (037 FR-005)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportToNewDatabase).mockRejectedValue(
      new CommandFailure({ code: "PASSPHRASE_CANCELED", message: "Canceled." }),
    );
    await renderDialog();
    await chooseDatabase(user);
    await user.type(screen.getByRole("textbox", { name: /Name/ }), "Copy");
    await chooseDatabaseFolder(user, "/out");

    await user.click(screen.getByRole("button", { name: "Export" }));

    await waitFor(() => expect(importExportService.exportToNewDatabase).toHaveBeenCalled());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Name/ })).toHaveValue("Copy");
    expect(screen.getByRole("button", { name: "Export" })).toBeEnabled();
  });

  it("shows a name that already has a file on the name field (037 US4-4)", async () => {
    const user = userEvent.setup();
    vi.mocked(importExportService.exportToNewDatabase).mockRejectedValue(
      new CommandFailure({
        code: "DATABASE_EXISTS",
        message: "A database with that name is already there.",
      }),
    );
    await renderDialog();
    await chooseDatabase(user);
    await user.type(screen.getByRole("textbox", { name: /Name/ }), "Copy");
    await chooseDatabaseFolder(user, "/out");

    await user.click(screen.getByRole("button", { name: "Export" }));

    expect(
      await screen.findByText("A database with that name is already there."),
    ).toBeInTheDocument();
  });
});

describe("ExportDialog progress in view (037 FR-015)", () => {
  it.each(["Spreadsheet files", "A new HoploDex database"])(
    "scrolls the progress bar into view when an export to %s starts",
    async (destination) => {
      const user = userEvent.setup();
      const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
      const running = new Promise<never>(() => {});
      vi.mocked(importExportService.exportCollection).mockReturnValue(running);
      vi.mocked(importExportService.exportToNewDatabase).mockReturnValue(running);
      await renderDialog();
      await user.click(screen.getByRole("radio", { name: destination }));
      if (destination === "A new HoploDex database") {
        await user.type(screen.getByRole("textbox", { name: /Name/ }), "Copy");
        await chooseDatabaseFolder(user, "/tmp/a");
      } else {
        await chooseFolder(user, "/tmp/a");
      }
      scrolled.mockClear();

      await user.click(screen.getByRole("button", { name: "Export" }));

      const bar = screen.getByRole("progressbar", { name: "Export progress" });
      expect(scrolled).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
      expect(scrolled.mock.contexts[0]).toContainElement(bar);
      scrolled.mockRestore();
    },
  );
});
