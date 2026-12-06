// The start the summary's "Audit accessories" asks of the Accessories page
// (036 research.md §8).

import { useEffect } from "react";
import { useNavigation } from "../app/navigation";
import type { RecordKind } from "../mounts/types";
import { useAudit } from "./auditContext";
import type { AuditCandidate } from "./auditRun";

/** Starts the run the summary's "Audit accessories" asked for, from the list the
 * page holds as soon as it has one. An empty list lets the request go. */
export function usePendingAuditStart(
  kind: RecordKind,
  candidates: readonly AuditCandidate[] | null,
) {
  const audit = useAudit();
  const { open } = useNavigation();
  const { pendingStart, clearPendingStart, start } = audit;
  useEffect(() => {
    if (pendingStart !== kind || candidates === null) return;
    clearPendingStart();
    if (start(kind, candidates)) open({ page: "audit", kind });
  }, [pendingStart, kind, candidates, clearPendingStart, start, open]);
}
