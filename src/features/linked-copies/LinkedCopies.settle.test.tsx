import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { conflict, linkState } from "./testData";

vi.mock("./linkedCopiesService");

// 042 FR-009, decision 4a: choices the save rules refuse again leave Settle
// conflicts open with the fresh rows and a line saying so, nothing chosen.

const FRESH = conflict({
  key: "r1",
  label: "Colt",
  refusal: "A firearm with that make, model and serial number already exists.",
  mine: undefined,
  theirs: undefined,
  choices: [{ value: "mine", label: "Keep mine" }],
});

beforeEach(() => {
  vi.mocked(service.getLinkState).mockResolvedValue(
    linkState({ status: "conflicts", conflictCount: 1 }),
  );
  vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
  vi.mocked(service.onCollectionChanged).mockReturnValue(() => {});
  vi.mocked(service.onCompareEnded).mockReturnValue(() => {});
  vi.mocked(service.listConflicts).mockResolvedValueOnce([conflict()]);
});

describe("LinkedCopies settling (042 FR-009)", () => {
  it("keeps Settle conflicts open with the fresh rows when the choices are refused again", async () => {
    const user = userEvent.setup();
    vi.mocked(service.settleConflicts).mockResolvedValue({ result: "conflicts", written: 0 });
    vi.mocked(service.listConflicts).mockResolvedValueOnce([FRESH]);
    render(<LinkedCopies open={false} onOpenChange={vi.fn()} />);

    await user.click(await screen.findByRole("button", { name: "Settle…" }));
    await user.click(await screen.findByRole("radio", { name: "Take theirs" }));
    await user.click(screen.getByRole("button", { name: "Apply choices" }));

    expect(await screen.findByText(/refused some changes again/)).toBeInTheDocument();
    expect(screen.getByText(/already exists/)).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Keep mine" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeDisabled();
  });

  it("closes once the choices are applied", async () => {
    const user = userEvent.setup();
    vi.mocked(service.settleConflicts).mockResolvedValue({ result: "applied", written: 1 });
    render(<LinkedCopies open={false} onOpenChange={vi.fn()} />);

    await user.click(await screen.findByRole("button", { name: "Settle…" }));
    await user.click(await screen.findByRole("radio", { name: "Take theirs" }));
    await user.click(screen.getByRole("button", { name: "Apply choices" }));

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});
