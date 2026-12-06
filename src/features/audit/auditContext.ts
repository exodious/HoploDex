// What a list page and the audit page ask of the shell's runs (036 research.md §1).

import { createContext, useContext } from "react";
import type { RecordKind } from "../mounts/types";
import type { AuditCandidate, AuditRun } from "./auditRun";

export interface Audit {
  /** The run held for a page, finished or not. */
  run: (kind: RecordKind) => AuditRun | null;
  /** A new run over the list's records, replacing any held; false when it has no active record. */
  start: (kind: RecordKind, candidates: readonly AuditCandidate[]) => boolean;
  /** Changes the held run; a run that is not there stays not there. */
  update: (kind: RecordKind, change: (run: AuditRun) => AuditRun) => void;
  /** Lets go of a run. */
  drop: (kind: RecordKind) => void;
  /** The summary's "Audit accessories": the Accessories page starts its run once
   * it has its list (036 research.md §8). */
  pendingStart: RecordKind | null;
  requestStart: (kind: RecordKind) => void;
  clearPendingStart: () => void;
}

const NONE: Audit = {
  run: () => null,
  start: () => false,
  update: () => {},
  drop: () => {},
  pendingStart: null,
  requestStart: () => {},
  clearPendingStart: () => {},
};

export const AuditContext = createContext<Audit>(NONE);

export function useAudit(): Audit {
  return useContext(AuditContext);
}
