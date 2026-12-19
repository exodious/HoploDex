import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SettleConflictsDialog } from "./SettleConflictsDialog";
import { conflict } from "./testData";

// 042 FR-005: choices being applied can't be canceled.

describe("042 US3 - SettleConflictsDialog while the choices are applied", () => {
  it("offers no way out until the apply has ended", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    render(
      <SettleConflictsDialog
        open
        conflicts={[conflict()]}
        onApply={() => new Promise<void>(() => {})}
        onOpenChange={onOpenChange}
      />,
    );
    await user.click(screen.getByRole("radio", { name: "Take theirs" }));
    await user.click(screen.getByRole("button", { name: "Apply choices" }));

    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Close" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(onOpenChange).not.toHaveBeenCalled();
  });
});
