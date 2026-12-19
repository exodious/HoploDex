import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SettleConflictsDialog } from "./SettleConflictsDialog";
import { conflict } from "./testData";

// 042 FR-008, FR-009: no choice is made for the person, including one made in
// an earlier opening of the dialog.

function Harness({ conflicts }: { conflicts: ReturnType<typeof conflict>[] }) {
  const [open, setOpen] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Settle…
      </button>
      <SettleConflictsDialog
        open={open}
        conflicts={conflicts}
        onApply={vi.fn()}
        onOpenChange={setOpen}
      />
    </>
  );
}

describe("SettleConflictsDialog reopened (042 FR-009)", () => {
  it("shows no row ticked and Apply off after Cancel and Settle… again", async () => {
    const user = userEvent.setup();
    render(<Harness conflicts={[conflict({ key: "k1" })]} />);
    await user.click(screen.getByRole("radio", { name: "Keep mine" }));
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await user.click(screen.getByRole("button", { name: "Settle…" }));

    screen.getAllByRole("radio").forEach((radio) => expect(radio).not.toBeChecked());
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeDisabled();
  });
});
