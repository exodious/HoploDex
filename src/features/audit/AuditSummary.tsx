// The end of a run (036 FR-016; 036 contracts/ui-audit.md §3): what was
// verified, what was skipped and what was already done, with the way on.

import { Button } from "../../components";
import type { RecordRef } from "../mounts/types";
import type { AuditUndoAction } from "./AuditBar";
import { counts, type AuditRun } from "./auditRun";
import { listName, mountedSummary } from "./auditWords";

export interface AuditSummaryProps {
  run: AuditRun;
  /** The skipped records, with their names, in the run's order. */
  skipped: { record: RecordRef; name: string }[];
  /** The last mark and its Undo, as the bar offers it (036 FR-010). */
  undo: (AuditUndoAction & { result: string }) | null;
  busy: boolean;
  onOpenRecord: (record: RecordRef) => void;
  onAuditSkipped: () => void;
  onAuditAccessories: () => void;
  onBack: () => void;
}

export function AuditSummary({
  run,
  skipped,
  undo,
  busy,
  onOpenRecord,
  onAuditSkipped,
  onAuditAccessories,
  onBack,
}: AuditSummaryProps) {
  const { verified, alreadyVerified } = counts(run);
  const mounted = mountedSummary(run);
  return (
    <section className="hd-audit-summary" aria-labelledby="audit-finished">
      <h1 className="hd-page-title" id="audit-finished">
        Audit finished
      </h1>
      <p className="hd-audit-summary__line" role="status">
        <strong className="hd-num">{verified}</strong> verified ·{" "}
        <strong className="hd-num">{skipped.length}</strong> skipped ·{" "}
        <strong className="hd-num">{alreadyVerified}</strong> already verified today
      </p>
      {mounted && <p className="hd-page-sub">{mounted}</p>}
      {undo && (
        <p className="hd-page-sub">
          {undo.result}{" "}
          <Button
            size="sm"
            icon="revert"
            disabled={busy}
            aria-label={`Undo, ${undo.name}`}
            onClick={undo.onUndo}
          >
            Undo
          </Button>
        </p>
      )}
      {skipped.length > 0 && (
        <>
          <h2 className="hd-panel__title">Skipped</h2>
          <ul className="hd-audit-summary__skipped">
            {skipped.map(({ record, name }) => (
              <li key={`${record.kind}:${record.id}`}>
                <button type="button" className="hd-link" onClick={() => onOpenRecord(record)}>
                  {name}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      <div className="hd-audit-summary__actions">
        {skipped.length > 0 && (
          <Button variant="primary" onClick={onAuditSkipped}>
            Audit the skipped
          </Button>
        )}
        {run.kind === "firearm" && (
          <Button variant="secondary" onClick={onAuditAccessories}>
            Audit accessories
          </Button>
        )}
        <Button variant="ghost" onClick={onBack}>
          Back to {listName(run.kind)}
        </Button>
      </div>
    </section>
  );
}
