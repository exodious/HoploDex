import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import * as insuranceService from "./insuranceService";
import { PolicyDeleteDialog } from "./PolicyDeleteDialog";
import type { InsurancePolicy, PolicyDeletionImpact } from "./types";
import type { RecordLabel } from "../mounts/types";
import { DEFAULT_SCOPE, render } from "../../test/sessionScope";

vi.mock("./insuranceService");

const policy = { id: 3, name: "Collectibles rider" } as InsurancePolicy;

// 006 FR-009, contracts/ui-accessories.md §10: the
// impact counts records of both kinds, and lists them as `RecordLabel`s.
const colt: RecordLabel = {
  record: { kind: "firearm", id: 1 },
  make: "Colt",
  model: "Python",
  nickname: "Snake",
  typeName: "Handgun",
  serialNumber: "V1",
  status: "active",
};
const glock: RecordLabel = {
  record: { kind: "firearm", id: 2 },
  make: "Glock",
  model: "19",
  nickname: null,
  typeName: "Handgun",
  serialNumber: "G1",
  status: "active",
};
const optic: RecordLabel = {
  record: { kind: "accessory", id: 3 },
  make: "Leupold",
  model: "VX-5HD 3-15x44",
  nickname: null,
  typeName: "Optic",
  serialNumber: null,
  status: "active",
};

const impact: PolicyDeletionImpact = {
  isExpired: false,
  isBlanketInForce: false,
  scheduledCounts: { firearms: 2, accessories: 0 },
  scheduledRecords: [colt, glock],
  blanketCounts: { firearms: 0, accessories: 0 },
  unscheduleOutcome: "uninsured",
  otherPolicies: [
    { id: 4, name: "Homeowner's rider", isExpired: false },
    { id: 5, name: "Old rider", isExpired: true },
  ],
  documentCount: 0,
};

function renderDialog(overrides: Partial<PolicyDeletionImpact> = {}) {
  vi.mocked(insuranceService.getPolicyDeletionImpact).mockResolvedValue({
    ...impact,
    ...overrides,
  });
  const onDeleted = vi.fn().mockResolvedValue(undefined);
  const onOpenChange = vi.fn();
  render(
    <PolicyDeleteDialog open onOpenChange={onOpenChange} policy={policy} onDeleted={onDeleted} />,
  );
  return { onDeleted, onOpenChange };
}

const deleteButton = () => screen.findByRole("button", { name: "Delete policy" });

describe("PolicyDeleteDialog (001 FR-034)", () => {
  beforeEach(() => {
    vi.mocked(insuranceService.deleteInsurancePolicy).mockResolvedValue({
      deleted: true,
      movedCount: 0,
      unscheduledCount: 0,
    });
  });

  it("deletes a policy with nothing scheduled on it straight away", async () => {
    const user = userEvent.setup();
    const { onDeleted } = renderDialog({
      scheduledCounts: { firearms: 0, accessories: 0 },
      scheduledRecords: [],
    });

    await user.click(await deleteButton());

    expect(insuranceService.deleteInsurancePolicy).toHaveBeenCalledWith(
      DEFAULT_SCOPE,
      3,
      true,
      undefined,
    );
    expect(onDeleted).toHaveBeenCalled();
  });

  // 001 US3-9
  it("lists the scheduled records, with nicknames, and holds delete back until a choice is made", async () => {
    renderDialog();

    const items = await screen.findAllByRole("listitem");
    expect(items[0]).toHaveTextContent("Colt Python “Snake”");
    expect(items[1]).toHaveTextContent("Glock 19");
    expect(await deleteButton()).toBeDisabled();
  });

  it("counts and lists scheduled firearms and accessories together, each by its name (006 US1, FR-009)", async () => {
    const user = userEvent.setup();
    renderDialog({
      scheduledCounts: { firearms: 2, accessories: 1 },
      scheduledRecords: [colt, glock, optic],
    });

    const items = await screen.findAllByRole("listitem");
    expect(items).toHaveLength(3);
    expect(items[2]).toHaveTextContent("Leupold VX-5HD 3-15x44 · Optic");
    expect(
      screen.getByText(/2 firearms and 1 accessory are scheduled under it/),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: /Leave unscheduled/ }));
    expect(
      screen.getByRole("checkbox", {
        name: "2 firearms and 1 accessory will lose their scheduled coverage",
      }),
    ).toBeInTheDocument();
  });

  // 001 US3-9
  it("moves the firearms to another policy, reminding the user to check its coverage", async () => {
    const user = userEvent.setup();
    renderDialog();

    await user.click(await screen.findByRole("radio", { name: /Move to another policy/ }));
    expect(await deleteButton()).toBeDisabled(); // no target chosen yet
    expect(screen.getByText(/keeps its scheduled amount/i)).toBeInTheDocument();
    expect(
      screen.getByText(/confirm that the new policy actually covers these firearms\./i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("combobox", { name: "Move to" }));
    await user.click(await screen.findByRole("option", { name: /Homeowner's rider/ }));
    await user.click(await deleteButton());

    expect(insuranceService.deleteInsurancePolicy).toHaveBeenCalledWith(DEFAULT_SCOPE, 3, true, {
      action: "move",
      targetPolicyId: 4,
    });
  });

  it("warns when the chosen target has itself expired", async () => {
    const user = userEvent.setup();
    renderDialog();

    await user.click(await screen.findByRole("radio", { name: /Move to another policy/ }));
    await user.click(screen.getByRole("combobox", { name: "Move to" }));
    await user.click(await screen.findByRole("option", { name: /Old rider/ }));

    expect(screen.getByText(/that policy has expired/i)).toBeInTheDocument();
  });

  // 001 US3-9
  it("needs the stronger confirmation to leave a non-expired policy's firearms unscheduled", async () => {
    const user = userEvent.setup();
    renderDialog();

    await user.click(await screen.findByRole("radio", { name: /Leave unscheduled/ }));
    expect(screen.getByText(/will be uninsured/i)).toBeInTheDocument();
    expect(await deleteButton()).toBeDisabled();

    await user.click(
      screen.getByRole("checkbox", { name: /2 firearms will lose their scheduled coverage/ }),
    );
    await user.click(await deleteButton());

    expect(insuranceService.deleteInsurancePolicy).toHaveBeenCalledWith(DEFAULT_SCOPE, 3, true, {
      action: "unschedule",
      confirmUnschedule: true,
    });
  });

  // Issue #44: Enter operates the focused control and never submits from a
  // radio, checkbox or select; on Delete it deletes.
  it("only operates a radio or the acknowledgement on Enter, and deletes on Enter at Delete", async () => {
    const user = userEvent.setup();
    renderDialog();
    const radio = await screen.findByRole("radio", { name: /Leave unscheduled/ });
    await user.click(radio);
    const acknowledge = screen.getByRole("checkbox", {
      name: /2 firearms will lose their scheduled coverage/,
    });
    await user.click(acknowledge);
    expect(await deleteButton()).toBeEnabled();

    radio.focus();
    await user.keyboard("{Enter}");
    acknowledge.focus();
    await user.keyboard("{Enter}");

    expect(insuranceService.deleteInsurancePolicy).not.toHaveBeenCalled();
    expect(acknowledge).toBeChecked();

    (await deleteButton()).focus();
    await user.keyboard("{Enter}");
    expect(insuranceService.deleteInsurancePolicy).toHaveBeenCalledTimes(1);
  });

  it("does nothing on Enter in a radio while delete is held back", async () => {
    const user = userEvent.setup();
    renderDialog();
    const radio = await screen.findByRole("radio", { name: /Leave unscheduled/ });
    await user.click(radio);
    expect(await deleteButton()).toBeDisabled();

    await user.keyboard("{Enter}");

    expect(insuranceService.deleteInsurancePolicy).not.toHaveBeenCalled();
  });

  it("says unscheduled firearms are left to other unscheduled coverage when it is in force", async () => {
    const user = userEvent.setup();
    renderDialog({ unscheduleOutcome: "blanket" });

    await user.click(await screen.findByRole("radio", { name: /Leave unscheduled/ }));

    expect(screen.getByText(/left to the unscheduled coverage in force/i)).toBeInTheDocument();
  });

  // 029 FR-010
  it("says some are left to other unscheduled coverage and some uninsured when each place differs", async () => {
    const user = userEvent.setup();
    renderDialog({ unscheduleOutcome: "mixed" });

    await user.click(await screen.findByRole("radio", { name: /Leave unscheduled/ }));

    expect(
      screen.getByText(
        /left to the unscheduled coverage in force where it applies, and otherwise uninsured/i,
      ),
    ).toBeInTheDocument();
  });

  // 001 US3-10
  it("asks only for the warning to be acknowledged when the policy has expired", async () => {
    const user = userEvent.setup();
    renderDialog({ isExpired: true });

    expect(await screen.findByText(/already treated as uninsured/i)).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: /Leave unscheduled/ }));
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    await user.click(await deleteButton());

    expect(insuranceService.deleteInsurancePolicy).toHaveBeenCalledWith(DEFAULT_SCOPE, 3, true, {
      action: "unschedule",
    });
  });

  it("offers only leaving them unscheduled when there is no other policy", async () => {
    renderDialog({ otherPolicies: [] });

    expect(await screen.findByRole("radio", { name: /Leave unscheduled/ })).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: /Move to another policy/ })).not.toBeInTheDocument();
  });

  // 001 US3-15
  it("warns how many unscheduled firearms lose coverage when the unscheduled coverage in force is deleted", async () => {
    renderDialog({
      scheduledCounts: { firearms: 0, accessories: 0 },
      scheduledRecords: [],
      isBlanketInForce: true,
      blanketCounts: { firearms: 10, accessories: 2 },
    });

    expect(
      await screen.findByText(/10 firearms and 2 accessories that aren't scheduled/),
    ).toBeInTheDocument();
    expect(screen.getByText(/scheduled will lose it/i)).toBeInTheDocument();
  });

  it("counts an accessory among the records that lose blanket coverage", async () => {
    renderDialog({
      scheduledCounts: { firearms: 0, accessories: 0 },
      scheduledRecords: [],
      isBlanketInForce: true,
      blanketCounts: { firearms: 0, accessories: 1 },
    });

    expect(await screen.findByText(/1 accessory that isn't scheduled/)).toBeInTheDocument();
  });

  it("keeps the dialog open and shows the reason when the deletion is refused", async () => {
    const user = userEvent.setup();
    vi.mocked(insuranceService.deleteInsurancePolicy).mockRejectedValue(
      new CommandFailure({
        code: "POLICY_HAS_FIREARMS",
        message: "This policy still covers 2 firearm(s).",
      }),
    );
    const { onDeleted, onOpenChange } = renderDialog({
      scheduledCounts: { firearms: 0, accessories: 0 },
      scheduledRecords: [],
    });

    await user.click(await deleteButton());

    expect(await screen.findByText("This policy still covers 2 firearm(s).")).toBeInTheDocument();
    expect(onDeleted).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });
});

// #116: its choices are most of its height, so a centered dialog that opened
// without them and grew when they came moved by half of that.
describe("PolicyDeleteDialog opens at the size it keeps (#116)", () => {
  function renderOpen() {
    render(
      <PolicyDeleteDialog
        open
        onOpenChange={vi.fn()}
        policy={policy}
        onDeleted={vi.fn().mockResolvedValue(undefined)}
      />,
    );
  }

  /** A `getPolicyDeletionImpact` that answers when the test says so. */
  function holdImpact() {
    let answer: (loaded: PolicyDeletionImpact) => void = () => {};
    vi.mocked(insuranceService.getPolicyDeletionImpact).mockReturnValue(
      new Promise((resolve) => (answer = resolve)),
    );
    renderOpen();
    return (loaded: PolicyDeletionImpact) => act(async () => answer(loaded));
  }

  it("shows nothing until what the policy covers is read, then opens with the choices", async () => {
    const answer = holdImpact();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await answer(impact);

    const dialog = screen.getByRole("alertdialog", { name: "Delete Collectibles rider?" });
    expect(within(dialog).getByRole("radio", { name: /Leave unscheduled/ })).toBeInTheDocument();
    expect(within(dialog).queryByText("Checking what this policy covers…")).not.toBeInTheDocument();
  });

  it("opens anyway when reading is slow, saying that it is still checking", async () => {
    const answer = holdImpact();

    expect(await screen.findByText("Checking what this policy covers…")).toBeInTheDocument();
    await answer(impact);
    expect(screen.getByRole("radio", { name: /Leave unscheduled/ })).toBeInTheDocument();
  });

  it("opens with the reason when reading fails", async () => {
    vi.mocked(insuranceService.getPolicyDeletionImpact).mockRejectedValue(
      new CommandFailure({ code: "INTERNAL_ERROR", message: "This policy couldn't be checked." }),
    );
    renderOpen();

    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByRole("alert")).toHaveTextContent("This policy couldn't be checked.");
  });
});

describe("019 US2 - Delete a policy and its documents together", () => {
  const LINE = /deleted with it, and can't be recovered/;

  // 019 US2-1, 019 FR-006: how many documents go, beside the scheduling choices.
  it("says how many of its documents are deleted with it", async () => {
    renderDialog({ documentCount: 2 });

    expect(
      await screen.findByText("Its 2 documents are deleted with it, and can't be recovered."),
    ).toBeInTheDocument();
    // The choices for what is scheduled under it are still there.
    expect(screen.getByRole("radio", { name: /Leave unscheduled/ })).toBeInTheDocument();
  });

  it("says 'Its document' for one", async () => {
    renderDialog({
      documentCount: 1,
      scheduledCounts: { firearms: 0, accessories: 0 },
      scheduledRecords: [],
    });

    expect(
      await screen.findByText("Its document is deleted with it, and can't be recovered."),
    ).toBeInTheDocument();
  });

  // 019 FR-006: a policy without documents says nothing about them.
  it("says nothing about documents when the policy has none", async () => {
    renderDialog({ documentCount: 0 });

    await deleteButton();
    expect(screen.queryByText(LINE)).not.toBeInTheDocument();
  });

  // 019 US2-4: cancelling deletes nothing.
  it("deletes nothing when cancelled", async () => {
    vi.mocked(insuranceService.deleteInsurancePolicy).mockClear();
    const user = userEvent.setup();
    const { onOpenChange } = renderDialog({
      documentCount: 2,
      scheduledCounts: { firearms: 0, accessories: 0 },
      scheduledRecords: [],
    });

    await screen.findByText(LINE);
    await user.click(screen.getByRole("button", { name: "Cancel" }));

    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(insuranceService.deleteInsurancePolicy).not.toHaveBeenCalled();
  });
});
