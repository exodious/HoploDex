// An audit run as plain data and the rules that change it (036 data-model.md;
// 036 research.md §2 to §4). No React and no IPC: the shell holds a run, the
// page applies what `mark_verified` returned, and every function here returns a
// new run, so a held run is never half changed.

import { todayIso } from "../../lib/dates";
import { recordKey } from "../mounts/recordKey";
import type { RecordKind, RecordRef } from "../mounts/types";
import type { VerifiedChange } from "../review/types";

/** What became of a step: marked by the user, skipped with Next, or passed over
 * because it was already verified today or was verified with another. */
export type Outcome = "marked" | "skipped" | "passed";

/** The last mark, for the bar's one Undo (036 FR-010). */
export interface AuditUndo {
  record: RecordRef;
  changes: VerifiedChange[];
}

export interface AuditRun {
  kind: RecordKind;
  /** The active records the list held when the run started, in its order (036 FR-002). */
  steps: RecordRef[];
  /** The steps already verified today when it started; passing them over is never undone. */
  passedAtStart: ReadonlySet<string>;
  outcome: ReadonlyMap<string, Outcome>;
  position: number;
  /** The summary is showing. */
  finished: boolean;
  undo: AuditUndo | null;
  /** Each marked record with every date its marks replaced, from the first one. */
  marks: ReadonlyMap<string, VerifiedChange[]>;
}

/** A row of the list a run starts from. */
export interface AuditCandidate {
  record: RecordRef;
  active: boolean;
  verifiedOn: string | null;
}

/** Whether a step's record still exists and is active, as the collection now says. */
export type IsLive = (record: RecordRef) => boolean;

/** 036 FR-002, FR-003: the active records of the list, in its order, those
 * verified today passed over, positioned at the first not passed; finished at
 * once when none is left. Null when the list holds no active record. */
export function startRun(
  kind: RecordKind,
  candidates: readonly AuditCandidate[],
  today: string = todayIso(),
): AuditRun | null {
  const active = candidates.filter((c) => c.active);
  if (active.length === 0) return null;
  const passed = new Set(
    active.filter((c) => c.verifiedOn === today).map((c) => recordKey(c.record)),
  );
  const steps = active.map((c) => c.record);
  const position = steps.findIndex((r) => !passed.has(recordKey(r)));
  return {
    kind,
    steps,
    passedAtStart: passed,
    outcome: new Map([...passed].map((key) => [key, "passed" as const])),
    position: Math.max(position, 0),
    finished: position < 0,
    undo: null,
    marks: new Map(),
  };
}

export function currentStep(run: AuditRun): RecordRef {
  return run.steps[run.position];
}

function usable(run: AuditRun, index: number, live: IsLive): boolean {
  const record = run.steps[index];
  return run.outcome.get(recordKey(record)) !== "passed" && live(record);
}

function find(run: AuditRun, from: number, step: 1 | -1, live: IsLive): number {
  for (let i = from; i >= 0 && i < run.steps.length; i += step) {
    if (usable(run, i, live)) return i;
  }
  return -1;
}

/** Whether Previous has a step to go to. */
export function canPrevious(run: AuditRun, live: IsLive): boolean {
  return find(run, run.position - 1, -1, live) >= 0;
}

/** Whether the step on screen is the last one Next can reach, so it reads Finish. */
export function isLast(run: AuditRun, live: IsLive): boolean {
  return find(run, run.position + 1, 1, live) < 0;
}

/** 036 FR-009: Next leaves the step unchanged unless it was already marked,
 * and shows the next step not passed over, or the summary. */
export function next(run: AuditRun, live: IsLive): AuditRun {
  const here = currentStep(run);
  const was = run.outcome.get(recordKey(here));
  const outcome =
    was === undefined ? new Map(run.outcome).set(recordKey(here), "skipped" as const) : run.outcome;
  const to = find(run, run.position + 1, 1, live);
  return to < 0 ? { ...run, outcome, finished: true } : { ...run, outcome, position: to };
}

/** 036 FR-007: the nearest earlier step not passed over; none, no move. */
export function previous(run: AuditRun, live: IsLive): AuditRun {
  const to = find(run, run.position - 1, -1, live);
  return to < 0 ? run : { ...run, position: to };
}

/** Shows a record's step again (after an Undo), leaving the summary if it was up. */
export function goTo(run: AuditRun, record: RecordRef): AuditRun {
  const key = recordKey(record);
  const at = run.steps.findIndex((r) => recordKey(r) === key);
  return at < 0 ? run : { ...run, position: at, finished: false };
}

/** 036 FR-009: what `mark_verified` returned for `record`. The record is
 * marked and every other record it marked, which is mounted below it, is passed
 * over unless the user marked it. A record marked again keeps the dates its
 * first mark replaced, so Undo still puts those back. */
export function markedWith(run: AuditRun, record: RecordRef, changes: VerifiedChange[]): AuditRun {
  const key = recordKey(record);
  const first = run.marks.get(key) ?? [];
  const had = new Set(first.map((c) => recordKey(c.record)));
  const kept = [...first, ...changes.filter((c) => !had.has(recordKey(c.record)))];
  const outcome = new Map(run.outcome).set(key, "marked");
  for (const change of kept) {
    const otherKey = recordKey(change.record);
    if (outcome.get(otherKey) !== "marked") outcome.set(otherKey, "passed");
  }
  const marks = new Map(run.marks).set(key, kept);
  return { ...run, outcome, marks, undo: { record, changes: kept } };
}

/** 036 FR-010, FR-015: a mark put back, by the bar's Undo or a record page's
 * revert. The record is not marked; each record marked with it is no longer
 * passed over, unless it was verified today before the run began. Reverting a
 * second mark only goes back to the first one's date, so the record stays marked. */
export function unmark(run: AuditRun, record: RecordRef, changes: VerifiedChange[]): AuditRun {
  const key = recordKey(record);
  const kept = run.marks.get(key);
  if (!kept) return { ...run, undo: null };
  const own = (list: VerifiedChange[]) => list.find((c) => recordKey(c.record) === key)?.previous;
  if (own(changes) !== own(kept)) return run;
  const outcome = new Map(run.outcome);
  outcome.delete(key);
  for (const change of kept) {
    const otherKey = recordKey(change.record);
    if (outcome.get(otherKey) === "passed" && !run.passedAtStart.has(otherKey)) {
      outcome.delete(otherKey);
    }
  }
  const marks = new Map(run.marks);
  marks.delete(key);
  return { ...run, outcome, marks, undo: null };
}

/** The summary's numbers of verified and passed steps (036 FR-016). */
export function counts(run: AuditRun): { verified: number; alreadyVerified: number } {
  let verified = 0;
  let alreadyVerified = 0;
  for (const record of run.steps) {
    const outcome = run.outcome.get(recordKey(record));
    if (outcome === "marked") verified += 1;
    else if (outcome === "passed") alreadyVerified += 1;
  }
  return { verified, alreadyVerified };
}

/** The records the summary lists as skipped, in the run's order; a deleted or
 * disposed one is left out. */
export function skippedRecords(run: AuditRun, live: IsLive): RecordRef[] {
  return run.steps.filter((record) => {
    const outcome = run.outcome.get(recordKey(record));
    return outcome !== "marked" && outcome !== "passed" && live(record);
  });
}
