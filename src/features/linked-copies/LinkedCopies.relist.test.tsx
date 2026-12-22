import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { conflict, linkState } from "./testData";
import type { Conflict } from "./types";

vi.mock("./linkedCopiesService");

// 042 FR-005, FR-009: what Settle conflicts does when a settle comes back with
// nothing applied.

const ROW = conflict({ key: "r1", label: "Colt" });
const KEPT = conflict({ key: "r2", uid: "u2", label: "Glock 19" });
const REFUSED: Conflict = {
  ...ROW,
  refusal: "A firearm with that make, model and serial number already exists.",
  mine: undefined,
  theirs: undefined,
  choices: [{ value: "mine", label: "Keep mine" }],
};
const ARRIVED = /More changes arrived/;
const REFUSAL = /refused some changes again/;

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(service.getLinkState).mockResolvedValue(
    linkState({ status: "conflicts", conflictCount: 2 }),
  );
  vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
  vi.mocked(service.onCollectionChanged).mockReturnValue(() => {});
  vi.mocked(service.onCompareEnded).mockReturnValue(() => {});
  vi.mocked(service.listConflicts).mockResolvedValueOnce([ROW, KEPT]);
});

async function settle(rows: Conflict[], arrived: boolean) {
  vi.mocked(service.settleConflicts).mockResolvedValue({
    result: "conflicts",
    written: 0,
    arrived,
  });
  vi.mocked(service.listConflicts).mockResolvedValueOnce(rows);
  render(<LinkedCopies open={false} onOpenChange={vi.fn()} />);
  await userEvent.click(await screen.findByRole("button", { name: "Settle…" }));
  for (const radio of await screen.findAllByRole("radio", { name: "Take theirs" }))
    await userEvent.click(radio);
  await userEvent.click(screen.getByRole("button", { name: "Apply choices" }));
}

describe("LinkedCopies settling again (042 FR-005)", () => {
  it("closes Settle and exchanges when nothing is left to choose", async () => {
    await settle([], true);
    await vi.waitFor(() => expect(service.exchangeNow).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says only that the choice was refused, and keeps the other rows' choices", async () => {
    await settle([REFUSED, KEPT], false);
    expect(await screen.findByText(REFUSAL)).toBeInTheDocument();
    expect(screen.queryByText(ARRIVED)).toBeNull();
    expect(screen.getByRole("radio", { name: "Take theirs" })).toBeChecked();
    expect(screen.getAllByRole("radio", { name: "Keep mine" })[0]).not.toBeChecked();
  });

  it("says both when more arrived as well", async () => {
    await settle([REFUSED, KEPT], true);
    expect(await screen.findByText(REFUSAL)).toBeInTheDocument();
    expect(screen.getByText(ARRIVED)).toBeInTheDocument();
  });

  it("says only that more arrived when nothing was refused", async () => {
    await settle([{ ...ROW, theirs: "Newer" }, KEPT], true);
    expect(await screen.findByText(ARRIVED)).toBeInTheDocument();
    expect(screen.queryByText(REFUSAL)).toBeNull();
  });
});
