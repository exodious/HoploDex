import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { linkState } from "./testData";

// 042 US4-2: removing a copy from Linked copies says first what removal can't
// take back (041 "What removal cannot take back").

describe("042 US4 - LinkedCopiesDialog", () => {
  it("lists what removal cannot take back before removing a copy", async () => {
    const onRemove = vi.fn();
    const none = vi.fn();
    render(
      <LinkedCopiesDialog
        open
        state={linkState()}
        onOpenChange={none}
        onExchangeNow={none}
        onChangeFolder={none}
        onMakeCopy={none}
        onRemove={onRemove}
        onGiveUp={none}
        onUnlink={none}
        onCompare={none}
      />,
    );

    await userEvent.click(screen.getByRole("button", { name: "Remove…" }));

    const question = screen.getByRole("alertdialog");
    expect(question).toHaveTextContent(/can't take back/i);
    expect(question).toHaveTextContent(/already read/i);
    expect(question).toHaveTextContent(/passphrase/i);
    expect(question).toHaveTextContent(
      "A copy that hasn't heard of the removal yet still sends to it.",
    );
    expect(onRemove).not.toHaveBeenCalled();
  });
});
