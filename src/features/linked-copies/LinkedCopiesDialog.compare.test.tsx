import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { linkState } from "./testData";
import type { LinkState } from "./types";

// 042 US7, Clarification 7: Compare with another copy… is offered on each
// problem row, or in the dialog's footer when no row offers it.

function renderProblems(problems: LinkState["problems"]) {
  const onCompare = vi.fn();
  render(
    <LinkedCopiesDialog
      open
      state={linkState({ problems })}
      onOpenChange={vi.fn()}
      onExchangeNow={vi.fn()}
      onChangeFolder={vi.fn()}
      onMakeCopy={vi.fn()}
      onRemove={vi.fn()}
      onGiveUp={vi.fn()}
      onUnlink={vi.fn()}
      onCompare={onCompare}
    />,
  );
  return onCompare;
}

const offer = () => screen.getByRole("button", { name: "Compare with another copy…" });

describe("042 US7 - LinkedCopiesDialog problems", () => {
  it.each(["numbering", "tampering"] as const)("offers it on a %s row", async (kind) => {
    const onCompare = renderProblems([{ kind, copy: "Study laptop", copyId: "c2" }]);
    await userEvent.click(offer());
    expect(onCompare).toHaveBeenCalledWith("c2");
  });

  it("offers it in the footer when no problem row does", async () => {
    const onCompare = renderProblems([{ kind: "leftOut" }]);
    await userEvent.click(offer());
    expect(onCompare).toHaveBeenCalledWith("");
  });

  it("offers it nowhere when the only problem is too many files", () => {
    renderProblems([{ kind: "tooMany" }]);
    expect(screen.queryByRole("button", { name: "Compare with another copy…" })).toBeNull();
  });
});

describe("042 US7 - CompareOtherCopyDialog with no copy chosen", () => {
  it("does not claim that the copies no longer match", () => {
    render(
      <CompareOtherCopyDialog
        open
        onChooseFile={vi.fn()}
        onCompare={vi.fn()}
        onApply={vi.fn()}
        onMakeLinkedCopy={vi.fn()}
        onDiscard={vi.fn()}
        onOpenChange={vi.fn()}
      />,
    );
    const step = screen.getByTestId("step-text");
    expect(step).not.toHaveTextContent("no longer match");
    expect(step).toHaveTextContent("Nothing is deleted from this copy.");
  });
});
