import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StatusStrip } from "./StatusStrip";
import { linkState, notice } from "./testData";

// 042 US2, US3, US4, FR-019: the strip under the header shows the one most
// urgent state the backend derived, with its action beside the words, and
// nothing for an unlinked collection.

function renderStrip(state: ReturnType<typeof linkState>) {
  const handlers = {
    onSettle: vi.fn(),
    onReview: vi.fn(),
    onShowChanges: vi.fn(),
    onDismissChanges: vi.fn(),
    onChooseFolder: vi.fn(),
    onOpenLinkedCopies: vi.fn(),
  };
  const view = render(<StatusStrip state={state} {...handlers} />);
  return { ...view, ...handlers };
}

describe("042 US2 - StatusStrip", () => {
  it("shows nothing for an unlinked collection or when there is nothing to say", () => {
    const unlinked = renderStrip(linkState({ linked: false, status: "none" }));
    expect(unlinked.container).toBeEmptyDOMElement();
    unlinked.unmount();
    renderStrip(linkState({ status: "none" }));
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("names a conflict and settles it from the strip", async () => {
    const strip = renderStrip(linkState({ status: "conflicts", conflictCount: 3 }));
    const text = screen.getByRole("status");
    expect(text).toHaveTextContent(/3 changes from other copies conflict with yours/i);
    expect(text).toHaveTextContent(/nothing from other copies is applied/i);
    await userEvent.click(screen.getByRole("button", { name: "Settle…" }));
    expect(strip.onSettle).toHaveBeenCalledTimes(1);
  });

  it("names a waiting notice and reviews it from the strip", async () => {
    const strip = renderStrip(linkState({ status: "noticeWaiting" }));
    expect(screen.getByRole("status")).toHaveTextContent(
      /nothing is sent or applied until you answer/i,
    );
    await userEvent.click(screen.getByRole("button", { name: "Review…" }));
    expect(strip.onReview).toHaveBeenCalledTimes(1);
  });

  it("offers the folder chooser when this computer has no exchange folder", async () => {
    const strip = renderStrip(linkState({ status: "noFolder", exchangeFolder: undefined }));
    await userEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(strip.onChooseFolder).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["folderUnreachable", /can.?t reach/i],
    ["problem", /no longer|problem|doesn.?t match|don.?t match/i],
    ["moveWaiting", /waiting|accept/i],
  ] as const)("says %s and opens Linked copies", async (status, words) => {
    const strip = renderStrip(linkState({ status }));
    expect(screen.getByRole("status")).toHaveTextContent(words);
    await userEvent.click(screen.getByRole("button", { name: "Linked copies…" }));
    expect(strip.onOpenLinkedCopies).toHaveBeenCalledTimes(1);
  });

  it("lists what changed, with a way to read it and to dismiss it", async () => {
    const strip = renderStrip(linkState({ status: "changed", hasSummary: true }));
    await userEvent.click(screen.getByRole("button", { name: "What changed" }));
    expect(strip.onShowChanges).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(strip.onDismissChanges).toHaveBeenCalledTimes(1);
  });

  it("counts two waiting copies that share a name as two notices", () => {
    renderStrip(
      linkState({
        status: "noticeWaiting",
        notices: [
          notice({ id: "n1", about: "Laptop", aboutId: "c3" }),
          notice({ id: "n2", about: "Laptop", aboutId: "c4" }),
        ],
      }),
    );
    expect(screen.getByRole("status")).toHaveTextContent("2 notices are waiting for your answer.");
  });

  it("shows one message at a time", () => {
    renderStrip(linkState({ status: "conflicts", conflictCount: 1, notices: [] }));
    expect(screen.getAllByRole("status")).toHaveLength(1);
  });
});
