import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, within } from "@testing-library/react";
import * as databasesService from "./databasesService";
import { UpgradeProgressDialog } from "./UpgradeDialogs";
import type { UpgradeProgress } from "./types";

vi.mock("./databasesService");

// Issue #414: the rewrite that switches an older database as it upgrades has
// real progress and can't be stopped. Written before the code: it assumes the
// `rewriting` phase of `upgrade:progress`.

let sendProgress: (progress: UpgradeProgress) => void = () => {};

describe("UpgradeProgressDialog while the file is rewritten (#414)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.mocked(databasesService.onUpgradeProgress)
      .mockReset()
      .mockImplementation((handler) => {
        sendProgress = handler;
        return () => {};
      });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("says what it is doing, shows how far it is, and has no Cancel", () => {
    render(<UpgradeProgressDialog name="Main collection" onCancel={vi.fn()} />);

    act(() =>
      sendProgress({
        phase: "rewriting",
        processed: 47,
        total: 100,
        showNow: false,
      } as UpgradeProgress),
    );
    act(() => void vi.advanceTimersByTime(1000));

    const dialog = screen.getByRole("dialog", { name: "Upgrading “Main collection”" });
    expect(
      within(dialog).getByText(
        "Rewriting “Main collection” so that deleting is fast. This can't be stopped once it has started.",
      ),
    ).toBeInTheDocument();
    const bar = within(dialog).getByRole("progressbar", { name: "Rewrite progress" });
    expect(bar).toHaveAttribute("aria-valuenow", "47");
    expect(bar).toHaveAttribute("aria-valuemax", "100");
    expect(within(dialog).queryByRole("button")).not.toBeInTheDocument();
  });
});
