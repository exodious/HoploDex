import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { ChangesSummaryDialog } from "./ChangesSummaryDialog";
import { says } from "./says";
import type { ChangesSummary } from "./types";

// 042 FR-010: the words of What changed (issue #454).

const line = (label: string) => ({ label, groups: [], from: "Study laptop" });

const SUMMARY: ChangesSummary = {
  at: "2026-12-17T10:42:00Z",
  new: [line("Mossberg 500")],
  changed: [
    { label: "Glock 19", groups: ["Notes"], from: "Study laptop", alsoFrom: ["Garage laptop"] },
  ],
  deleted: [line("Marlin 336")],
};

describe("042 US2 - ChangesSummaryDialog words", () => {
  it("says when, how long it is kept, what happened and from whom", () => {
    render(
      <ChangesSummaryDialog open summary={SUMMARY} onDismiss={vi.fn()} onOpenChange={vi.fn()} />,
    );
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent(
      /Applied from other copies at \d{1,2}:42( [AP]M)?\. Kept until you dismiss it or lock\./,
    );
    says(screen.getByText("Mossberg 500").closest("li")!, "Added");
    says(screen.getByText("Mossberg 500").closest("li")!, "from “Study laptop”");
    says(screen.getByText("Marlin 336").closest("li")!, "Deleted");
    says(screen.getByText("Glock 19").closest("li")!, "from Study laptop and Garage laptop");
    expect(screen.getByRole("button", { name: "Dismiss" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Close" }).map((b) => b.textContent)).toContain(
      "Close",
    );
  });
});
