import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { linkState } from "./testData";

// 042 FR-027: a folder holding more files than one read looks at, and refused
// files past the ones listed.

function renderDialog(state = linkState()) {
  const none = vi.fn();
  render(
    <LinkedCopiesDialog
      open
      state={state}
      onOpenChange={none}
      onExchangeNow={none}
      onChangeFolder={none}
      onMakeCopy={none}
      onRemove={none}
      onGiveUp={none}
      onUnlink={none}
      onCompare={none}
    />,
  );
}

describe("042 FR-027 - LinkedCopiesDialog", () => {
  it("says there are too many files in the exchange folder", () => {
    renderDialog(linkState({ problems: [{ kind: "tooMany" }] }));
    expect(screen.getByText(/too many files in the exchange folder/i)).toBeInTheDocument();
  });

  it("counts the refused files it doesn't list", () => {
    renderDialog(
      linkState({
        refused: [{ file: "x-1.hoplodex-changes", reason: "damaged" }],
        refusedMore: 41,
      }),
    );
    expect(screen.getByText("And 41 more.")).toBeInTheDocument();
  });

  it("lists no count when every refused file is shown", () => {
    renderDialog(linkState({ refused: [{ file: "x-1.hoplodex-changes", reason: "damaged" }] }));
    expect(screen.queryByText(/and \d+ more/i)).toBeNull();
  });
});
