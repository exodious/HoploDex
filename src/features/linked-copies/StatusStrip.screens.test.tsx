import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { says, doesNotSay } from "./says";
import { StatusStrip } from "./StatusStrip";
import { linkState, notice } from "./testData";

// 042 FR-019: the approved words on the strip (issues #450, #454).

function strip(over: Parameters<typeof linkState>[0]) {
  return render(
    <StatusStrip
      state={linkState(over)}
      onSettle={vi.fn()}
      onReview={vi.fn()}
      onShowChanges={vi.fn()}
      onDismissChanges={vi.fn()}
      onChooseFolder={vi.fn()}
      onOpenLinkedCopies={vi.fn()}
    />,
  );
}

const status = () => screen.getByRole("status");
const WAIT = "Nothing is sent or applied until you answer.";

describe("042 US2 - StatusStrip words", () => {
  it("counts the applied records and names their one sender", () => {
    strip({
      status: "changed",
      hasSummary: true,
      applied: { from: "Study laptop", new: 3, changed: 5, deleted: 1 },
    });
    says(status(), "Changes from “Study laptop” were applied: 3 new, 5 changed, 1 deleted.");
  });

  it("names no one sender of several, and leaves a zero count out", () => {
    strip({ status: "changed", hasSummary: true, applied: { new: 0, changed: 2, deleted: 0 } });
    says(status(), "Changes from other copies were applied: 2 changed.");
    doesNotSay(status(), "0 new");
    doesNotSay(status(), "0 deleted");
  });

  it("dismisses with a × that is named Dismiss", () => {
    strip({
      status: "changed",
      hasSummary: true,
      applied: { from: "Study laptop", new: 1, changed: 0, deleted: 0 },
    });
    expect(screen.getByRole("button", { name: "Dismiss" }).textContent).not.toContain("Dismiss");
  });

  it("keeps an empty live region while there is nothing to say", () => {
    strip({ status: "none" });
    expect(status()).toBeEmptyDOMElement();
  });
});

describe("042 US3 - StatusStrip words", () => {
  it.each([
    [
      3,
      "3 changes from other copies conflict with yours. Nothing from other copies is applied until you settle them. You can keep working.",
    ],
    [
      1,
      "1 change from another copy conflicts with yours. Nothing from other copies is applied until you settle it. You can keep working.",
    ],
  ])("says %i conflicting changes", (conflictCount, words) => {
    strip({ status: "conflicts", conflictCount });
    says(status(), words);
  });
});

describe("042 US4 - StatusStrip words", () => {
  const garage = notice({ id: "g", about: "Garage laptop" });
  const move = notice({ id: "m", kind: "moved", about: "Study laptop" });
  const tampering = (id: string) => notice({ id, kind: "tampering", about: "Study laptop" });

  it.each([
    ["a new copy", [garage], `A new copy, “Garage laptop”, wants to join this collection. ${WAIT}`],
    ["a move", [move], `“Study laptop” moved to another computer. ${WAIT}`],
    [
      "a removal",
      [notice({ kind: "removed", about: "Old netbook", by: "Study laptop" })],
      `“Study laptop” wants to remove “Old netbook” from this collection. ${WAIT}`,
    ],
    // The two notices that contradict each other are one question about one copy.
    [
      "tampering",
      [tampering("t1"), tampering("t2")],
      `“Study laptop” sent changes that don't add up. ${WAIT}`,
    ],
    ["two copies", [garage, move], `2 notices are waiting for your answer. ${WAIT}`],
  ])("says which question waits: %s", (_what, notices, words) => {
    strip({ status: "noticeWaiting", notices });
    says(status(), words);
  });
});

describe("042 US1 - StatusStrip words", () => {
  it.each([
    ["noFolder", "Choose the folder this copy exchanges changes through."],
    ["folderUnreachable", "Can't reach the exchange folder; your changes wait."],
  ] as const)("says %s", (state, words) => {
    strip({ status: state });
    says(status(), words);
  });
});
