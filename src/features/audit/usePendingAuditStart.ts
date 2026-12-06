// The start the summary's "Audit accessories" asks of the Accessories page
// (036 research.md §8).

import { useEffect } from "react";
import { useNavigation } from "../app/navigation";
import type { RecordKind } from "../mounts/types";
import { useAudit } from "./auditContext";
import type { AuditCandidate } from "./auditRun";

/** Opens the run the summary's "Audit accessories" asked for, as soon as the page
 * has its list: the unfinished one it holds, where it was left (036 FR-004), or a
 * new one from that list. A list with nothing to start from lets the request go. */
export function usePendingAuditStart(
  kind: RecordKind,
  candidates: readonly AuditCandidate[] | null,
) {
  const audit = useAudit();
  const { open } = useNavigation();
  const { pendingStart, clearPendingStart, start } = audit;
  const held = audit.run(kind);
  const resumable = held !== null && !held.finished;
  useEffect(() => {
    if (pendingStart !== kind || candidates === null) return;
    clearPendingStart();
    if (resumable || start(kind, candidates)) open({ page: "audit", kind });
  }, [pendingStart, kind, candidates, resumable, clearPendingStart, start, open]);
}
