import { describe, expect, it } from "vitest";
import { expectWithinBudget } from "../../../e2e/support/budgets";
import type { RecordRef } from "../mounts/types";
import type { VerifiedChange } from "../review/types";
import {
  canPrevious,
  counts,
  currentStep,
  goTo,
  isLast,
  markedWith,
  next,
  previous,
  skippedRecords,
  startRun,
  unmark,
  type AuditCandidate,
} from "./auditRun";
import { mountedSummary } from "./auditWords";

const TODAY = "2026-12-06";
const f = (id: number): RecordRef => ({ kind: "firearm", id });
const a = (id: number): RecordRef => ({ kind: "accessory", id });
const candidate = (record: RecordRef, over: Partial<AuditCandidate> = {}): AuditCandidate => ({
  record,
  active: true,
  verifiedOn: null,
  ...over,
});
const allLive = () => true;
const change = (record: RecordRef, previousDay: string | null = null): VerifiedChange => ({
  record,
  previous: previousDay,
});

function run(candidates: AuditCandidate[]) {
  const started = startRun("firearm", candidates, TODAY);
  if (!started) throw new Error("no run");
  return started;
}

describe("startRun (036 US2-1, US2-2, US2-4, US2-5, FR-002, FR-003)", () => {
  it("keeps the active records in the list's order and leaves disposed ones out", () => {
    const started = run([candidate(f(3)), candidate(f(1), { active: false }), candidate(f(2))]);
    expect(started.steps).toEqual([f(3), f(2)]);
    expect(started.position).toBe(0);
    expect(started.finished).toBe(false);
  });

  it("passes over a record already verified today and starts at the first not passed", () => {
    const started = run([
      candidate(f(1), { verifiedOn: TODAY }),
      candidate(f(2), { verifiedOn: "2026-12-05" }),
      candidate(f(3)),
    ]);
    expect(currentStep(started)).toEqual(f(2));
    expect(counts(started)).toEqual({ verified: 0, alreadyVerified: 1 });
  });

  it("finishes at once when every step was verified today, and has no run without an active record", () => {
    const done = run([candidate(f(1), { verifiedOn: TODAY })]);
    expect(done.finished).toBe(true);
    expect(startRun("firearm", [], TODAY)).toBeNull();
    expect(startRun("firearm", [candidate(f(1), { active: false })], TODAY)).toBeNull();
  });
});

describe("moving (036 US1-3 to US1-5, FR-007, Edge Cases)", () => {
  it("Next skips the step, moves on, and finishes after the last", () => {
    let r = run([candidate(f(1)), candidate(f(2))]);
    expect(isLast(r, allLive)).toBe(false);
    r = next(r, allLive);
    expect(currentStep(r)).toEqual(f(2));
    expect(r.outcome.get("firearm:1")).toBe("skipped");
    expect(isLast(r, allLive)).toBe(true);
    r = next(r, allLive);
    expect(r.finished).toBe(true);
    expect(counts(r)).toEqual({ verified: 0, alreadyVerified: 0 });
    expect(skippedRecords(r, allLive)).toEqual([f(1), f(2)]);
  });

  it("Next keeps a mark, and Previous goes back and is unavailable on the first step", () => {
    let r = run([candidate(f(1)), candidate(f(2))]);
    expect(canPrevious(r, allLive)).toBe(false);
    r = markedWith(r, f(1), [change(f(1))], TODAY);
    r = next(r, allLive);
    expect(r.outcome.get("firearm:1")).toBe("marked");
    expect(canPrevious(r, allLive)).toBe(true);
    r = previous(r, allLive);
    expect(currentStep(r)).toEqual(f(1));
    expect(previous(r, allLive)).toBe(r);
  });

  it("passes over a step that is deleted or disposed since, in both directions", () => {
    const gone = (record: RecordRef) => record.id !== 2;
    let r = run([candidate(f(1)), candidate(f(2)), candidate(f(3))]);
    r = next(r, gone);
    expect(currentStep(r)).toEqual(f(3));
    r = previous(r, gone);
    expect(currentStep(r)).toEqual(f(1));
    expect(skippedRecords(next(next(r, gone), gone), gone)).toEqual([f(1), f(3)]);
  });
});

describe("marking with mounted records (036 US1-6, FR-009, FR-010, research.md §3)", () => {
  const candidates = [candidate(f(1)), candidate(a(10)), candidate(f(2))];

  it("marks the record and passes over those marked with it", () => {
    let r = run(candidates);
    r = markedWith(r, f(1), [change(f(1)), change(a(10), "2025-01-01")], TODAY);
    expect(r.outcome.get("firearm:1")).toBe("marked");
    expect(r.outcome.get("accessory:10")).toBe("passed");
    expect(mountedSummary(r)).toBe(
      "Verifying 1 of the firearms also verified the 1 accessory mounted on them.",
    );
    r = next(r, allLive);
    expect(currentStep(r)).toEqual(f(2));
    expect(counts(r)).toEqual({ verified: 1, alreadyVerified: 1 });
  });

  it("keeps a mounted record the user marked as marked", () => {
    let r = run(candidates);
    r = markedWith(r, a(10), [change(a(10))], TODAY);
    r = markedWith(r, f(1), [change(f(1)), change(a(10))], TODAY);
    expect(r.outcome.get("accessory:10")).toBe("marked");
  });

  it("Undo puts the record and those passed with it back, except those verified before the run", () => {
    let r = run([candidate(f(1)), candidate(a(10)), candidate(a(11), { verifiedOn: TODAY })]);
    r = markedWith(r, f(1), [change(f(1)), change(a(10)), change(a(11), TODAY)], TODAY);
    expect(r.undo?.record).toEqual(f(1));
    r = unmark(r, f(1), r.undo!.changes);
    expect(r.outcome.has("firearm:1")).toBe(false);
    expect(r.outcome.has("accessory:10")).toBe(false);
    expect(r.outcome.get("accessory:11")).toBe("passed");
    expect(mountedSummary(r)).toBeNull();
    expect(r.undo).toBeNull();
  });

  it("unmark does nothing to the counts for a record that wasn't marked", () => {
    const r = run(candidates);
    const same = unmark(r, f(1), [change(f(1)), change(a(10))]);
    expect(same.outcome).toEqual(r.outcome);
  });

  // 036 FR-010, FR-016: one record is one verification, however often it is pressed.
  it("a second mark counts once and Undo still puts back the first dates", () => {
    const first = [change(f(1), "2025-01-01"), change(a(10), "2025-02-02")];
    const again = [change(f(1), TODAY), change(a(10), TODAY)];
    let r = markedWith(run(candidates), f(1), first, TODAY);
    r = markedWith(r, f(1), again, TODAY);
    expect(counts(r)).toEqual({ verified: 1, alreadyVerified: 1 });
    expect(mountedSummary(r)).toBe(
      "Verifying 1 of the firearms also verified the 1 accessory mounted on them.",
    );
    expect(r.undo?.changes).toEqual(first);
    // The page's revert of the second mark leaves the record verified today.
    expect(unmark(r, f(1), again)).toBe(r);
    expect(counts(unmark(r, f(1), first))).toEqual({ verified: 0, alreadyVerified: 0 });
  });

  // 036 spec.md Edge Cases: a date changed between two marks is not written over.
  it("a second mark after the date changed puts that date back, and its revert unmarks", () => {
    let r = markedWith(run(candidates), f(1), [change(f(1), "2025-01-01")], "2026-12-05");
    // Past midnight, the date untouched: Undo still goes back to the first one.
    r = markedWith(r, f(1), [change(f(1), "2026-12-05")], TODAY);
    expect(r.undo).toMatchObject({ changes: [change(f(1), "2025-01-01")], verifiedOn: TODAY });
    const edited = [change(f(1), "2026-03-03")];
    r = markedWith(r, f(1), edited, TODAY);
    expect(r.undo?.changes).toEqual(edited);
    expect(counts(unmark(r, f(1), edited)).verified).toBe(0);
  });

  // 036 FR-009, FR-016: nested mounts, B on A and C on B.
  it("keeps a record passed while another mark covers it, and counts it once", () => {
    const [A, B, C, D] = [a(1), a(2), a(3), a(4)];
    let r = startRun(
      "accessory",
      [B, A, C, D].map((record) => candidate(record)),
      TODAY,
    )!;
    r = markedWith(r, B, [change(B), change(C)], TODAY);
    r = markedWith(r, A, [change(A), change(B, TODAY), change(C, TODAY)], TODAY);
    expect(mountedSummary(r)).toBe(
      "Verifying 2 of the accessories also verified the 2 accessories mounted on them.",
    );
    r = unmark(r, A, r.undo!.changes);
    expect(r.outcome.get("accessory:2")).toBe("marked");
    expect(r.outcome.get("accessory:3")).toBe("passed");
  });

  it("goTo shows a step again, even from the summary", () => {
    let r = run([candidate(f(1)), candidate(f(2))]);
    r = next(next(r, allLive), allLive);
    expect(r.finished).toBe(true);
    r = goTo(r, f(1));
    expect(r.finished).toBe(false);
    expect(currentStep(r)).toEqual(f(1));
  });
});

describe("the summary's lists (036 US5-1, US5-2)", () => {
  it("lists the skipped records, leaving out marked, passed, deleted and disposed ones", () => {
    let r = run([
      candidate(f(1)),
      candidate(f(2)),
      candidate(f(3)),
      candidate(f(4), { verifiedOn: TODAY }),
    ]);
    r = markedWith(r, f(1), [change(f(1))], TODAY);
    r = next(next(next(r, allLive), allLive), allLive);
    expect(r.finished).toBe(true);
    expect(skippedRecords(r, allLive)).toEqual([f(2), f(3)]);
    expect(skippedRecords(r, (record) => record.id !== 3)).toEqual([f(2)]);
  });
});

describe("a run over 10,000 steps is quick (036 SC-005, FR-019)", () => {
  it("starts and moves well under a second", async () => {
    const many = Array.from({ length: 10_000 }, (_, i) => candidate(f(i + 1)));
    await expectWithinBudget("036 SC-005: start and move through 10,000 steps", 250, () => {
      const t0 = performance.now();
      let r = run(many);
      for (let i = 0; i < 10; i += 1) r = next(r, allLive);
      r = previous(r, allLive);
      expect(currentStep(r)).toEqual(f(10));
      return performance.now() - t0;
    });
  });
});
