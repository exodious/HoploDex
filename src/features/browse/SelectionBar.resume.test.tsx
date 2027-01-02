import { screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../../components";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import type { Draft } from "../databases/types";
import type { RecordRef } from "../mounts/types";
import { DEFAULT_SCOPE, render, setResumedDraft } from "../../test/sessionScope";
import { SelectionBar } from "./SelectionBar";
import { useSelection } from "./selection";

vi.mock("../bulkEdit/bulkEditService", () => ({
  previewBulkEdit: async () => ({
    changing: 1,
    unchanged: 0,
    leftOut: [],
    notApplicable: [],
    clearing: [],
  }),
}));
vi.mock("../firearms/firearmsService", () => ({ suggestEntries: vi.fn(async () => []) }));

const rifle: RecordRef = { kind: "firearm", id: 1 };

function state(loaded: boolean): CollectionState {
  return {
    loaded,
    error: null,
    firearmsById: new Map(loaded ? [[1, { id: 1, status: "active" }]] : []),
    accessoriesById: new Map(),
    firearmTypes: { types: [] },
    actionTypes: { actions: [], allowedByFirearmType: {} },
    accessoryKinds: { kinds: [] },
  } as unknown as CollectionState;
}

function Live({ loaded }: { loaded: boolean }) {
  const rows = loaded ? [rifle] : [];
  const selection = useSelection(rows);
  return (
    <CollectionContext.Provider value={state(loaded)}>
      <ToastProvider>
        <SelectionBar
          selection={selection}
          listed={rows}
          isDisposed={() => false}
          onChanged={vi.fn()}
        />
      </ToastProvider>
    </CollectionContext.Provider>
  );
}

describe("SelectionBar, a bulk edit resumed before the collection has loaded (035, #496)", () => {
  afterEach(() => setResumedDraft(null));

  it("waits: no record is yet known to be gone", async () => {
    setResumedDraft({
      formVersion: 1,
      kind: "bulkEdit",
      mode: "edit",
      targetId: null,
      label: "1 firearm (edit)",
      values: { firearmIds: [1], accessoryIds: [], ticked: ["finish"], values: { finish: "x" } },
    } as Draft);
    const failed = vi.fn(async () => null);
    DEFAULT_SCOPE.resumeFailed = failed;
    const { rerender } = render(<Live loaded={false} />);
    expect(failed).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();

    rerender(<Live loaded />);

    expect(await screen.findByRole("dialog", { name: "Edit 1 firearm" })).toBeInTheDocument();
    expect(failed).not.toHaveBeenCalled();
  });
});
