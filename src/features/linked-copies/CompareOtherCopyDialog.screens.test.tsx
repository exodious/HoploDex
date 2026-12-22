import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { says } from "./says";
import { conflict } from "./testData";
import type { Conflict } from "./types";

// 042 FR-022 to FR-026: the file check's effect on step 2, *Back*, the bulk
// buttons and the approved words (issues #452, #454).

const ADD = conflict({
  key: "a",
  uid: "a",
  label: "Mossberg 500",
  mine: undefined,
  theirs: "In the collection",
  choices: [
    { value: "mine", label: "Leave it" },
    { value: "theirs", label: "Add it" },
  ],
});
const EDIT = conflict({ key: "b", uid: "b", label: "Glock 19" });

function renderDialog(over: Partial<React.ComponentProps<typeof CompareOtherCopyDialog>> = {}) {
  const props = {
    open: true,
    otherName: "Study laptop",
    onChooseFile: vi.fn().mockResolvedValue({ token: "t1", label: "Good.hoplodex" }),
    onCompare: vi.fn().mockResolvedValue([ADD, EDIT]),
    onApply: vi.fn().mockResolvedValue(2),
    onMakeLinkedCopy: vi.fn(),
    onDiscard: vi.fn(),
    onOpenChange: vi.fn(),
    ...over,
  };
  render(<CompareOtherCopyDialog {...props} />);
  return props;
}

const button = (name: string) => screen.getByRole("button", { name });
const click = (name: string) => userEvent.click(button(name));
const dialog = () => screen.getByRole("dialog");

async function toStepFour() {
  await click("Next");
  await click("Choose file…");
  await click("Next");
  await screen.findByRole("radio", { name: "Add it" });
}

/** The bulk button that isn't inside one record's group. */
const listWide = (name: string) =>
  screen.getAllByRole("button", { name }).find((b) => !b.closest('[role="group"]')) as HTMLElement;

describe("042 US7 - Compare: a wrong file", () => {
  it("replaces an earlier choice, says why and leaves Next off", async () => {
    const onChooseFile = vi
      .fn()
      .mockResolvedValueOnce({ token: "t1", label: "Good.hoplodex" })
      .mockRejectedValueOnce(
        new CommandFailure({ code: "VALIDATION_ERROR", message: "That file can't be read." }),
      );
    renderDialog({ onChooseFile });
    await click("Next");
    await click("Choose file…");
    expect(button("Next")).toBeEnabled();

    await click("Choose file…");

    expect(await screen.findByRole("alert")).toHaveTextContent("That file can't be read.");
    expect(screen.queryByText("Good.hoplodex")).toBeNull();
    expect(button("Next")).toBeDisabled();
  });

  it("has Back on step 2", async () => {
    renderDialog();
    await click("Next");
    await click("Back");
    expect(screen.getByText("Step 1 of 5")).toBeInTheDocument();
  });
});

describe("042 US7 - Compare: choosing in bulk", () => {
  it("chooses every row for the whole list, added records included", async () => {
    const props = renderDialog();
    await toStepFour();
    await userEvent.click(listWide("Take all theirs"));
    await click("Apply choices");
    expect(props.onApply).toHaveBeenCalledWith({ a: "theirs", b: "theirs" });
  });

  it("chooses one record's rows from its own buttons", async () => {
    renderDialog();
    await toStepFour();
    const mossberg = screen.getByRole("group", { name: /Mossberg 500/ });
    await userEvent.click(within(mossberg).getByRole("button", { name: "Keep all mine" }));
    expect(screen.getByRole("radio", { name: "Leave it" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Keep mine" })).not.toBeChecked();
    expect(button("Apply choices")).toBeDisabled();
    await userEvent.click(listWide("Keep all mine"));
    expect(button("Apply choices")).toBeEnabled();
  });

  it("keeps the choices on unchanged rows when the differences are listed again", async () => {
    renderDialog({
      onApply: vi.fn().mockRejectedValue(
        new CommandFailure({
          code: "LINK_ROWS_CHANGED",
          message: "These differences have changed.",
          details: { rows: [ADD, { ...EDIT, theirs: "Edited since" } as Conflict] },
        }),
      ),
    });
    await toStepFour();
    await userEvent.click(screen.getByRole("radio", { name: "Add it" }));
    await userEvent.click(screen.getByRole("radio", { name: "Take theirs" }));

    await click("Apply choices");

    await screen.findByText("Edited since");
    expect(screen.getByRole("radio", { name: "Add it" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Take theirs" })).not.toBeChecked();
    expect(button("Apply choices")).toBeDisabled();
  });
});

describe("042 US7 - Compare words", () => {
  it.each([
    [
      "a named copy",
      "Study laptop",
      "Choose the collection file of “Study laptop”. If it is on the other computer, copy it here first.",
      "Type the passphrase of “Study laptop” in the passphrase window.",
    ],
    [
      "no copy named",
      undefined,
      "Choose the other copy's collection file. If it is on the other computer, copy it here first.",
      "Type the passphrase of the other copy in the passphrase window.",
    ],
  ])("says steps 2 to 4 for %s", async (_what, otherName, choose, type) => {
    let finish: (rows: Conflict[]) => void = () => {};
    renderDialog({ otherName, onCompare: () => new Promise<Conflict[]>((r) => (finish = r)) });
    await click("Next");
    says(dialog(), choose);
    says(dialog(), "Next, the app asks for that copy's passphrase in its own window.");
    await click("Choose file…");
    await click("Next");
    says(dialog(), type);
    says(dialog(), "The window is open in front of this one. Nothing is typed on this page.");
    finish([ADD, EDIT]);
    await screen.findByRole("radio", { name: "Add it" });
    says(
      dialog(),
      "Choose for each difference. Nothing is applied until every row has a choice, and nothing is deleted from this copy.",
    );
    says(dialog(), "2 differences");
  });

  const AGAIN =
    "To use both computers again, make a new linked copy from this one for “Study laptop”, then remove the old “Study laptop” from the list. The app does neither on its own.";

  it.each([
    [3, "Study laptop", "Done. 3 changes were taken from “Study laptop”."],
    [1, "Study laptop", "Done. 1 change was taken from “Study laptop”."],
    [0, "Study laptop", "Done. Nothing was taken from “Study laptop”."],
    [3, undefined, "Done. 3 changes were taken from the other copy."],
  ])("says step 5 for %i taken from %s", async (taken, otherName, done) => {
    renderDialog({ otherName, onApply: vi.fn().mockResolvedValue(taken) });
    await toStepFour();
    await userEvent.click(screen.getByRole("radio", { name: "Add it" }));
    await userEvent.click(screen.getByRole("radio", { name: "Keep mine" }));
    await click("Apply choices");
    await screen.findByRole("button", { name: "Finish" });
    says(dialog(), done);
    says(dialog(), "This copy now holds what you chose.");
    says(
      dialog(),
      otherName
        ? AGAIN
        : "make a new linked copy from this one for the other computer, then remove the old copy from the list.",
    );
  });
});
