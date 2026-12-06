// The shell's audit runs, one for each list page, held until the database
// closes or locks, as the slideshow's session is (036 FR-004; 036 research.md
// §1). The shell mounts afresh for each open database, so what is held here
// goes with it.

import { useCallback, useMemo, useState, type ReactNode } from "react";
import type { RecordKind } from "../mounts/types";
import { AuditContext, type Audit } from "./auditContext";
import { startRun, type AuditCandidate, type AuditRun } from "./auditRun";

interface Runs {
  firearm: AuditRun | null;
  accessory: AuditRun | null;
}

export function AuditProvider({ children }: { children: ReactNode }) {
  const [runs, setRuns] = useState<Runs>({ firearm: null, accessory: null });
  const [pendingStart, setPendingStart] = useState<RecordKind | null>(null);

  const start = useCallback((kind: RecordKind, candidates: readonly AuditCandidate[]) => {
    const run = startRun(kind, candidates);
    setRuns((held) => ({ ...held, [kind]: run }));
    return run !== null;
  }, []);
  const update = useCallback((kind: RecordKind, change: (run: AuditRun) => AuditRun) => {
    setRuns((held) => (held[kind] ? { ...held, [kind]: change(held[kind]) } : held));
  }, []);
  const drop = useCallback((kind: RecordKind) => {
    setRuns((held) => (held[kind] ? { ...held, [kind]: null } : held));
  }, []);
  const requestStart = useCallback((kind: RecordKind) => setPendingStart(kind), []);
  const clearPendingStart = useCallback(() => setPendingStart(null), []);

  const value = useMemo<Audit>(
    () => ({
      run: (kind) => runs[kind],
      start,
      update,
      drop,
      pendingStart,
      requestStart,
      clearPendingStart,
    }),
    [runs, start, update, drop, pendingStart, requestStart, clearPendingStart],
  );
  return <AuditContext.Provider value={value}>{children}</AuditContext.Provider>;
}
