import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import type { RecordKind, RecordRef } from "../mounts/types";
import { AuditSummary } from "./AuditSummary";
import { markedWith, startRun, type AuditRun } from "./auditRun";

// 036 US5-1 to US5-5, FR-016: the end of a run.
const TODAY = "2026-12-06";

/** `marked` records verified, `skipped` left, `passed` verified today before it began. */
function finished(kind: RecordKind, marked: number, skipped: number, passed: number): AuditRun {
  const total = marked + skipped + passed;
  let run = startRun(
    kind,
    Array.from({ length: total }, (_, i) => ({
      record: { kind, id: i + 1 },
      active: true,
      verifiedOn: i >= marked + skipped ? TODAY : null,
    })),
    TODAY,
  )!;
  for (let id = 1; id <= marked; id += 1) {
    run = markedWith(run, { kind, id }, [{ record: { kind, id }, previous: null }], TODAY);
  }
  return { ...run, finished: true };
}

function renderSummary(run: AuditRun, skipped: { record: RecordRef; name: string }[] = []) {
  const handlers = {
    onOpenRecord: vi.fn(),
    onAuditSkipped: vi.fn(),
    onAuditAccessories: vi.fn(),
    onBack: vi.fn(),
  };
  render(<AuditSummary run={run} skipped={skipped} undo={null} busy={false} {...handlers} />);
  return handlers;
}

const names = (n: number) =>
  Array.from({ length: n }, (_, i) => ({
    record: { kind: "firearm" as const, id: 45 + i },
    name: `Skipped ${i + 1}`,
  }));

describe("the audit's summary", () => {
  it("says what was verified, skipped and already done", () => {
    renderSummary(finished("firearm", 44, 3, 2), names(3));
    expect(screen.getByRole("heading", { name: "Audit finished" })).toBeInTheDocument();
    expect(screen.getByRole("status").textContent).toBe(
      "44 verified · 3 skipped · 2 already verified today",
    );
    expect(screen.queryByText(/mounted on them/)).toBeNull();
  });

  it.each([
    [
      "firearm",
      "accessory",
      "Verifying 1 of the firearms also verified the 1 accessory mounted on them.",
    ],
    [
      "accessory",
      "accessory",
      "Verifying 1 of the accessories also verified the 1 accessory mounted on them.",
    ],
  ] as const)("notes what was verified with the %s records", (kind, mounted, words) => {
    const changes = [
      { record: { kind, id: 1 }, previous: null },
      { record: { kind: mounted, id: 90 }, previous: null },
    ];
    const run = markedWith(finished(kind, 0, 1, 0), { kind, id: 1 }, changes, TODAY);
    renderSummary(run);
    expect(screen.getByText(words)).toBeInTheDocument();
  });

  it("opens a skipped record and offers each way on", async () => {
    const user = userEvent.setup();
    const handlers = renderSummary(finished("firearm", 1, 2, 0), names(2));
    await user.click(screen.getByRole("button", { name: "Skipped 2" }));
    expect(handlers.onOpenRecord).toHaveBeenCalledWith({ kind: "firearm", id: 46 });
    await user.click(screen.getByRole("button", { name: "Audit the skipped" }));
    await user.click(screen.getByRole("button", { name: "Audit accessories" }));
    await user.click(screen.getByRole("button", { name: "Back to Collection" }));
    expect(handlers.onAuditSkipped).toHaveBeenCalledOnce();
    expect(handlers.onAuditAccessories).toHaveBeenCalledOnce();
    expect(handlers.onBack).toHaveBeenCalledOnce();
  });

  it("offers neither Audit accessories nor the skipped after a clean accessory run", () => {
    renderSummary(finished("accessory", 2, 0, 0));
    expect(screen.queryByRole("button", { name: "Audit accessories" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Audit the skipped" })).toBeNull();
    expect(screen.getByRole("button", { name: "Back to Accessories" })).toBeInTheDocument();
  });
});
