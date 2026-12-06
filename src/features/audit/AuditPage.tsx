// The audit's page (036 FR-006 to FR-012, FR-016; 036 research.md §5): the
// record's own page for the step, under the audit bar, or the summary.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useToast } from "../../components";
import { placeFocus } from "../../components/placeFocus";
import { CommandFailure } from "../../services/tauriClient";
import { accessoryNameText } from "../mounts/recordNames";
import { recordKey } from "../mounts/recordKey";
import type { RecordKind, RecordRef } from "../mounts/types";
import { AccessoryRecordPage } from "../accessories/AccessoryRecordPage";
import { firearmName, useCollection } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { FirearmRecordPage } from "../firearms/FirearmRecordPage";
import { markedOneText } from "../browse/reviewWords";
import { markVerified, restoreVerified } from "../review/reviewService";
import type { VerifiedChange } from "../review/types";
import { useSessionScope } from "../session/sessionScope";
import { useAudit } from "./auditContext";
import { AuditBar } from "./AuditBar";
import { AuditStepContext, type AuditStep } from "./AuditStepContext";
import { AuditSummary } from "./AuditSummary";
import {
  canPrevious,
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
import { mountedNote, positionText } from "./auditWords";
import { useAuditKeys } from "./useAuditKeys";
import "./audit.css";

export function AuditPage({ kind }: { kind: RecordKind }) {
  const scope = useSessionScope();
  const notify = useToast();
  const audit = useAudit();
  const run = audit.run(kind);
  const { firearmsById, accessoriesById, refresh } = useCollection();
  const { back, navigate, open } = useNavigation();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [undos, setUndos] = useState(0);
  const page = useRef<HTMLDivElement>(null);

  const summaryOf = useCallback(
    (record: RecordRef) =>
      record.kind === "firearm" ? firearmsById.get(record.id) : accessoriesById.get(record.id),
    [firearmsById, accessoriesById],
  );
  const live = useCallback(
    (record: RecordRef) => summaryOf(record)?.status === "active",
    [summaryOf],
  );
  const nameOf = useCallback(
    (record: RecordRef): string => {
      const summary = summaryOf(record);
      if (!summary) return "the record";
      return "kindName" in summary
        ? accessoryNameText(summary.make, summary.model, summary.kindName)
        : firearmName(summary);
    },
    [summaryOf],
  );

  // A run that isn't there (it was let go) leaves for its list.
  useEffect(() => {
    if (!run) navigate({ page: kind === "firearm" ? "collection" : "accessories" });
  }, [run, kind, navigate]);

  // A step whose record was deleted shows the next one (036 spec.md Edge Cases).
  const shown = run ? (run.finished ? "summary" : recordKey(currentStep(run))) : null;
  const gone = run && !run.finished && !summaryOf(currentStep(run)) ? shown : null;
  const update = audit.update;
  useEffect(() => {
    if (!gone) return;
    setMessage(null);
    update(kind, (r) => (recordKey(currentStep(r)) === gone ? next(r, live) : r));
  }, [gone, update, kind, live]);

  // A new step starts at the top with focus on its page (036 FR-018). Not on
  // the first showing, so coming back from a record keeps the scroll it had.
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    window.scrollTo(0, 0);
    placeFocus(page.current);
  }, [shown, undos]);

  const step = useMemo<AuditStep>(
    () => ({
      undos,
      noteMarked: (record, changes) => {
        setMessage(null);
        update(kind, (r) => markedWith(r, record, changes));
      },
      noteUndone: (record, changes) => update(kind, (r) => unmark(r, record, changes)),
    }),
    [undos, update, kind],
  );

  const onNext = useCallback(() => {
    setMessage(null);
    update(kind, (r) => next(r, live));
  }, [update, kind, live]);
  const onPrevious = useCallback(() => {
    setMessage(null);
    update(kind, (r) => previous(r, live));
  }, [update, kind, live]);
  useAuditKeys(onPrevious, onNext, !!run && !run.finished && !busy);

  if (!run) return null;

  const close = () => back?.go();

  async function markAndNext(current: RecordRef) {
    setBusy(true);
    try {
      const out = await markVerified(scope, [current]);
      setMessage(null);
      update(kind, (r) => next(markedWith(r, current, out.changes), live));
      await refresh();
    } catch (e) {
      notify(
        e instanceof CommandFailure ? e.message : `${nameOf(current)} couldn't be marked verified.`,
        "error",
      );
    } finally {
      setBusy(false);
    }
  }

  async function undo(record: RecordRef, changes: VerifiedChange[]) {
    setBusy(true);
    try {
      await restoreVerified(scope, changes);
      update(kind, (r) => goTo(unmark(r, record, changes), record));
      setMessage("Undone.");
      setUndos((n) => n + 1);
      await refresh();
    } catch (e) {
      notify(e instanceof CommandFailure ? e.message : "The dates couldn't be put back.", "error");
    } finally {
      setBusy(false);
    }
  }

  function auditSkipped() {
    const candidates: AuditCandidate[] = skippedRecords(run!, live).map((record) => ({
      record,
      active: true,
      verifiedOn: summaryOf(record)?.verifiedOn ?? null,
    }));
    setMessage(null);
    audit.update(kind, () => startRun(kind, candidates)!);
  }

  if (run.finished) {
    return (
      <AuditStepContext.Provider value={step}>
        <div ref={page} tabIndex={-1} className="hd-audit__page">
          <AuditSummary
            run={run}
            skipped={skippedRecords(run, live).map((record) => ({ record, name: nameOf(record) }))}
            onOpenRecord={(record) =>
              open({
                page: record.kind,
                id: record.id,
                from: record.kind === "firearm" ? "collection" : "accessories",
              })
            }
            onAuditSkipped={auditSkipped}
            onAuditAccessories={() => {
              audit.requestStart("accessory");
              navigate({ page: "accessories" });
            }}
            onBack={close}
          />
        </div>
      </AuditStepContext.Provider>
    );
  }

  const current = currentStep(run);
  const summary = summaryOf(current);
  const mounted = summary ? summary.mountedCounts.firearms + summary.mountedCounts.accessories : 0;
  const undoable = run.undo && summaryOf(run.undo.record) ? run.undo : null;
  const result =
    message ??
    (undoable
      ? markedOneText(nameOf(undoable.record), Math.max(0, undoable.changes.length - 1))
      : null);

  return (
    <AuditStepContext.Provider value={step}>
      <div className="hd-audit">
        <AuditBar
          kind={kind}
          position={positionText(run)}
          place={run.position + 1}
          total={run.steps.length}
          canPrevious={canPrevious(run, live)}
          last={isLast(run, live)}
          markUnavailable={live(current) ? null : "A disposed record can't be marked verified"}
          busy={busy}
          result={result}
          note={mounted > 0 ? mountedNote(mounted) : null}
          onUndo={undoable ? () => void undo(undoable.record, undoable.changes) : null}
          onPrevious={onPrevious}
          onNext={onNext}
          onMark={() => void markAndNext(current)}
          onClose={close}
        />
        <div ref={page} tabIndex={-1} className="hd-audit__page">
          {kind === "firearm" ? (
            <FirearmRecordPage key={current.id} id={current.id} />
          ) : (
            <AccessoryRecordPage key={current.id} id={current.id} />
          )}
        </div>
        <p className="hd-sr-only" role="status" aria-live="polite">
          {`Step ${positionText(run)}: ${nameOf(current)}`}
        </p>
      </div>
    </AuditStepContext.Provider>
  );
}
