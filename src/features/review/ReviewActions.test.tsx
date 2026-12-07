import { useReducer } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ToastProvider } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { render } from "../../test/sessionScope";
import { CollectionContext, type CollectionState } from "../app/collectionStore";
import { AuditStepContext, type AuditStep } from "../audit/AuditStepContext";
import type { RecordRef } from "../mounts/types";
import { useReviewActions } from "./useReviewActions";
import type { VerifiedChange } from "./types";

// 036 US4-1 to US4-5, US4-7, FR-013, FR-014: the one-click actions of a record
// page and the revert each leaves behind.
const service = vi.hoisted(() => ({
  confirmValue: vi.fn(),
  markVerified: vi.fn(),
  restoreVerified: vi.fn(),
  restoreValueDate: vi.fn(),
}));
vi.mock("./reviewService", () => ({
  confirmValue: (_scope: unknown, record: unknown) => service.confirmValue(record),
  markVerified: (_scope: unknown, records: unknown) => service.markVerified(records),
  restoreVerified: (_scope: unknown, changes: unknown) => service.restoreVerified(changes),
  restoreValueDate: (_scope: unknown, record: unknown, previous: unknown) =>
    service.restoreValueDate(record, previous),
}));

const RECORD: RecordRef = { kind: "firearm", id: 1 };
const MOUNTED: RecordRef = { kind: "accessory", id: 7 };
const CHANGES: VerifiedChange[] = [
  { record: RECORD, previous: "2026-10-14" },
  { record: MOUNTED, previous: null },
];

// The stored dates, which the mocked commands set as the real ones do.
let db: { verified: string | null; mounted: string | null; value: string | null; amount: number };

interface HarnessProps {
  active?: boolean;
  onChanged?: () => Promise<void>;
}

function Page({
  active = true,
  onChanged = async () => {},
  reload,
}: HarnessProps & { reload: () => void }) {
  const review = useReviewActions({
    record: RECORD,
    name: "Colt Python",
    onChanged: async () => {
      reload();
      await onChanged();
    },
    valueUpdatedOn: db.value,
    estimatedValue: db.amount,
    active,
  });
  return (
    <div>
      <p>Last verified {review.verifiedMark}</p>
      {review.markVerified}
      <p>Replacement value {review.valueMark}</p>
      {review.stillCurrent}
      <button type="button" onClick={review.clear}>
        Edit
      </button>
      <button type="button" onClick={reload}>
        Reload
      </button>
    </div>
  );
}

function Harness(props: HarnessProps) {
  const [, reload] = useReducer((n: number) => n + 1, 0);
  const collection = {
    firearmsById: new Map([[RECORD.id, { verifiedOn: db.verified }]]),
    accessoriesById: new Map([[MOUNTED.id, { verifiedOn: db.mounted }]]),
  } as unknown as CollectionState;
  return (
    <CollectionContext.Provider value={collection}>
      <Page {...props} reload={reload} />
    </CollectionContext.Provider>
  );
}

function renderHarness(props: Parameters<typeof Harness>[0] = {}, step: AuditStep | null = null) {
  return render(
    <ToastProvider>
      <AuditStepContext.Provider value={step}>
        <Harness {...props} />
      </AuditStepContext.Provider>
    </ToastProvider>,
  );
}

const markButton = () => screen.queryByRole("button", { name: "Mark Colt Python verified" });
const stillButton = () =>
  screen.queryByRole("button", { name: "Mark the value of Colt Python as still current" });

beforeEach(() => {
  Object.values(service).forEach((fn) => fn.mockReset());
  db = { verified: "2026-10-14", mounted: null, value: "2026-08-31", amount: 900 };
  service.markVerified.mockImplementation(async () => {
    const changes = [
      { record: RECORD, previous: db.verified },
      { record: MOUNTED, previous: db.mounted },
    ];
    db.verified = db.mounted = "2026-12-06";
    return {
      verifiedOn: "2026-12-06",
      changes,
      markedCount: 1,
      mountedCount: 1,
      disposedLeftOut: 0,
    };
  });
  service.confirmValue.mockImplementation(async () => {
    db.value = "2026-12-06";
    return { valueUpdatedOn: db.value };
  });
  service.restoreVerified.mockResolvedValue({ restoredCount: 2 });
  service.restoreValueDate.mockResolvedValue({ valueUpdatedOn: "2026-08-31" });
});

describe("Mark verified's revert (036 US4-1 to US4-3, FR-013)", () => {
  it("shows the Changed tag and a named revert, and hides Mark verified", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);

    expect(
      await screen.findByRole("button", { name: "Revert Last verified to “Oct 14, 2026”" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Changed")).toBeInTheDocument();
    expect(markButton()).toBeNull();
  });

  it("names a record that had never been verified “Never”", async () => {
    db.verified = null;
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    expect(
      await screen.findByRole("button", { name: "Revert Last verified to “Never”" }),
    ).toBeInTheDocument();
  });

  it("puts every date back, brings Mark verified back with focus, and says so", async () => {
    const user = userEvent.setup();
    const onChanged = vi.fn().mockResolvedValue(undefined);
    renderHarness({ onChanged });
    await user.click(markButton()!);
    await user.click(await screen.findByRole("button", { name: /^Revert Last verified/ }));

    expect(service.restoreVerified).toHaveBeenCalledWith(CHANGES);
    expect(await screen.findByText("Put back Last verified for Colt Python.")).toBeInTheDocument();
    expect(screen.queryByText("Changed")).toBeNull();
    await waitFor(() => expect(markButton()).toHaveFocus());
    expect(onChanged).toHaveBeenCalledTimes(2);
  });

  it("keeps the marker and says so when the revert fails", async () => {
    service.restoreVerified.mockRejectedValue(
      new CommandFailure({ code: "DB", message: "The database refused." }),
    );
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    await user.click(await screen.findByRole("button", { name: /^Revert Last verified/ }));

    expect(await screen.findByText("The database refused.")).toBeInTheDocument();
    expect(screen.getByText("Changed")).toBeInTheDocument();
  });
});

describe("focus follows the button that replaces the pressed one (036 FR-018)", () => {
  it("goes to each action's revert", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /^Revert Last verified/ })).toHaveFocus(),
    );
    await user.click(stillButton()!);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /^Revert Value updated/ })).toHaveFocus(),
    );
  });
});

describe("Still current's revert (036 US4-4, FR-013)", () => {
  it("reverts to the date it replaced", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(stillButton()!);
    await user.click(
      await screen.findByRole("button", { name: "Revert Value updated to “Aug 31, 2026”" }),
    );

    expect(service.restoreValueDate).toHaveBeenCalledWith(RECORD, "2026-08-31");
    expect(await screen.findByText("Put back Value updated for Colt Python.")).toBeInTheDocument();
    await waitFor(() => expect(stillButton()).toHaveFocus());
  });

  it("names an undated value “Date not recorded” and puts back none", async () => {
    const user = userEvent.setup();
    db.value = null;
    renderHarness();
    await user.click(stillButton()!);
    await user.click(
      await screen.findByRole("button", { name: "Revert Value updated to “Date not recorded”" }),
    );
    expect(service.restoreValueDate).toHaveBeenCalledWith(RECORD, null);
  });

  it("keeps the markers independent of each other", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    await user.click(stillButton()!);
    await screen.findByRole("button", { name: /^Revert Value updated/ });
    await user.click(screen.getByRole("button", { name: /^Revert Last verified/ }));
    await waitFor(() => expect(markButton()).not.toBeNull());
    expect(screen.getByRole("button", { name: /^Revert Value updated/ })).toBeInTheDocument();
  });

  it("is not marked when the action is refused", async () => {
    service.confirmValue.mockRejectedValue(
      new CommandFailure({ code: "VALIDATION_ERROR", message: "No value." }),
    );
    const user = userEvent.setup();
    renderHarness();
    await user.click(stillButton()!);
    expect(await screen.findByText("No value.")).toBeInTheDocument();
    expect(screen.queryByText("Changed")).toBeNull();
    expect(stillButton()).not.toBeNull();
  });
});

describe("when the markers go (036 US4-5, US4-7, FR-014)", () => {
  it("clear drops both, the new dates standing", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    await user.click(stillButton()!);
    await screen.findAllByText("Changed");
    await user.click(screen.getByRole("button", { name: "Edit" }));
    expect(screen.queryByText("Changed")).toBeNull();
    expect(markButton()).not.toBeNull();
  });

  // An Import that overwrites the record reloads the page without leaving it.
  it.each([
    ["the record's Last verified", "verified", /^Revert Last verified/, markButton],
    ["a mounted record's Last verified", "mounted", /^Revert Last verified/, markButton],
    ["Value updated", "value", /^Revert Value updated/, stillButton],
  ] as const)("a marker goes when %s is changed another way", async (_, field, revert, action) => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    await user.click(stillButton()!);
    await screen.findByRole("button", { name: revert });

    db[field] = "2026-11-01";
    await user.click(screen.getByRole("button", { name: "Reload" }));

    expect(screen.queryByRole("button", { name: revert })).toBeNull();
    expect(action()).not.toBeNull();
    expect(screen.getAllByText("Changed")).toHaveLength(1);
  });

  // An Import with a new amount and no date stores today, the day Still current set.
  it("the value marker goes when the amount changes under the same date", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(stillButton()!);
    await screen.findByRole("button", { name: /^Revert Value updated/ });

    db.amount = 1200;
    await user.click(screen.getByRole("button", { name: "Reload" }));

    expect(screen.queryByRole("button", { name: /^Revert Value updated/ })).toBeNull();
    expect(stillButton()).not.toBeNull();
  });

  it("a page shown again starts with none", async () => {
    const user = userEvent.setup();
    const first = renderHarness();
    await user.click(markButton()!);
    await screen.findByText("Changed");
    first.unmount();
    renderHarness();
    expect(screen.queryByText("Changed")).toBeNull();
  });

  it("offers nothing on a disposed record", () => {
    renderHarness({ active: false });
    expect(markButton()).toBeNull();
    expect(stillButton()).toBeNull();
  });
});

describe("in an audit step (036 FR-012, FR-015)", () => {
  it("tells the run about the mark and the revert", async () => {
    const step: AuditStep = { undos: 0, noteMarked: vi.fn(), noteUndone: vi.fn() };
    const user = userEvent.setup();
    renderHarness({}, step);
    await user.click(markButton()!);
    await user.click(await screen.findByRole("button", { name: /^Revert Last verified/ }));
    expect(step.noteMarked).toHaveBeenCalledWith(RECORD, CHANGES, "2026-12-06");
    await waitFor(() => expect(step.noteUndone).toHaveBeenCalledWith(RECORD, CHANGES));
  });

  // 036 FR-014: the bar's Undo ends the page's revert of the verification only.
  it("drops the verified marker when the bar's Undo has run", async () => {
    const step: AuditStep = { undos: 0, noteMarked: vi.fn(), noteUndone: vi.fn() };
    const user = userEvent.setup();
    const view = renderHarness({}, step);
    await user.click(markButton()!);
    await user.click(stillButton()!);
    await screen.findByRole("button", { name: /^Revert Value updated/ });
    view.rerender(
      <ToastProvider>
        <AuditStepContext.Provider value={{ ...step, undos: 1 }}>
          <Harness />
        </AuditStepContext.Provider>
      </ToastProvider>,
    );
    expect(screen.queryByRole("button", { name: /^Revert Last verified/ })).toBeNull();
    expect(markButton()).not.toBeNull();
    expect(screen.getByRole("button", { name: /^Revert Value updated/ })).toBeInTheDocument();
  });

  it("works with no audit around it", async () => {
    const user = userEvent.setup();
    renderHarness();
    await user.click(markButton()!);
    expect(await screen.findByText("Changed")).toBeInTheDocument();
  });
});
