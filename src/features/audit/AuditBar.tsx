// The audit bar over a step (036 FR-006, FR-010; 036 contracts/ui-audit.md §2):
// where the run is, Previous, Next, Mark verified & next and Close, and the last
// result with its Undo. Its height is told to the record page's pinned strip,
// which sits under it.

import { useLayoutEffect, useRef } from "react";
import { Button, Icon, ProgressBar } from "../../components";
import type { RecordKind } from "../mounts/types";
import { auditName } from "./auditWords";

export interface AuditBarProps {
  kind: RecordKind;
  position: string;
  /** 1-based place and the count, for the progress track. */
  place: number;
  total: number;
  canPrevious: boolean;
  last: boolean;
  /** Why Mark verified & next can't act, when it can't. */
  markUnavailable: string | null;
  busy: boolean;
  /** The last result, in a polite region ("Marked … verified.", "Undone."). */
  result: string | null;
  /** What marking this record will also mark. */
  note: string | null;
  onUndo: (() => void) | null;
  onPrevious: () => void;
  onNext: () => void;
  onMark: () => void;
  onClose: () => void;
}

export function AuditBar(props: AuditBarProps) {
  const bar = useRef<HTMLElement>(null);

  // The pinned strip of a long record page waits under this bar (036 research.md §5).
  useLayoutEffect(() => {
    const element = bar.current;
    if (!element) return;
    const root = document.documentElement;
    const tell = () =>
      root.style.setProperty("--hd-audit-offset", `${element.offsetHeight + 12}px`);
    tell();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(tell);
    observer?.observe(element);
    return () => {
      observer?.disconnect();
      root.style.removeProperty("--hd-audit-offset");
    };
  }, []);

  return (
    <section ref={bar} className="hd-audit-bar" aria-label="Audit">
      <div className="hd-audit-bar__row">
        <strong className="hd-audit-bar__name">{auditName(props.kind)}</strong>
        <span className="hd-num hd-audit-bar__position">{props.position}</span>
        <div className="hd-audit-bar__track">
          <ProgressBar
            value={{ processed: props.place, total: props.total }}
            label="Audit progress"
            caption=""
          />
        </div>
        <div className="hd-audit-bar__buttons">
          <Button
            size="sm"
            icon="chevronLeft"
            disabled={!props.canPrevious || props.busy}
            onClick={props.onPrevious}
          >
            Previous
          </Button>
          <Button size="sm" disabled={props.busy} onClick={props.onNext}>
            {props.last ? "Finish" : "Next"}
            <Icon name={props.last ? "check" : "chevronRight"} />
          </Button>
          <Button
            size="sm"
            variant="primary"
            icon="check"
            pending={props.busy}
            unavailable={props.markUnavailable ?? undefined}
            onClick={props.onMark}
          >
            Mark verified &amp; next
          </Button>
          <Button size="sm" variant="ghost" onClick={props.onClose}>
            Close
          </Button>
        </div>
      </div>
      <div className="hd-audit-bar__row hd-audit-bar__status">
        <p className="hd-audit-bar__result" role="status" aria-live="polite">
          {props.result}
        </p>
        {props.onUndo && (
          <Button size="sm" icon="revert" disabled={props.busy} onClick={props.onUndo}>
            Undo
          </Button>
        )}
        {props.note && <p className="hd-audit-bar__note">{props.note}</p>}
      </div>
    </section>
  );
}
