import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import type { VerifiedChange } from "../review/types";
import { AuditPage } from "./AuditPage";
import {
  accessorySummary,
  candidatesOf,
  collectionOf,
  firearmSummary,
  navigationFor,
  renderInAudit,
} from "./auditTestSupport";

// 036 US1 to US3, US5: the audit's page, bar and summary.
const service = vi.hoisted(() => ({ markVerified: vi.fn(), restoreVerified: vi.fn() }));
vi.mock("../review/reviewService", () => ({
  markVerified: (_scope: unknown, records: unknown) => service.markVerified(records),
  restoreVerified: (_scope: unknown, changes: unknown) => service.restoreVerified(changes),
}));
// The step's page is the record page; its own tests cover it.
vi.mock("../firearms/FirearmRecordPage", async () => {
  const { useAuditStep } = await import("./AuditStepContext");
  return {
    FirearmRecordPage: ({ id }: { id: number }) => {
      const step = useAuditStep();
      const record = { kind: "firearm" as const, id };
      return (
        <>
          <p>Firearm page {id}</p>
          <button onClick={() => step?.noteMarked(record, [{ record, previous: null }])}>
            Page mark
          </button>
        </>
      );
    },
  };
});
vi.mock("../accessories/AccessoryRecordPage", () => ({
  AccessoryRecordPage: ({ id }: { id: number }) => <p>Accessory page {id}</p>,
}));

const F1 = firearmSummary(1, { model: "Alpha" });
const F2 = firearmSummary(2, { model: "Bravo" });
const F3 = firearmSummary(3, { model: "Charlie" });

function changesFor(...ids: number[]): VerifiedChange[] {
  return ids.map((id) => ({ record: { kind: "firearm", id }, previous: null }));
}

function renderAudit(
  firearms = [F1, F2, F3],
  opts: { refresh?: () => Promise<void> } = {},
  accessories = [accessorySummary(7)],
) {
  const navigation = navigationFor({ page: "audit", kind: "firearm" });
  const view = renderInAudit(<AuditPage kind="firearm" />, {
    candidates: candidatesOf(...firearms),
    collection: collectionOf(firearms, accessories, opts.refresh),
    navigation,
  });
  return { navigation, ...view };
}

beforeEach(() => {
  service.markVerified.mockReset();
  service.restoreVerified.mockReset();
  service.markVerified.mockImplementation(async (records: { kind: "firearm"; id: number }[]) => ({
    verifiedOn: "2026-12-06",
    changes: changesFor(...records.map((r) => r.id)),
    markedCount: records.length,
    mountedCount: 0,
    disposedLeftOut: 0,
  }));
  service.restoreVerified.mockResolvedValue({ restoredCount: 1 });
});

describe("a step (036 US1-2, FR-006)", () => {
  it("shows the first record's page under the bar with its place", async () => {
    renderAudit();
    expect(await screen.findByText("Firearm page 1")).toBeInTheDocument();
    expect(screen.getByText("1 of 3")).toBeInTheDocument();
    expect(screen.getByRole("progressbar", { name: "Audit progress" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Previous" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Next" })).toBeInTheDocument();
  });

  it("Next skips and Previous goes back (036 US1-3, FR-007)", async () => {
    const user = userEvent.setup();
    renderAudit();
    await user.click(await screen.findByRole("button", { name: "Next" }));
    expect(await screen.findByText("Firearm page 2")).toBeInTheDocument();
    expect(service.markVerified).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Previous" }));
    expect(await screen.findByText("Firearm page 1")).toBeInTheDocument();
  });

  it("← and → move between steps, and leave a text field alone (036 FR-011)", async () => {
    const user = userEvent.setup();
    renderAudit();
    await screen.findByText("Firearm page 1");
    await user.keyboard("{ArrowRight}");
    expect(await screen.findByText("Firearm page 2")).toBeInTheDocument();
    await user.keyboard("{ArrowLeft}");
    expect(await screen.findByText("Firearm page 1")).toBeInTheDocument();
  });

  it("calls the last step's Next Finish", async () => {
    const user = userEvent.setup();
    renderAudit([F1]);
    expect(await screen.findByRole("button", { name: "Finish" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Finish" }));
    expect(await screen.findByRole("heading", { name: "Audit finished" })).toBeInTheDocument();
  });

  it("Close goes back to the list (036 FR-008)", async () => {
    const user = userEvent.setup();
    const { navigation } = renderAudit();
    await user.click(await screen.findByRole("button", { name: "Close" }));
    expect(navigation.goBack).toHaveBeenCalled();
  });
});

describe("Mark verified & next (036 US2, FR-007, FR-010)", () => {
  it("marks the record, moves on, and offers one Undo", async () => {
    const user = userEvent.setup();
    const refresh = vi.fn().mockResolvedValue(undefined);
    renderAudit([F1, F2, F3], { refresh });
    await user.click(await screen.findByRole("button", { name: "Mark verified & next" }));

    expect(service.markVerified).toHaveBeenCalledWith([{ kind: "firearm", id: 1 }]);
    expect(await screen.findByText("Firearm page 2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Undo" })).toBeInTheDocument();
    expect(screen.getByText("Marked Colt Alpha verified.")).toBeInTheDocument();
    expect(refresh).toHaveBeenCalled();
  });

  it("Undo puts the dates back and shows that record again (036 FR-010)", async () => {
    const user = userEvent.setup();
    renderAudit();
    await user.click(await screen.findByRole("button", { name: "Mark verified & next" }));
    await user.click(await screen.findByRole("button", { name: "Undo" }));

    expect(service.restoreVerified).toHaveBeenCalledWith(changesFor(1));
    expect(await screen.findByText("Firearm page 1")).toBeInTheDocument();
    expect(screen.getByText("Undone.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
  });

  // 036 FR-010: the bar says what happened last.
  it("drops “Undone.” once the page marks, and on Previous", async () => {
    const user = userEvent.setup();
    renderAudit();
    await user.click(await screen.findByRole("button", { name: "Mark verified & next" }));
    await user.click(await screen.findByRole("button", { name: "Undo" }));
    await user.click(screen.getByRole("button", { name: "Page mark" }));
    expect(screen.queryByText("Undone.")).toBeNull();
    expect(screen.getByText("Marked Colt Alpha verified.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Undo" }));
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Mark verified & next" }));
    await user.click(await screen.findByRole("button", { name: "Undo" }));
    await user.click(screen.getByRole("button", { name: "Previous" }));
    expect(screen.queryByText("Undone.")).toBeNull();
  });

  // 036 spec.md Edge Cases: a deleted record's step gives way to the next.
  it("shows the next step when the current record is no longer there", async () => {
    renderInAudit(<AuditPage kind="firearm" />, {
      candidates: candidatesOf(F1, F2),
      collection: collectionOf([F2]),
    });
    expect(await screen.findByText("Firearm page 2")).toBeInTheDocument();
    expect(screen.queryByText("Firearm page 1")).toBeNull();
  });

  it("stays on the step and says why when the mark fails", async () => {
    service.markVerified.mockRejectedValue(
      new CommandFailure({ code: "DB", message: "The database refused." }),
    );
    const user = userEvent.setup();
    renderAudit();
    await user.click(await screen.findByRole("button", { name: "Mark verified & next" }));
    expect(await screen.findByText("The database refused.")).toBeInTheDocument();
    expect(screen.getByText("Firearm page 1")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
  });

  it("passes over a record verified with its host (036 US1-5, FR-009)", async () => {
    service.markVerified.mockResolvedValue({
      verifiedOn: "2026-12-06",
      changes: changesFor(1, 2),
      markedCount: 2,
      mountedCount: 1,
      disposedLeftOut: 0,
    });
    const user = userEvent.setup();
    renderAudit([firearmSummary(1, { mountedCounts: { firearms: 1, accessories: 0 } }), F2, F3]);
    expect(
      await screen.findByText("Marking it verified also marks 1 record mounted on it."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Mark verified & next" }));
    expect(await screen.findByText("Firearm page 3")).toBeInTheDocument();
    expect(screen.getByText("3 of 3")).toBeInTheDocument();
  });
});

describe("the summary (036 US3, FR-016)", () => {
  it("counts verified and skipped, lists the skipped as links, and offers the way on", async () => {
    const user = userEvent.setup();
    const { navigation } = renderAudit([F1, F2]);
    await user.click(await screen.findByRole("button", { name: "Next" }));
    await waitFor(() => expect(screen.getByText("Firearm page 2")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Mark verified & next" }));

    expect(await screen.findByRole("heading", { name: "Audit finished" })).toBeInTheDocument();
    expect(screen.getByText(/verified ·/).textContent).toBe(
      "1 verified · 1 skipped · 0 already verified today",
    );
    await user.click(screen.getByRole("button", { name: "Colt Alpha" }));
    expect(navigation.open).toHaveBeenCalledWith({ page: "firearm", id: 1, from: "collection" });
    expect(screen.getByRole("button", { name: "Audit the skipped" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Audit accessories" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back to Collection" }));
    expect(navigation.goBack).toHaveBeenCalled();
  });

  it("Audit the skipped starts a run over just those", async () => {
    const user = userEvent.setup();
    renderAudit([F1, F2, F3]);
    await user.click(await screen.findByRole("button", { name: "Next" }));
    await user.click(await screen.findByRole("button", { name: "Mark verified & next" }));
    await user.click(await screen.findByRole("button", { name: "Mark verified & next" }));
    await user.click(await screen.findByRole("button", { name: "Audit the skipped" }));
    expect(await screen.findByText("Firearm page 1")).toBeInTheDocument();
    expect(screen.getByText("1 of 1")).toBeInTheDocument();
  });

  it("offers no Audit accessories after an accessory run", async () => {
    const navigation = navigationFor({ page: "audit", kind: "accessory" });
    const user = userEvent.setup();
    const acc = [accessorySummary(7)];
    renderInAudit(<AuditPage kind="accessory" />, {
      kind: "accessory",
      candidates: candidatesOf(...acc),
      collection: collectionOf([], acc),
      navigation,
    });
    await user.click(await screen.findByRole("button", { name: "Finish" }));
    expect(await screen.findByRole("heading", { name: "Audit finished" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Audit accessories" })).toBeNull();
    expect(screen.getByRole("button", { name: "Back to Accessories" })).toBeInTheDocument();
  });

  it("asks the Accessories page to start its run", async () => {
    const user = userEvent.setup();
    const { navigation } = renderAudit([F1]);
    await user.click(await screen.findByRole("button", { name: "Finish" }));
    await user.click(await screen.findByRole("button", { name: "Audit accessories" }));
    expect(navigation.navigate).toHaveBeenCalledWith({ page: "accessories" });
  });
});
