import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SettleConflictsDialog } from "./SettleConflictsDialog";
import { conflict } from "./testData";

// 042 FR-008, FR-009: a bulk button chooses only what a row offers. A refused
// save offers only "Keep mine", so "Take theirs" must never be set for it.

const REFUSED = conflict({
  key: "r1",
  label: "Colt",
  refusal: "A firearm with that make, model and serial number already exists.",
  mine: undefined,
  theirs: undefined,
  choices: [{ value: "mine", label: "Keep mine" }],
});
const ORDINARY = conflict({ key: "k1", label: "Glock 19" });

function renderDialog() {
  const onApply = vi.fn();
  render(
    <SettleConflictsDialog
      open
      conflicts={[ORDINARY, REFUSED]}
      onApply={onApply}
      onOpenChange={vi.fn()}
    />,
  );
  return onApply;
}

describe("SettleConflictsDialog bulk buttons (042 FR-009)", () => {
  it("leaves a refused save unchosen after Take everything theirs, so Apply stays off", async () => {
    const onApply = renderDialog();
    await userEvent.click(screen.getByRole("button", { name: "Take everything theirs" }));
    const apply = screen.getByRole("button", { name: "Apply choices" });
    expect(apply).toBeDisabled();

    const colt = screen.getByRole("group", { name: /Colt/ });
    await userEvent.click(within(colt).getByRole("radio", { name: "Keep mine" }));
    expect(apply).toBeEnabled();
    await userEvent.click(apply);
    expect(onApply).toHaveBeenCalledWith({ k1: "theirs", r1: "mine" });
  });

  it("does the same for a record's own Take all theirs", async () => {
    renderDialog();
    const colt = screen.getByRole("group", { name: /Colt/ });
    await userEvent.click(within(colt).getByRole("button", { name: "Take all theirs" }));
    await userEvent.click(screen.getByRole("button", { name: "Take everything theirs" }));
    expect(within(colt).getByRole("radio", { name: "Keep mine" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeDisabled();
  });
});
