import { Button, Dialog } from "../../components";
import type { ChangesSummary, SummaryLine } from "./types";
import "./linked-copies.css";

interface Props {
  open: boolean;
  summary: ChangesSummary;
  onDismiss: () => void;
  onOpenChange: (open: boolean) => void;
}

function Group({ title, lines }: { title: string; lines: SummaryLine[] }) {
  if (lines.length === 0) return null;
  return (
    <section>
      <h3>{`${title} (${lines.length})`}</h3>
      <ul className="hd-link-list">
        {lines.map((line, index) => (
          <li key={index}>
            <span>{line.label}</span>
            {line.groups.length > 0 && (
              <span className="hd-link-summary__groups">{line.groups.join(", ")}</span>
            )}
            <span className="hd-link-summary__from">{`from ${line.from}`}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** What other copies changed, once applied (042 FR-010). It lives in memory
 * only; every name in it is another copy's text. */
export function ChangesSummaryDialog({ open, summary, onDismiss, onOpenChange }: Props) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="What changed"
      description="This list is kept only until you close this or lock the collection."
      size="md"
      footer={<Button onClick={onDismiss}>Dismiss</Button>}
    >
      <div className="hd-link-summary hd-form-section">
        <Group title="New" lines={summary.new} />
        <Group title="Changed" lines={summary.changed} />
        <Group title="Deleted" lines={summary.deleted} />
      </div>
    </Dialog>
  );
}
