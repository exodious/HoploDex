import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ChangesSummaryDialog } from "./ChangesSummaryDialog";
import type { ChangesSummary } from "./types";

// 042 US2, FR-010: what other copies changed, listed once they were applied.

const SUMMARY: ChangesSummary = {
  at: "2026-12-17T10:42:00Z",
  new: [{ label: "Mossberg 500", groups: [], from: "Study laptop" }],
  changed: [
    { label: "Glock 19", groups: ["Notes", "Storage location"], from: "Study laptop" },
    { label: "Ruger 10/22", groups: ["Estimated value"], from: "Garage laptop" },
  ],
  deleted: [{ label: "Marlin 336", groups: [], from: "Study laptop" }],
};

function renderSummary(summary: ChangesSummary = SUMMARY) {
  const onDismiss = vi.fn();
  const onOpenChange = vi.fn();
  render(
    <ChangesSummaryDialog
      open
      summary={summary}
      onDismiss={onDismiss}
      onOpenChange={onOpenChange}
    />,
  );
  return { onDismiss, onOpenChange };
}

describe("042 US2 - ChangesSummaryDialog", () => {
  it("groups new, changed and deleted records with the copy that sent each", () => {
    renderSummary();
    const groups = [
      ["New", "Mossberg 500", "Study laptop"],
      ["Changed", "Glock 19", "Study laptop"],
      ["Deleted", "Marlin 336", "Study laptop"],
    ] as const;
    for (const [heading, label, from] of groups) {
      const section = screen.getByRole("heading", {
        name: new RegExp(`^${heading}`),
      }).parentElement!;
      expect(within(section).getByText(label)).toBeInTheDocument();
      expect(within(section).getAllByText(new RegExp(from)).length).toBeGreaterThan(0);
    }
    expect(screen.getByRole("heading", { name: "Changed (2)" })).toBeInTheDocument();
    expect(screen.getByText(/Notes, Storage location/)).toBeInTheDocument();
    expect(screen.getByText(/from “Garage laptop”/)).toBeInTheDocument();
  });

  it("leaves out a group with nothing in it", () => {
    renderSummary({ ...SUMMARY, new: [], deleted: [] });
    expect(screen.queryByRole("heading", { name: /^New/ })).toBeNull();
    expect(screen.queryByRole("heading", { name: /^Deleted/ })).toBeNull();
  });

  it("says it is kept until dismissed or locked, and Dismiss drops it", async () => {
    const { onDismiss } = renderSummary();
    expect(screen.getByText(/kept until you dismiss it or lock/i)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("shows a record named like markup as text", () => {
    renderSummary({
      ...SUMMARY,
      new: [{ label: "<script>x</script>", groups: [], from: "Laptop" }],
    });
    expect(document.querySelector("script")).toBeNull();
    expect(screen.getByText("<script>x</script>")).toBeInTheDocument();
  });
});
