import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SettleConflictsDialog } from "./SettleConflictsDialog";
import { conflict } from "./testData";
import type { Conflict } from "./types";

// 042 US3, FR-008, FR-009: one choice per row, none preselected; nothing
// applies until every row has one.

function renderDialog(conflicts: Conflict[]) {
  const onApply = vi.fn();
  const onOpenChange = vi.fn();
  render(
    <SettleConflictsDialog
      open
      conflicts={conflicts}
      onApply={onApply}
      onOpenChange={onOpenChange}
    />,
  );
  return { onApply, onOpenChange };
}

const TWO = [
  conflict({ key: "k1", fieldGroup: "notes", label: "Glock 19" }),
  conflict({ key: "k2", fieldGroup: "value", label: "Glock 19", mine: "$620", theirs: "$650" }),
  conflict({
    key: "k3",
    fieldGroup: "record",
    label: "Ruger 10/22",
    mine: "Changed here",
    theirs: "Deleted",
    choices: [
      { value: "mine", label: "Keep it" },
      { value: "theirs", label: "Delete it" },
    ],
  }),
];

describe("042 US3 - SettleConflictsDialog", () => {
  it("shows what each copy holds, under the other copy's name, for each record", () => {
    renderDialog(TWO);
    expect(screen.getByRole("heading", { name: /Glock 19/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: /Ruger 10\/22/ })).toBeInTheDocument();
    expect(screen.getAllByRole("columnheader", { name: "Study laptop" }).length).toBeGreaterThan(0);
    expect(screen.getByText("Range gun")).toBeInTheDocument();
    expect(screen.getByText("Carry gun")).toBeInTheDocument();
  });

  it("preselects nothing and keeps Apply off until every row has a choice", async () => {
    const { onApply } = renderDialog(TWO);
    screen.getAllByRole("radio").forEach((radio) => expect(radio).not.toBeChecked());
    const apply = screen.getByRole("button", { name: "Apply choices" });
    expect(apply).toBeDisabled();

    await userEvent.click(screen.getAllByRole("radio", { name: "Keep mine" })[0]);
    await userEvent.click(screen.getAllByRole("radio", { name: "Take theirs" })[1]);
    expect(apply).toBeDisabled();
    await userEvent.click(screen.getByRole("radio", { name: "Delete it" }));
    expect(apply).toBeEnabled();

    await userEvent.click(apply);
    expect(onApply).toHaveBeenCalledWith({ k1: "mine", k2: "theirs", k3: "theirs" });
  });

  it("has a shortcut for one record and one for every record", async () => {
    const { onApply } = renderDialog(TWO);
    const glock = screen.getByRole("group", { name: /Glock 19/ });
    await userEvent.click(within(glock).getByRole("button", { name: "Keep all mine" }));
    expect(within(glock).getAllByRole("radio", { name: "Keep mine" })[0]).toBeChecked();
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeDisabled();

    await userEvent.click(screen.getByRole("button", { name: "Take everything theirs" }));
    await userEvent.click(screen.getByRole("button", { name: "Apply choices" }));
    expect(onApply).toHaveBeenCalledWith({ k1: "theirs", k2: "theirs", k3: "theirs" });
  });

  it("shows the save rule's message on a refused change and asks the same way", async () => {
    const { onApply } = renderDialog([
      conflict({
        key: "r1",
        label: "Glock 19",
        refusal: "A firearm with that make, model and serial number already exists.",
        mine: undefined,
        theirs: undefined,
      }),
    ]);
    expect(screen.getByText(/already exists/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Keep mine" }));
    await userEvent.click(screen.getByRole("button", { name: "Apply choices" }));
    expect(onApply).toHaveBeenCalledWith({ r1: "mine" });
  });

  it("follows the one Enter rule: Enter on a choice only operates the choice", async () => {
    const { onApply } = renderDialog([conflict()]);
    const radio = screen.getByRole("radio", { name: "Keep mine" });
    radio.focus();
    await userEvent.keyboard("{Enter}");
    expect(onApply).not.toHaveBeenCalled();
  });

  it("shows names written by another copy as text, never as markup", () => {
    renderDialog([conflict({ label: "<img src=x onerror=alert(1)>", from: "<b>Laptop</b>" })]);
    expect(document.querySelector("img")).toBeNull();
    expect(document.querySelector("b")).toBeNull();
    expect(screen.getByText("<img src=x onerror=alert(1)>", { exact: false })).toBeInTheDocument();
  });

  it("offers Cancel, which changes nothing", async () => {
    const { onApply, onOpenChange } = renderDialog(TWO);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onApply).not.toHaveBeenCalled();
  });
});
