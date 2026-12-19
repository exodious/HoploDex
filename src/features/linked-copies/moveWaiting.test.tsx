import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { StatusStrip } from "./StatusStrip";
import { linkState } from "./testData";

// 042 US5-3: it's the other copies that accept a moved copy, never the person
// reading this one.

describe("042 US5 - Move a Copy to Another Computer", () => {
  it("says on the strip that the other copies have yet to accept this one", () => {
    render(
      <StatusStrip
        state={linkState({ status: "moveWaiting" })}
        onSettle={vi.fn()}
        onReview={vi.fn()}
        onShowChanges={vi.fn()}
        onDismissChanges={vi.fn()}
        onChooseFolder={vi.fn()}
        onOpenLinkedCopies={vi.fn()}
      />,
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      "Waiting for the other copies to accept this one.",
    );
  });

  it("says in the dialog which copy it waits for, without asking the person to accept it", () => {
    render(
      <LinkedCopiesDialog
        open
        state={linkState({
          held: [{ copyId: "c2", copyName: "Study laptop", number: 4, reason: "key" }],
        })}
        onOpenChange={vi.fn()}
        onExchangeNow={vi.fn()}
        onChangeFolder={vi.fn()}
        onMakeCopy={vi.fn()}
        onRemove={vi.fn()}
        onGiveUp={vi.fn()}
        onUnlink={vi.fn()}
        onCompare={vi.fn()}
      />,
    );
    const line = screen.getByText(/Changes from Study laptop/);
    expect(line).toHaveTextContent(/waiting for that copy/i);
    expect(line).not.toHaveTextContent(/accept/i);
  });
});
