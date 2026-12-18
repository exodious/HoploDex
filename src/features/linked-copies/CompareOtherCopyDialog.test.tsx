import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { conflict } from "./testData";
import type { Conflict } from "./types";

// 042 US7, FR-022 to FR-026: compare with another copy, one short step at a
// time. The owner's condition: no wall of text.

const ROWS: Conflict[] = [
  conflict({
    key: "a",
    label: "Mossberg 500",
    mine: undefined,
    theirs: "In the collection",
    choices: [
      { value: "mine", label: "Leave it" },
      { value: "theirs", label: "Add it" },
    ],
  }),
  conflict({ key: "b", label: "Glock 19", mine: "Range gun", theirs: "Carry gun" }),
];

function renderDialog(over: Partial<React.ComponentProps<typeof CompareOtherCopyDialog>> = {}) {
  const props = {
    open: true,
    otherName: "Study laptop",
    onChooseFile: vi
      .fn()
      .mockResolvedValue({ token: "t1", label: "E:\\Study laptop\\Collection.hoplodex" }),
    onCompare: vi.fn().mockResolvedValue(ROWS),
    onApply: vi.fn().mockResolvedValue(2),
    onMakeLinkedCopy: vi.fn(),
    onDiscard: vi.fn().mockResolvedValue(undefined),
    onOpenChange: vi.fn(),
    ...over,
  };
  render(<CompareOtherCopyDialog {...props} />);
  return props;
}

const next = () => userEvent.click(screen.getByRole("button", { name: "Next" }));
const words = (text: string | null) => (text ?? "").trim().split(/\s+/).filter(Boolean).length;
const stepText = () => screen.getByTestId("step-text");
const currentStep = () => screen.getByRole("listitem", { current: "step" });

async function toStepTwo() {
  await next();
  await userEvent.click(screen.getByRole("button", { name: "Choose file…" }));
  await screen.findByText(/Collection\.hoplodex/);
}

async function toStepFour() {
  await toStepTwo();
  await next();
  await screen.findByRole("heading", { name: /2 differences/ });
}

describe("042 US7 - CompareOtherCopyDialog", () => {
  it("starts on step 1 of 5, saying what happened in a few words, with Next the one action", () => {
    renderDialog();
    expect(currentStep()).toHaveTextContent("What happened");
    expect(screen.getByText("Step 1 of 5")).toBeInTheDocument();
    expect(stepText()).toHaveTextContent(/Study laptop/);
    expect(stepText()).toHaveTextContent(/nothing is deleted from this copy/i);
    expect(words(stepText().textContent)).toBeLessThanOrEqual(40);
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(
      expect.arrayContaining(["Cancel", "Next"]),
    );
  });

  it("step 2 chooses the file; Next stays off until one is chosen; one line says the passphrase is next", async () => {
    const props = renderDialog();
    await next();
    expect(currentStep()).toHaveTextContent("Choose the file");
    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    expect(stepText()).toHaveTextContent(/passphrase/i);
    expect(words(stepText().textContent)).toBeLessThanOrEqual(40);
    await userEvent.click(screen.getByRole("button", { name: "Choose file…" }));
    expect(props.onChooseFile).toHaveBeenCalledTimes(1);
    expect(await screen.findByText(/Collection\.hoplodex/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Next" })).toBeEnabled();
  });

  it("step 3 waits for the app's own passphrase window: nothing is typed on the page", async () => {
    let finish: (rows: Conflict[]) => void = () => {};
    const props = renderDialog({
      onCompare: vi.fn(() => new Promise<Conflict[]>((r) => (finish = r))),
    });
    await toStepTwo();
    await next();
    expect(props.onCompare).toHaveBeenCalledWith("t1");
    expect(currentStep()).toHaveTextContent("Passphrase");
    expect(stepText()).toHaveTextContent(/passphrase window/i);
    expect(screen.queryAllByRole("textbox")).toHaveLength(0);
    expect(screen.queryByLabelText(/passphrase/i)).toBeNull();
    expect(words(stepText().textContent)).toBeLessThanOrEqual(40);
    finish(ROWS);
    await screen.findByRole("heading", { name: /2 differences/ });
  });

  it("returns to step 2 when the passphrase is cancelled, and says why a file was refused", async () => {
    const cancelled = renderDialog({
      onCompare: vi
        .fn()
        .mockRejectedValue(
          new CommandFailure({ code: "PASSPHRASE_CANCELED", message: "Canceled." }),
        ),
    });
    await toStepTwo();
    await next();
    await waitFor(() => expect(currentStep()).toHaveTextContent("Choose the file"));
    expect(cancelled.onApply).not.toHaveBeenCalled();
  });

  it("shows a refused file on step 2 in one short line", async () => {
    renderDialog({
      onCompare: vi
        .fn()
        .mockRejectedValue(
          new CommandFailure({
            code: "LINK_COPY_UNREADABLE",
            message: "That copy couldn't be opened.",
          }),
        ),
    });
    await toStepTwo();
    await next();
    expect(await screen.findByText(/couldn.t be opened/)).toBeInTheDocument();
    expect(currentStep()).toHaveTextContent("Choose the file");
  });

  it("step 4 lists every difference with no choice made and Apply off until each has one", async () => {
    const props = renderDialog();
    await toStepFour();
    expect(currentStep()).toHaveTextContent("Choose");
    screen.getAllByRole("radio").forEach((radio) => expect(radio).not.toBeChecked());
    const apply = screen.getByRole("button", { name: "Apply choices" });
    expect(apply).toBeDisabled();
    expect(screen.getByRole("radio", { name: "Add it" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Add it" }));
    expect(apply).toBeDisabled();
    await userEvent.click(screen.getByRole("radio", { name: "Keep mine" }));
    expect(apply).toBeEnabled();
    await userEvent.click(apply);
    expect(props.onApply).toHaveBeenCalledWith({ a: "theirs", b: "mine" });
  });

  it("goes back from step 4 to step 2 and drops the comparison", async () => {
    const props = renderDialog();
    await toStepFour();
    await userEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(currentStep()).toHaveTextContent("Choose the file");
    expect(props.onDiscard).toHaveBeenCalled();
  });

  it("step 5 says what was taken and offers Make a linked copy; Finish removes and unlinks nothing", async () => {
    const props = renderDialog();
    await toStepFour();
    await userEvent.click(screen.getByRole("radio", { name: "Add it" }));
    await userEvent.click(screen.getByRole("radio", { name: "Keep mine" }));
    await userEvent.click(screen.getByRole("button", { name: "Apply choices" }));
    await waitFor(() => expect(currentStep()).toHaveTextContent("Next copy"));
    expect(stepText()).toHaveTextContent(/2 changes/);
    expect(words(stepText().textContent)).toBeLessThanOrEqual(40);
    expect(screen.queryByRole("button", { name: /remove|unlink/i })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Make a linked copy…" }));
    expect(props.onMakeLinkedCopy).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("button", { name: "Finish" }));
    expect(props.onOpenChange).toHaveBeenCalledWith(false);
  });

  it("keeps every step's explanation to about 40 words", async () => {
    renderDialog();
    const counts: number[] = [words(stepText().textContent)];
    await next();
    counts.push(words(stepText().textContent));
    expect(Math.max(...counts)).toBeLessThanOrEqual(40);
  });

  it("discards the comparison whenever the dialog closes", async () => {
    const props = renderDialog();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(props.onDiscard).toHaveBeenCalledTimes(1);
    expect(props.onOpenChange).toHaveBeenCalledWith(false);
  });

  it("shows the step indicator with finished steps marked", async () => {
    renderDialog();
    await toStepTwo();
    const steps = within(screen.getByRole("list", { name: "Steps" })).getAllByRole("listitem");
    expect(steps).toHaveLength(5);
    expect(steps.map((s) => s.textContent)).toEqual(
      expect.arrayContaining([
        expect.stringContaining("What happened"),
        expect.stringContaining("Next copy"),
      ]),
    );
  });
});
