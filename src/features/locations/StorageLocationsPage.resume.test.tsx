import { afterEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { ToastProvider } from "../../components";
import { DEFAULT_SCOPE, render, setResumedDraft } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { StorageLocationsPage } from "./StorageLocationsPage";
import { FORM_VERSION } from "./LocationFormDialog";

function renderPage(loaded: boolean) {
  render(
    <CollectionContext.Provider
      value={
        {
          loaded,
          firearms: [],
          accessories: [],
          storageLocations: {
            locations: [],
            unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
          },
        } as unknown as CollectionState
      }
    >
      <ToastProvider>
        <StorageLocationsPage />
      </ToastProvider>
    </CollectionContext.Provider>,
  );
}

// #491, 008 research.md §6: a resumed form that can't open says so, which
// brings the pending changes dialog back.
describe("StorageLocationsPage with a resumed edit of a location it can't find", () => {
  afterEach(() => setResumedDraft(null));

  function resumeEdit() {
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "location",
      mode: "edit",
      targetId: 1,
      label: "Cabin (edit)",
      values: { name: "Lodge", notes: "" },
    });
    const failed = vi.fn().mockResolvedValue(null);
    DEFAULT_SCOPE.resumeFailed = failed;
    return failed;
  }

  it("reports that it can't open once the collection has loaded", () => {
    const failed = resumeEdit();
    renderPage(true);
    expect(failed).toHaveBeenCalledOnce();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("waits while the collection is still loading", () => {
    const failed = resumeEdit();
    renderPage(false);
    expect(failed).not.toHaveBeenCalled();
  });
});
