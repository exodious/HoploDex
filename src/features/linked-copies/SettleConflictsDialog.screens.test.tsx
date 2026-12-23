import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { says } from "./says";
import { SettleConflictsDialog } from "./SettleConflictsDialog";
import { conflict } from "./testData";
import type { Conflict } from "./types";

// 042 FR-008: the words of Settle conflicts, for one row and several (issue
// #454).

const rows = (n: number, over: Partial<Conflict> = {}) =>
  Array.from({ length: n }, (_, i) => conflict({ key: `k${i}`, uid: `u${i}`, ...over }));

const BOTH = "before either saw the other.";
const EACH = "Choose for each; nothing is applied until every row has a choice.";
const REFUSED = { refusal: "That serial number is taken.", mine: undefined, theirs: undefined };

describe("042 US3 - SettleConflictsDialog words", () => {
  it.each([
    [
      "several rows",
      rows(3),
      "3 changes from other copies conflict with changes made here.",
      `These were changed on this copy and on “Study laptop” ${BOTH} ${EACH}`,
    ],
    [
      "one row",
      rows(1),
      "1 change from another copy conflicts with changes made here.",
      `This was changed on this copy and on “Study laptop” ${BOTH} Nothing is applied until you choose.`,
    ],
    [
      "several senders",
      [...rows(1), conflict({ key: "g", uid: "g", from: "Garage laptop" })],
      "2 changes from other copies conflict with changes made here.",
      `These were changed on this copy and on other copies ${BOTH} ${EACH}`,
    ],
    [
      "a refused save among several",
      [...rows(2), conflict({ key: "r", uid: "r", ...REFUSED })],
      "3 changes from other copies need a choice.",
      `Some of these changes can't be saved as they are. ${EACH}`,
    ],
    [
      "one refused save",
      rows(1, REFUSED),
      "1 change from another copy needs a choice.",
      "This change can't be saved as it is. Nothing is applied until you choose.",
    ],
  ])("says it for %s", (_what, conflicts, under, box) => {
    render(
      <SettleConflictsDialog open conflicts={conflicts} onApply={vi.fn()} onOpenChange={vi.fn()} />,
    );
    const dialog = screen.getByRole("dialog");
    says(dialog, under);
    says(dialog, box);
    expect(screen.getAllByRole("columnheader", { name: "Field" }).length).toBeGreaterThan(0);
  });
});
