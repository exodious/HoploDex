import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen } from "@testing-library/react";
import type { BackupProgress } from "../databases/types";
import { ClosingScreen } from "./ClosingScreen";
import * as sessionService from "./sessionService";

vi.mock("./sessionService");

// Issue #414: the rebuild a close or lock makes after a delete says what it is
// doing and never looks hung. Written before the code: it assumes
// `sessionService.onRebuildProgress`, for `rebuild:progress`.

type Phase = "copying" | "checking" | "replacing";

let sendRebuild: (progress: { phase: Phase; processed: number; total: number }) => void = () => {};
let sendBackup: (progress: BackupProgress) => void = () => {};

const NOTE = "So deleted details can't be recovered. HoploDex finishes closing when this is done.";

function send(phase: Phase, processed = 0, total = 0) {
  act(() => sendRebuild({ phase, processed, total }));
  act(() => void vi.advanceTimersByTime(1000));
}

function bar() {
  return screen.getByRole("progressbar", { name: "Rebuild progress" });
}

describe("ClosingScreen while the file is rebuilt (#414)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.mocked(sessionService.onBackupProgress)
      .mockReset()
      .mockImplementation((handler) => {
        sendBackup = handler;
        return () => {};
      });
    vi.mocked(sessionService.onRebuildProgress)
      .mockReset()
      .mockImplementation((handler) => {
        sendRebuild = handler;
        return () => {};
      });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows how much of the file is rewritten, with nothing to press", () => {
    render(<ClosingScreen name="Main collection" />);

    send("copying", 848_000_000, 1_280_000_000);

    expect(screen.getByText("Rewriting the file without deleted items…")).toBeInTheDocument();
    expect(screen.getByText(NOTE)).toBeInTheDocument();
    expect(bar()).toHaveAttribute("aria-valuenow", "848000000");
    expect(bar()).toHaveAttribute("aria-valuemax", "1280000000");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each([
    ["checking", "Checking the new copy…"],
    ["replacing", "Replacing the database…"],
  ] as const)("keeps a moving bar while %s", (phase, line) => {
    render(<ClosingScreen name="Main collection" />);

    send(phase);

    expect(screen.getByText(line)).toBeInTheDocument();
    expect(bar()).not.toHaveAttribute("aria-valuenow");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows the backup, with its Skip, between checking and replacing", () => {
    render(<ClosingScreen name="Main collection" />);
    send("checking");

    act(() => sendBackup({ processed: 1, total: 2, showNow: true }));

    expect(screen.getByRole("button", { name: "Skip this backup" })).toBeInTheDocument();
    expect(screen.queryByText("Checking the new copy…")).not.toBeInTheDocument();

    send("replacing");

    expect(screen.getByText("Replacing the database…")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
