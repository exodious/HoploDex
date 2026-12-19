import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { waitFor } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { DisposeDialog } from "../firearms/DisposeDialog";
import { RestoreDialog } from "../firearms/RestoreDialog";
import type { Firearm } from "../firearms/types";
import type { InsurancePolicy } from "../insurance/types";
import { CoverageDialog } from "../insurance/CoverageDialog";
import { PolicyDeleteDialog } from "../insurance/PolicyDeleteDialog";
import * as insuranceService from "../insurance/insuranceService";
import { ImportDialog } from "../import-export/ImportDialog";
import { AddToLocationDialog } from "../locations/AddToLocationDialog";
import { DeleteLocationDialog } from "../locations/DeleteLocationDialog";
import * as storageLocationService from "../locations/storageLocationService";
import { LocationFormDialog } from "../locations/LocationFormDialog";
import { MoveToLocationDialog } from "../locations/MoveToLocationDialog";
import { BulkEditDialog } from "../bulkEdit/BulkEditDialog";
import { RestoreFromBackupDialog } from "../restore/RestoreFromBackupDialog";
import * as databasesService from "../databases/databasesService";
import * as restoreService from "../restore/restoreService";
import { setRecordFormOpen } from "./linkedCopiesService";
import { useRecordFormOpen } from "./useRecordFormOpen";
import { useSessionScope } from "../session/sessionScope";

vi.mock("./linkedCopiesService", () => ({
  setRecordFormOpen: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../import-export/importExportService");
vi.mock("../import-export/importDatabaseService");
vi.mock("../databases/databasesService");
vi.mock("../restore/restoreService");
vi.mock("../bulkEdit/bulkEditService");
vi.mock("../firearms/firearmsService");
vi.mock("../insurance/insuranceService");
vi.mock("../locations/storageLocationService");

// 042 FR-007, research.md §5: every form and dialog that saves records tells the
// backend it is open, so incoming changes wait for it; one that stays mounted
// reports only while it is open.

const reports = () => vi.mocked(setRecordFormOpen).mock.calls.map(([, open]) => open);

function Probe({ active }: { active?: boolean }) {
  useRecordFormOpen(useSessionScope(), active);
  return null;
}

const collection = {
  refresh: vi.fn().mockResolvedValue(undefined),
  firearms: [],
  accessories: [],
  firearmsById: new Map(),
  accessoriesById: new Map(),
  policies: [],
  locations: [],
  policiesById: new Map(),
  firearmTypes: { types: [] },
  actionTypes: { actions: [], allowedByFirearmType: {} },
  accessoryKinds: { kinds: [] },
  summary: {
    collectionTotal: 0,
    unscheduled: [],
    coveringByLocation: [],
    byPolicy: [],
    uninsured: [],
  },
} as unknown as CollectionState;

const firearm = { id: 1, make: "Colt", model: "Python", status: "active" } as Firearm;

beforeEach(() => {
  vi.mocked(setRecordFormOpen).mockClear();
  vi.mocked(databasesService.listBackups).mockResolvedValue({
    folder: "/b",
    available: true,
    backups: [],
  });
  vi.mocked(restoreService.onRestoreSourceProgress).mockReturnValue(() => {});
  vi.mocked(restoreService.onRestoreSourcesClosed).mockReturnValue(() => {});
  vi.mocked(restoreService.closeRestoreSources).mockResolvedValue(undefined);
  vi.mocked(insuranceService.getPolicyDeletionImpact).mockReturnValue(new Promise(() => {}));
  vi.mocked(storageLocationService.getStorageLocationDeletionImpact).mockReturnValue(
    new Promise(() => {}),
  );
});

afterEach(() => vi.clearAllMocks());

describe("useRecordFormOpen (042 FR-007)", () => {
  it("says open once for forms over forms, and closed only with the last", () => {
    const first = render(<Probe />);
    const second = render(<Probe />);
    expect(reports()).toEqual([true]);
    first.unmount();
    expect(reports()).toEqual([true]);
    second.unmount();
    expect(reports()).toEqual([true, false]);
  });

  it("reports nothing while a caller that stays mounted is not active, and follows it", () => {
    const view = render(<Probe active={false} />);
    expect(reports()).toEqual([]);
    view.rerender(<Probe active />);
    expect(reports()).toEqual([true]);
    view.rerender(<Probe active={false} />);
    expect(reports()).toEqual([true, false]);
  });
});

describe("dialogs that save records report themselves (042 FR-007)", () => {
  function rendered(dialog: (open: boolean) => React.ReactElement) {
    const view = render(
      <CollectionContext.Provider value={collection}>{dialog(false)}</CollectionContext.Provider>,
    );
    const show = (open: boolean) =>
      view.rerender(
        <CollectionContext.Provider value={collection}>{dialog(open)}</CollectionContext.Provider>,
      );
    return show;
  }

  async function opensAndCloses(dialog: (open: boolean) => React.ReactElement) {
    const show = rendered(dialog);
    expect(reports()).toEqual([]);
    show(true);
    await waitFor(() => expect(reports()).toEqual([true]));
    show(false);
    await waitFor(() => expect(reports()).toEqual([true, false]));
  }

  it("DisposeDialog", () =>
    opensAndCloses((open) => (
      <DisposeDialog open={open} onOpenChange={vi.fn()} firearm={firearm} onDispose={vi.fn()} />
    )));

  it("RestoreDialog", () =>
    opensAndCloses((open) => (
      <RestoreDialog open={open} onOpenChange={vi.fn()} firearm={firearm} onRestore={vi.fn()} />
    )));

  it("CoverageDialog", () =>
    opensAndCloses((open) => (
      <CoverageDialog open={open} onOpenChange={vi.fn()} firearm={firearm} onSave={vi.fn()} />
    )));

  it("LocationFormDialog", () =>
    opensAndCloses((open) => <LocationFormDialog open={open} onOpenChange={vi.fn()} />));

  it("MoveToLocationDialog", () =>
    opensAndCloses((open) => (
      <MoveToLocationDialog
        open={open}
        onOpenChange={vi.fn()}
        chosen={[{ kind: "firearm", id: 1 }]}
        onMove={vi.fn()}
      />
    )));

  it("AddToLocationDialog", () =>
    opensAndCloses((open) => (
      <AddToLocationDialog
        open={open}
        onOpenChange={vi.fn()}
        location={{ id: 1, name: "Cabin", notes: null }}
      />
    )));

  it("PolicyDeleteDialog", () =>
    opensAndCloses((open) => (
      <PolicyDeleteDialog
        open={open}
        onOpenChange={vi.fn()}
        policy={{ id: 1, name: "Homeowners" } as InsurancePolicy}
        onDeleted={vi.fn()}
      />
    )));

  it("DeleteLocationDialog", () =>
    opensAndCloses((open) => (
      <DeleteLocationDialog
        open={open}
        onOpenChange={vi.fn()}
        location={{ id: 1, name: "Cabin", notes: null }}
        onDeleted={vi.fn()}
      />
    )));

  it("BulkEditDialog", () =>
    opensAndCloses((open) => (
      <BulkEditDialog
        open={open}
        onOpenChange={vi.fn()}
        chosen={[{ kind: "firearm", id: 1 }]}
        onApplied={vi.fn()}
      />
    )));

  it("ImportDialog", () =>
    opensAndCloses((open) => <ImportDialog open={open} onOpenChange={vi.fn()} />));

  it("RestoreFromBackupDialog", () =>
    opensAndCloses((open) => (
      <RestoreFromBackupDialog
        open={open}
        onOpenChange={vi.fn()}
        subject={{ kind: "firearm", id: 1, name: "Colt Python" }}
        onRestored={vi.fn()}
      />
    )));
});
