// The Audit button of a list page's toolbar (036 FR-001 to FR-004;
// 036 contracts/ui-audit.md §1) and the start the summary asks of the
// Accessories page (036 research.md §8).

import { Button } from "../../components";
import { useNavigation } from "../app/navigation";
import type { RecordKind } from "../mounts/types";
import { useAudit } from "./auditContext";
import type { AuditCandidate } from "./auditRun";

export interface AuditButtonProps {
  kind: RecordKind;
  /** The list's records in its order, once it is fetched; null while it is. */
  candidates: readonly AuditCandidate[] | null;
}

export function AuditButton({ kind, candidates }: AuditButtonProps) {
  const audit = useAudit();
  const { open } = useNavigation();
  const held = audit.run(kind);
  const resumable = held !== null && !held.finished;
  const none = candidates !== null && !candidates.some((c) => c.active);
  const unavailable = none ? "No active records to audit" : undefined;

  function startOver() {
    if (candidates && audit.start(kind, candidates)) open({ page: "audit", kind });
  }

  if (resumable) {
    return (
      <>
        <Button size="sm" icon="check" onClick={() => open({ page: "audit", kind })}>
          Resume audit
        </Button>
        <Button size="sm" variant="ghost" unavailable={unavailable} onClick={startOver}>
          Start over
        </Button>
      </>
    );
  }
  return (
    <Button size="sm" icon="check" unavailable={unavailable} onClick={startOver}>
      Audit
    </Button>
  );
}
