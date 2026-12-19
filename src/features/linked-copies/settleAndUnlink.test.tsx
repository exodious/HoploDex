import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ConflictRows } from "./ConflictRows";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { conflict, linkState } from "./testData";

describe("042 US3 - Settle a Conflict", () => {
  // 042 FR-008: with three or more copies, one record's rows can come from two.
  it("shows each value under the name of the copy that sent it", () => {
    render(
      <ConflictRows
        rows={[
          conflict({ key: "k1", from: "Study laptop", groupLabel: "Notes", theirs: "Carry gun" }),
          conflict({
            key: "k2",
            from: "Workshop PC",
            groupLabel: "Estimated value",
            theirs: "450",
          }),
        ]}
        chosen={{}}
        onChoose={vi.fn()}
        otherName={(row) => row.from}
      />,
    );
    for (const [value, copy] of [
      ["Carry gun", "Study laptop"],
      ["450", "Workshop PC"],
    ]) {
      const table = screen.getByRole("cell", { name: value }).closest("table")!;
      expect(within(table).getByRole("columnheader", { name: copy })).toBeInTheDocument();
    }
  });
});

describe("042 US6 - Unlinking", () => {
  // 042 FR-015: unlinking offers to send unsent changes first, each time.
  it("offers to send first again after an unticked box was cancelled", async () => {
    const onUnlink = vi.fn();
    render(
      <LinkedCopiesDialog
        open
        state={linkState()}
        onOpenChange={vi.fn()}
        onExchangeNow={vi.fn()}
        onChangeFolder={vi.fn()}
        onMakeCopy={vi.fn()}
        onRemove={vi.fn()}
        onGiveUp={vi.fn()}
        onUnlink={onUnlink}
        onCompare={vi.fn()}
      />,
    );
    const unlink = () => screen.getByRole("button", { name: "Unlink this copy…" });
    const send = () => screen.getByRole("checkbox", { name: /send my unsent changes first/i });
    await userEvent.click(unlink());
    await userEvent.click(send());
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await userEvent.click(unlink());
    expect(send()).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Unlink" }));
    expect(onUnlink).toHaveBeenCalledWith({ sendFirst: true });
  });
});
