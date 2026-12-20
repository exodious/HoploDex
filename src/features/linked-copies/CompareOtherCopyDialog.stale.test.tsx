import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { conflict } from "./testData";

// 042 SC-002: a choice made on rows that have changed takes nothing, and the rows
// are listed again for a new one (`apply_other_copy`'s `LINK_ROWS_CHANGED`).

describe("042 US7 - CompareOtherCopyDialog with rows that changed", () => {
  it("shows the new rows with nothing chosen", async () => {
    const user = userEvent.setup();
    const onApply = vi.fn().mockRejectedValue(
      new CommandFailure({
        code: "LINK_ROWS_CHANGED",
        message: "These differences have changed.",
        details: { rows: [conflict({ key: "k1", mine: "Edited since" })] },
      }),
    );
    render(
      <CompareOtherCopyDialog
        open
        onChooseFile={vi.fn().mockResolvedValue({ token: "t1", label: "Collection.hoplodex" })}
        onCompare={vi.fn().mockResolvedValue([conflict({ key: "k1", mine: "Range gun" })])}
        onApply={onApply}
        onMakeLinkedCopy={vi.fn()}
        onDiscard={vi.fn()}
        onOpenChange={vi.fn()}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Choose file…" }));
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(await screen.findByRole("radio", { name: "Take theirs" }));
    await user.click(screen.getByRole("button", { name: "Apply choices" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("These differences have changed.");
    expect(screen.getByText("Edited since")).toBeInTheDocument();
    expect(screen.queryByText("Range gun")).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Take theirs" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeDisabled();
  });
});
