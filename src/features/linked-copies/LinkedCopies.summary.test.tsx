import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { linkState } from "./testData";
import type { ChangesSummary } from "./types";

vi.mock("./linkedCopiesService");

// 042 FR-010: deletes apply unasked and are listed afterwards, those of an apply
// that runs while the list is open included, since Dismiss clears the whole list.

const line = (label: string) => ({ label, groups: [], from: "Desk B" });
const FIRST: ChangesSummary = {
  at: "2026-12-17T09:00:00Z",
  new: [line("Anvil")],
  changed: [],
  deleted: [],
};
const LATER: ChangesSummary = { ...FIRST, deleted: [line("Beacon")] };

let announce = () => {};

beforeEach(() => {
  vi.mocked(service.getLinkState).mockResolvedValue(
    linkState({ status: "changed", hasSummary: true }),
  );
  vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
  vi.mocked(service.onCompareEnded).mockReturnValue(() => {});
  const listeners = new Set<() => void>();
  vi.mocked(service.onCollectionChanged).mockImplementation((handler) => {
    listeners.add(handler);
    return () => listeners.delete(handler);
  });
  announce = () => listeners.forEach((handler) => handler());
  vi.mocked(service.takeChangesSummary).mockResolvedValue(FIRST);
});

describe("042 US2 - LinkedCopies while What changed is open", () => {
  it("adds what a later apply changed to the list", async () => {
    const user = userEvent.setup();
    render(<LinkedCopies open={false} onOpenChange={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: "What changed" }));
    expect(await screen.findByText("Anvil")).toBeInTheDocument();

    vi.mocked(service.takeChangesSummary).mockResolvedValue(LATER);
    act(() => announce());

    expect(await screen.findByText("Beacon")).toBeInTheDocument();
  });
});
