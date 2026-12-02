import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import { CommandFailure } from "../../services/tauriClient";
import { ToastContext } from "../../components/toastContext";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import type { RestoreSourceInfo } from "../restore/types";
import { ImportSelection, MAX_ROWS } from "./ImportSelection";
import * as importDatabaseService from "./importDatabaseService";
import type { ImportCheck, ImportList, ImportRow } from "./types";

vi.mock("./importDatabaseService");

const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });
const SOURCE: RestoreSourceInfo = {
  sourceId: 7,
  origin: "other",
  name: "Dad's collection",
  madeAt: null,
  sizeBytes: 1,
  upgraded: false,
  closedSourceIds: [],
};
const QUESTION = "This record is already here. Replace it, or add it as a new record?";

function row(o: Partial<ImportRow> & Pick<ImportRow, "backupId" | "label">): ImportRow {
  return {
    kind: "firearm",
    serialNumber: null,
    photoCount: 0,
    documentCount: 0,
    status: "new",
    blockedReason: null,
    matchedLabel: null,
    matchedBy: null,
    addAsNew: "allowed",
    addAsNewReason: null,
    policyLabel: null,
    items: [],
    ...o,
  };
}

const SCOPE_ITEM = row({ kind: "accessory", backupId: 101, label: "Leupold scope" });
const FIREARMS: ImportRow[] = [
  row({
    backupId: 1,
    label: "Colt Python",
    serialNumber: "CP1",
    photoCount: 2,
    documentCount: 1,
    items: [SCOPE_ITEM],
  }),
  row({
    backupId: 2,
    label: "Glock 19",
    serialNumber: "G19",
    status: "here",
    matchedLabel: "Glock 19 (G19)",
    matchedBy: "serial",
  }),
  row({
    backupId: 3,
    label: "Ruger 10/22",
    status: "here",
    matchedLabel: "Ruger 10/22",
    matchedBy: "identifier",
    addAsNew: "forbidden",
    addAsNewReason: "An active firearm has the same make, model and serial number.",
  }),
  row({
    backupId: 4,
    label: "Sig P320",
    status: "blocked",
    blockedReason: "Its identifier is held by an accessory here.",
  }),
  row({ backupId: 5, label: "Beretta 92" }),
];
const ACCESSORIES = [row({ kind: "accessory", backupId: 201, label: "Holosun red dot" })];
const POLICIES = [
  row({
    kind: "policy",
    backupId: 301,
    label: "Home cover",
    status: "here",
    matchedLabel: "Home cover",
    matchedBy: "name",
    addAsNew: "forbidden",
  }),
];

/** The other database: 5 firearms, 1 accessory, 1 policy; the page's search,
 * kind and filter applied as the backend would. */
function fakeList(
  rows = { firearm: FIREARMS, accessory: ACCESSORIES, policy: POLICIES },
): typeof importDatabaseService.listImportRecords {
  return (_scope, _id, query, kind, hideHere, limit) => {
    const q = query.trim().toLowerCase();
    const matching = rows[kind].filter(
      (r) =>
        (q === "" || r.label.toLowerCase().includes(q) || r.serialNumber?.toLowerCase() === q) &&
        !(hideHere && r.status === "here"),
    );
    const list: ImportList = {
      counts: {
        firearms: rows.firearm.length,
        accessories: rows.accessory.length,
        policies: rows.policy.length,
      },
      total: matching.length,
      rows: matching.slice(0, limit),
    };
    return Promise.resolve(list);
  };
}

const NOTHING_TO_ASK: ImportCheck = {
  policyQuestions: [],
  replaces: [],
  unmounted: [],
  refusals: [],
  notes: [],
};
const RESULT = {
  created: { firearms: 1, accessories: 0, policies: 0 },
  replaced: { firearms: 0, accessories: 0, policies: 0 },
  photos: 2,
  documents: 1,
  mounts: 0,
  notes: ["Nickname “Old faithful” was left empty because it is used here."],
};

const refresh = vi.fn().mockResolvedValue(undefined);
const collection = { refresh } as unknown as CollectionState;

function setup() {
  const onClose = vi.fn();
  const notify = vi.fn();
  render(
    <ToastContext.Provider value={notify}>
      <CollectionContext.Provider value={collection}>
        <ImportSelection source={SOURCE} onClose={onClose} />
      </CollectionContext.Provider>
    </ToastContext.Provider>,
  );
  return { onClose, notify, user: userEvent.setup() };
}

const listCalls = () => vi.mocked(importDatabaseService.listImportRecords).mock.calls;
const box = (name: string) => screen.findByRole("checkbox", { name });
const importButton = (n: number) =>
  screen.getByRole("button", { name: `Import ${n} record${n === 1 ? "" : "s"}` });

/** Radix Select under jsdom: open with a pointer, choose with one. */
async function chooseOption(trigger: HTMLElement, name: RegExp | string) {
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: "mouse" });
  const option = await screen.findByRole("option", { name });
  fireEvent.pointerDown(option);
  fireEvent.click(option);
  await waitFor(() => expect(screen.queryByRole("listbox")).not.toBeInTheDocument());
}

describe("ImportSelection (032 FR-006, FR-009, contracts/ui.md 'The selection screen')", () => {
  beforeEach(() => {
    vi.mocked(importDatabaseService.listImportRecords).mockReset().mockImplementation(fakeList());
    vi.mocked(importDatabaseService.checkImport).mockReset().mockResolvedValue(NOTHING_TO_ASK);
    vi.mocked(importDatabaseService.applyImport).mockReset().mockResolvedValue(RESULT);
    refresh.mockClear();
  });

  it("lists the firearms on first open with limit 200 (one constant) and counts every kind", async () => {
    setup();

    await box("Colt Python");
    expect(MAX_ROWS).toBe(200);
    expect(listCalls()[0]).toEqual([SCOPE, 7, "", "firearm", false, MAX_ROWS]);
    expect(screen.getByRole("radio", { name: "Firearms (5)" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Accessories (1)" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Policies (1)" })).toBeInTheDocument();
  });

  it("searches, switches and filters through the backend, once typing pauses", async () => {
    const { user } = setup();
    await box("Colt Python");
    const calls = listCalls().length;

    await user.type(screen.getByRole("searchbox", { name: "Search" }), "glock");
    await waitFor(() =>
      expect(listCalls().at(-1)).toEqual([SCOPE, 7, "glock", "firearm", false, MAX_ROWS]),
    );
    // One request for the pause, not one per key.
    expect(listCalls().length).toBe(calls + 1);
    expect(screen.queryByRole("checkbox", { name: "Colt Python" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "Accessories (1)" }));
    await waitFor(() =>
      expect(listCalls().at(-1)).toEqual([SCOPE, 7, "glock", "accessory", false, MAX_ROWS]),
    );

    await user.click(screen.getByRole("radio", { name: "Hide" }));
    await waitFor(() =>
      expect(listCalls().at(-1)).toEqual([SCOPE, 7, "glock", "accessory", true, MAX_ROWS]),
    );
  });

  it("says what each row is: new, already here, blocked", async () => {
    setup();

    const colt = await box("Colt Python");
    expect(colt).toHaveAccessibleDescription("Serial CP1 · 2 photos, 1 document · New here");
    expect(await box("Glock 19")).toHaveAccessibleDescription(/Already here: Glock 19 \(G19\)/);
    const sig = await box("Sig P320");
    expect(sig).toBeDisabled();
    expect(sig).toHaveAccessibleDescription("Its identifier is held by an accessory here.");
  });

  it("reads 'Select all shown' and the filter as list controls, not checkboxes", async () => {
    setup();
    await box("Colt Python");

    expect(screen.queryByRole("checkbox", { name: /Select all shown/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Select all shown" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Choose none" })).toBeInTheDocument();
    const filter = screen.getByRole("radiogroup", { name: "Records already here" });
    expect(within(filter).getByRole("radio", { name: "Show" })).toBeChecked();
    expect(within(filter).getByRole("radio", { name: "Hide" })).not.toBeChecked();
    expect(screen.getByText("5 shown, 0 chosen")).toBeInTheDocument();
  });

  it("ticks only the new rows with 'Select all shown', never one that is already here (P1 A)", async () => {
    const { user } = setup();
    await box("Colt Python");

    await user.click(screen.getByRole("button", { name: "Select all shown" }));

    expect(await box("Colt Python")).toBeChecked();
    expect(await box("Beretta 92")).toBeChecked();
    expect(await box("Glock 19")).not.toBeChecked();
    expect(await box("Ruger 10/22")).not.toBeChecked();
    expect(await box("Sig P320")).not.toBeChecked();
    // Colt Python and Beretta 92, and the scope that comes with the Colt.
    expect(importButton(3)).toBeEnabled();
    expect(screen.getByText("5 shown, 3 chosen")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Choose none" }));
    expect(await box("Colt Python")).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Import records" })).toBeDisabled();
  });

  it("keeps what is ticked, by record, across a search, the switch and the filter", async () => {
    const { user } = setup();
    await user.click(await box("Beretta 92"));
    await user.type(screen.getByRole("searchbox", { name: "Search" }), "glock");
    await waitFor(() =>
      expect(screen.queryByRole("checkbox", { name: "Beretta 92" })).not.toBeInTheDocument(),
    );
    await user.click(await box("Glock 19"));
    await user.click(screen.getByRole("radio", { name: "Accessories (1)" }));
    await user.click(screen.getByRole("radio", { name: "Firearms (5)" }));
    await user.clear(screen.getByRole("searchbox", { name: "Search" }));

    expect(await box("Beretta 92")).toBeChecked();
    expect(await box("Glock 19")).toBeChecked();
    expect(screen.getByText(/2 chosen/)).toBeInTheDocument();
  });

  it("asks a ticked already-here record the plain question, with none chosen, and holds the button until answered", async () => {
    const { user } = setup();
    await user.click(await box("Glock 19"));

    const select = screen.getByRole("combobox", { name: QUESTION });
    expect(select).toHaveTextContent("Select…");
    expect(screen.getByText("1 chosen record needs an answer")).toBeInTheDocument();
    expect(importButton(1)).toBeDisabled();

    await chooseOption(select, "Replace existing");
    expect(importButton(1)).toBeEnabled();
    expect(screen.queryByText(/needs? an answer|need an answer/)).not.toBeInTheDocument();

    // Unticking is Keep existing (P3 A): the question goes with it.
    await user.click(await box("Glock 19"));
    expect(screen.queryByRole("combobox", { name: QUESTION })).not.toBeInTheDocument();
  });

  it("withholds 'Add as new' with its reason where it is forbidden, and offers a policy only Replace", async () => {
    const { user } = setup();
    await user.click(await box("Ruger 10/22"));
    fireEvent.pointerDown(screen.getByRole("combobox", { name: QUESTION }), {
      button: 0,
      ctrlKey: false,
      pointerType: "mouse",
    });
    const add = await screen.findByRole("option", { name: /Add as new/ });
    expect(add).toHaveAttribute("aria-disabled", "true");
    expect(add).toHaveTextContent("An active firearm has the same make, model and serial number.");
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("radio", { name: "Policies (1)" }));
    await user.click(await box("Home cover"));
    fireEvent.pointerDown(screen.getByRole("combobox", { name: QUESTION }), {
      button: 0,
      ctrlKey: false,
      pointerType: "mouse",
    });
    await screen.findByRole("option", { name: "Replace existing" });
    expect(screen.queryByRole("option", { name: /Add as new/ })).not.toBeInTheDocument();
  });

  it("shows a mounted item under its firearm, disabled until the firearm is ticked, then removable", async () => {
    const { user } = setup();
    const scope = await box("Leupold scope");
    expect(scope).toBeDisabled();
    expect(scope).not.toBeChecked();
    expect(scope).toHaveAccessibleDescription("Comes with Colt Python when you choose it");

    await user.click(await box("Colt Python"));
    expect(scope).toBeEnabled();
    expect(scope).toBeChecked();
    expect(importButton(2)).toBeEnabled();

    await user.click(scope);
    expect(scope).not.toBeChecked();
    expect(importButton(1)).toBeEnabled();

    // The item is never listed on its own.
    await user.click(screen.getByRole("radio", { name: "Accessories (1)" }));
    await box("Holosun red dot");
    expect(screen.queryByRole("checkbox", { name: "Leupold scope" })).not.toBeInTheDocument();
  });

  it("says when more rows match than are drawn", async () => {
    vi.mocked(importDatabaseService.listImportRecords).mockResolvedValue({
      counts: { firearms: 1234, accessories: 0, policies: 0 },
      total: 1234,
      rows: FIREARMS.slice(0, 1),
    });
    setup();

    expect(
      await screen.findByText("Showing the first 200 of 1234. Search to find the rest."),
    ).toBeVisible();
  });

  it("says when a kind is empty and when nothing matches", async () => {
    const { user } = setup();
    await box("Colt Python");
    await user.type(screen.getByRole("searchbox", { name: "Search" }), "zzz");
    expect(await screen.findByText("Nothing matches “zzz”.")).toBeInTheDocument();

    vi.mocked(importDatabaseService.listImportRecords).mockImplementation(
      fakeList({ firearm: [], accessory: [], policy: [] }),
    );
    await user.clear(screen.getByRole("searchbox", { name: "Search" }));
    expect(await screen.findByText("This database has no firearms.")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Accessories (0)" }));
    expect(await screen.findByText("This database has no accessories.")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Policies (0)" }));
    expect(await screen.findByText("This database has no insurance policies.")).toBeInTheDocument();
  });

  it("shows a failed list on the dialog", async () => {
    vi.mocked(importDatabaseService.listImportRecords).mockRejectedValue(
      new CommandFailure({
        code: "RESTORE_SOURCE_CLOSED",
        message: "The database was closed. Open it again.",
      }),
    );
    setup();

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The database was closed. Open it again.",
    );
  });
});

describe("ImportSelection: Import N records (032 FR-008, FR-010, FR-012)", () => {
  beforeEach(() => {
    vi.mocked(importDatabaseService.listImportRecords).mockReset().mockImplementation(fakeList());
    vi.mocked(importDatabaseService.checkImport).mockReset().mockResolvedValue(NOTHING_TO_ASK);
    vi.mocked(importDatabaseService.applyImport).mockReset().mockResolvedValue(RESULT);
    refresh.mockClear();
  });

  it("checks, applies a new record, reports it, refreshes and closes", async () => {
    const { user, notify, onClose } = setup();
    await user.click(await box("Beretta 92"));
    await user.click(importButton(1));

    const choices = [{ kind: "firearm", backupId: 5, how: "new" }];
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(importDatabaseService.checkImport).toHaveBeenCalledWith(SCOPE, 7, choices);
    expect(importDatabaseService.applyImport).toHaveBeenCalledWith(SCOPE, {
      sourceId: 7,
      choices,
      answers: { insurance: {} },
      confirmed: false,
    });
    expect(refresh).toHaveBeenCalled();
    const message = notify.mock.calls[0][0] as string;
    expect(message).toContain("1 firearm");
    expect(message).toContain("2 photos");
    expect(message).toContain("Nickname “Old faithful” was left empty because it is used here.");
  });

  it("sends a ticked mounted item as its own new choice, and leaves out one that was unticked", async () => {
    const { user } = setup();
    await user.click(await box("Colt Python"));
    await user.click(importButton(2));
    await waitFor(() => expect(importDatabaseService.checkImport).toHaveBeenCalled());
    expect(vi.mocked(importDatabaseService.checkImport).mock.calls[0][2]).toEqual([
      { kind: "firearm", backupId: 1, how: "new" },
      { kind: "accessory", backupId: 101, how: "new" },
    ]);
  });

  describe("a firearm that carries a rail that carries an optic (032 FR-012)", () => {
    const OPTIC = row({ kind: "accessory", backupId: 103, label: "Aimpoint T2" });
    const RAIL = row({ kind: "accessory", backupId: 102, label: "Picatinny rail", items: [OPTIC] });
    const FAMILY = [row({ backupId: 9, label: "Remington 700", items: [RAIL] })];

    beforeEach(() => {
      vi.mocked(importDatabaseService.listImportRecords).mockImplementation(
        fakeList({ firearm: FAMILY, accessory: [], policy: [] }),
      );
    });

    it("sends all three when the firearm is chosen, each level under its host", async () => {
      const { user } = setup();
      const optic = await box("Aimpoint T2");
      expect(optic).toBeDisabled();
      expect(optic).toHaveAccessibleDescription(
        "Comes with Picatinny rail when you choose it · On Remington 700 > Picatinny rail",
      );
      await user.click(await box("Remington 700"));
      expect(importButton(3)).toBeEnabled();
      await user.click(importButton(3));
      await waitFor(() => expect(importDatabaseService.checkImport).toHaveBeenCalled());
      expect(vi.mocked(importDatabaseService.checkImport).mock.calls[0][2]).toEqual([
        { kind: "firearm", backupId: 9, how: "new" },
        { kind: "accessory", backupId: 102, how: "new" },
        { kind: "accessory", backupId: 103, how: "new" },
      ]);
    });

    it("unticking the rail unticks the optic it carries, and neither is sent", async () => {
      const { user } = setup();
      await user.click(await box("Remington 700"));
      await user.click(await box("Picatinny rail"));
      expect(await box("Aimpoint T2")).not.toBeChecked();
      expect(await box("Aimpoint T2")).toBeDisabled();
      await user.click(importButton(1));
      await waitFor(() => expect(importDatabaseService.checkImport).toHaveBeenCalled());
      expect(vi.mocked(importDatabaseService.checkImport).mock.calls[0][2]).toEqual([
        { kind: "firearm", backupId: 9, how: "new" },
      ]);
    });

    it("shows the host with the optic under it when the search matches only the optic's make", async () => {
      vi.mocked(importDatabaseService.listImportRecords).mockImplementation(
        (_scope, _id, query, kind, _hide, limit) =>
          Promise.resolve({
            counts: { firearms: 1, accessories: 0, policies: 0 },
            total: 1,
            rows:
              kind === "firearm" && query.toLowerCase().includes("aimpoint")
                ? FAMILY.slice(0, limit)
                : [],
          }),
      );
      const { user } = setup();
      await user.type(await screen.findByRole("searchbox", { name: "Search" }), "Aimpoint");
      expect(await box("Remington 700")).toBeInTheDocument();
      expect(await box("Aimpoint T2")).toHaveAccessibleDescription(
        expect.stringContaining("On Remington 700 > Picatinny rail"),
      );
    });
  });

  describe("a firearm that carries a rail already here that carries a new optic (032 FR-012)", () => {
    const OPTIC = row({ kind: "accessory", backupId: 113, label: "Trijicon ACOG" });
    const RAIL = row({
      kind: "accessory",
      backupId: 112,
      label: "Midwest rail",
      status: "here",
      matchedLabel: "Midwest rail",
      matchedBy: "identifier",
      items: [OPTIC],
    });
    const FAMILY = [row({ backupId: 19, label: "Savage 110", items: [RAIL] })];

    beforeEach(() => {
      vi.mocked(importDatabaseService.listImportRecords).mockImplementation(
        fakeList({ firearm: FAMILY, accessory: [], policy: [] }),
      );
    });

    it("lists the optic under the rail, says where it mounts, and brings it with the firearm", async () => {
      const { user } = setup();
      const optic = await box("Trijicon ACOG");
      expect(optic).toBeDisabled();
      expect(optic).toHaveAccessibleDescription(
        "Comes with Savage 110 when you choose it; mounts on Midwest rail, already here",
      );
      expect(await box("Midwest rail")).toBeDisabled();

      await user.click(await box("Savage 110"));
      expect(optic).toBeChecked();
      expect(optic).toHaveAccessibleDescription(
        "Comes with Savage 110; mounts on Midwest rail, already here",
      );
      expect(await box("Midwest rail")).not.toBeChecked();
      await user.click(importButton(2));
      await waitFor(() => expect(importDatabaseService.checkImport).toHaveBeenCalled());
      expect(vi.mocked(importDatabaseService.checkImport).mock.calls[0][2]).toEqual([
        { kind: "firearm", backupId: 19, how: "new" },
        { kind: "accessory", backupId: 113, how: "new" },
      ]);
    });

    it("leaves the optic out when it is unticked", async () => {
      const { user } = setup();
      await user.click(await box("Savage 110"));
      await user.click(await box("Trijicon ACOG"));
      expect(await box("Trijicon ACOG")).not.toBeChecked();
      await user.click(importButton(1));
      await waitFor(() => expect(importDatabaseService.checkImport).toHaveBeenCalled());
      expect(vi.mocked(importDatabaseService.checkImport).mock.calls[0][2]).toEqual([
        { kind: "firearm", backupId: 19, how: "new" },
      ]);
    });
  });

  it("sends the answer for an already-here record, after a confirmation that names what is replaced", async () => {
    vi.mocked(importDatabaseService.checkImport).mockResolvedValue({
      ...NOTHING_TO_ASK,
      replaces: ["Glock 19 (G19)"],
    });
    const { user, onClose } = setup();
    await user.click(await box("Glock 19"));
    await chooseOption(screen.getByRole("combobox", { name: QUESTION }), "Replace existing");
    await user.click(importButton(1));

    const dialog = await screen.findByRole("alertdialog", { name: "Replace 1 firearm?" });
    expect(dialog).toHaveTextContent("Nothing is removed from");
    expect(importDatabaseService.applyImport).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Replace and import" }));

    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(importDatabaseService.applyImport).toHaveBeenCalledWith(SCOPE, {
      sourceId: 7,
      choices: [{ kind: "firearm", backupId: 2, how: "replace" }],
      answers: { insurance: {} },
      confirmed: true,
    });
  });

  it("sends 'Add as new' for an already-here record", async () => {
    const { user } = setup();
    await user.click(await box("Glock 19"));
    await chooseOption(screen.getByRole("combobox", { name: QUESTION }), /Add as new/);
    await user.click(importButton(1));

    await waitFor(() => expect(importDatabaseService.applyImport).toHaveBeenCalled());
    expect(vi.mocked(importDatabaseService.applyImport).mock.calls[0][1].choices).toEqual([
      { kind: "firearm", backupId: 2, how: "addAsNew" },
    ]);
  });

  it("shows what the save rules refuse and applies nothing", async () => {
    vi.mocked(importDatabaseService.checkImport).mockResolvedValue({
      ...NOTHING_TO_ASK,
      refusals: [
        { record: "Beretta 92", reason: "It would exceed the 50 photos a record can hold." },
      ],
    });
    const { user, onClose } = setup();
    await user.click(await box("Beretta 92"));
    await user.click(importButton(1));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Beretta 92");
    expect(alert).toHaveTextContent("It would exceed the 50 photos a record can hold.");
    expect(importDatabaseService.applyImport).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("shows a failed import on the dialog and keeps the choices", async () => {
    vi.mocked(importDatabaseService.applyImport).mockRejectedValue(
      new CommandFailure({
        code: "OPERATION_STOPPED",
        message: "The import was stopped. Nothing was imported.",
      }),
    );
    const { user, onClose } = setup();
    await user.click(await box("Beretta 92"));
    await user.click(importButton(1));

    expect(await screen.findByRole("alert")).toHaveTextContent("The import was stopped.");
    expect(onClose).not.toHaveBeenCalled();
    expect(await box("Beretta 92")).toBeChecked();
  });

  it("asks about each policy first, Back keeps every choice, and the answers go with the import", async () => {
    vi.mocked(importDatabaseService.checkImport).mockResolvedValue({
      ...NOTHING_TO_ASK,
      policyQuestions: [
        {
          policyBackupId: 9,
          policyName: "Home cover",
          startDate: "2026-01-01",
          endDate: "2027-01-01",
          records: ["Beretta 92"],
          canCopyPolicy: true,
          reason: null,
        },
      ],
    });
    const { user, onClose } = setup();
    await user.click(await box("Beretta 92"));
    await user.click(importButton(1));

    await screen.findByRole("group", { name: /Home cover/ });
    expect(importDatabaseService.applyImport).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(await box("Beretta 92")).toBeChecked();

    await user.click(importButton(1));
    await user.click(await screen.findByRole("radio", { name: "Copy those records unscheduled" }));
    await user.click(importButton(1));

    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(vi.mocked(importDatabaseService.applyImport).mock.calls[0][1].answers).toEqual({
      insurance: { 9: "withoutPolicy" },
    });
  });
});
