import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { conflict } from "./testData";

// 042 FR-022 to FR-026: a comparison consumes the chosen file, so going back
// from the differences means choosing the file again.

describe("042 US7 - CompareOtherCopyDialog Back", () => {
  it("asks for a fresh file after Back, since the first was used up", async () => {
    const onCompare = vi.fn().mockResolvedValue([conflict({ key: "a", label: "Glock 19" })]);
    render(
      <CompareOtherCopyDialog
        open
        otherName="Study laptop"
        onChooseFile={vi.fn().mockResolvedValue({ token: "t1", label: "Collection.hoplodex" })}
        onCompare={onCompare}
        onApply={vi.fn().mockResolvedValue(1)}
        onMakeLinkedCopy={vi.fn()}
        onDiscard={vi.fn().mockResolvedValue(undefined)}
        onOpenChange={vi.fn()}
      />,
    );
    const next = () => userEvent.click(screen.getByRole("button", { name: "Next" }));
    await next();
    await userEvent.click(screen.getByRole("button", { name: "Choose file…" }));
    await screen.findByText(/Collection\.hoplodex/);
    await next();
    await screen.findByRole("heading", { name: /1 difference/ });

    await userEvent.click(screen.getByRole("button", { name: "Back" }));

    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    expect(screen.queryByText(/Collection\.hoplodex/)).not.toBeInTheDocument();
    expect(onCompare).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["LINK_COPY_UNREADABLE", false],
    ["VALIDATION_ERROR", false],
    ["DATABASE_BUSY", true],
  ])("after %s, keeps the chosen file: %s", async (code, keeps) => {
    render(
      <CompareOtherCopyDialog
        open
        onChooseFile={vi.fn().mockResolvedValue({ token: "t1", label: "Collection.hoplodex" })}
        onCompare={vi.fn().mockRejectedValue(new CommandFailure({ code, message: "Failed." }))}
        onApply={vi.fn()}
        onMakeLinkedCopy={vi.fn()}
        onDiscard={vi.fn()}
        onOpenChange={vi.fn()}
      />,
    );
    const next = () => userEvent.click(screen.getByRole("button", { name: "Next" }));
    await next();
    await userEvent.click(screen.getByRole("button", { name: "Choose file…" }));
    await screen.findByText(/Collection\.hoplodex/);
    await next();
    await screen.findByText("Failed.");

    expect(screen.queryByText(/Collection\.hoplodex/) !== null).toBe(keeps);
    expect(screen.getByRole("button", { name: "Next" }).hasAttribute("disabled")).toBe(!keeps);
  });
});
