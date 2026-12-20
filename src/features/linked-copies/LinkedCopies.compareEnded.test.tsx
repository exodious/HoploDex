import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { linkState } from "./testData";

vi.mock("./linkedCopiesService");

// 042 FR-025: a screen lock or a sleep drops the held comparison; the dialog
// that holds its rows closes with it.

let compareEnded: () => void = () => {};

beforeEach(() => {
  vi.mocked(service.getLinkState).mockResolvedValue(
    linkState({ problems: [{ kind: "mismatch", copy: "Study laptop", copyId: "c2" }] }),
  );
  vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
  vi.mocked(service.onCollectionChanged).mockReturnValue(() => {});
  vi.mocked(service.onCompareEnded).mockImplementation((handler) => {
    compareEnded = handler;
    return () => {};
  });
});

describe("LinkedCopies after the comparison was dropped (042 FR-025)", () => {
  it("closes the comparison dialog", async () => {
    const user = userEvent.setup();
    render(<LinkedCopies open onOpenChange={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: "Compare with another copy…" }));
    expect(await screen.findByRole("dialog", { name: /compare/i })).toBeInTheDocument();

    act(() => compareEnded());

    expect(screen.queryByRole("dialog", { name: /compare/i })).not.toBeInTheDocument();
  });

  it("leaves another dialog alone", async () => {
    render(<LinkedCopies open onOpenChange={vi.fn()} />);
    await screen.findByRole("button", { name: "Compare with another copy…" });

    act(() => compareEnded());

    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
