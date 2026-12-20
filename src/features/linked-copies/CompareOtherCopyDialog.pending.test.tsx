import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { conflict } from "./testData";

// 042 FR-024: what is being applied can't be canceled, so the dialog, which
// holds the comparison, stays until the apply has ended.

describe("042 US7 - CompareOtherCopyDialog while the choices are applied", () => {
  it("offers no way out until the apply has ended", async () => {
    const user = userEvent.setup();
    let end: (applied: number) => void = () => {};
    const onDiscard = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <CompareOtherCopyDialog
        open
        onChooseFile={vi.fn().mockResolvedValue({ token: "t1", label: "Collection.hoplodex" })}
        onCompare={vi.fn().mockResolvedValue([conflict()])}
        onApply={() => new Promise<number>((resolve) => (end = resolve))}
        onMakeLinkedCopy={vi.fn()}
        onDiscard={onDiscard}
        onOpenChange={onOpenChange}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Choose file…" }));
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(await screen.findByRole("radio", { name: "Take theirs" }));
    await user.click(screen.getByRole("button", { name: "Apply choices" }));

    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Back" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Close" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(onDiscard).not.toHaveBeenCalled();
    expect(onOpenChange).not.toHaveBeenCalled();

    end(1);
    expect(await screen.findByRole("button", { name: "Finish" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Close" })).toBeInTheDocument();
  });
});
