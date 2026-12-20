import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StatusStrip } from "./StatusStrip";
import { linkState } from "./testData";

// 042 FR-010, decision 1a: applied changes, deletes included, are listed
// afterwards, whatever else the strip has to say meanwhile.

describe("042 US2 - What changed beside a more urgent message", () => {
  it.each(["noFolder", "folderUnreachable", "problem", "moveWaiting"] as const)(
    "still opens the list while the strip says %s",
    async (status) => {
      const onShowChanges = vi.fn();
      render(
        <StatusStrip
          state={linkState({ status, hasSummary: true })}
          onSettle={vi.fn()}
          onReview={vi.fn()}
          onShowChanges={onShowChanges}
          onDismissChanges={vi.fn()}
          onChooseFolder={vi.fn()}
          onOpenLinkedCopies={vi.fn()}
        />,
      );
      expect(screen.getAllByRole("status")).toHaveLength(1);
      await userEvent.click(screen.getByRole("button", { name: "What changed" }));
      expect(onShowChanges).toHaveBeenCalledOnce();
    },
  );
});
