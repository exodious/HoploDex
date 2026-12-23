import { Button, Dialog } from "../../components";
import { SummaryGroups } from "./SummaryGroups";
import type { ChangesSummary } from "./types";

interface Props {
  open: boolean;
  summary: ChangesSummary;
  onDismiss: () => void;
  onOpenChange: (open: boolean) => void;
}

const time = (iso = "") => {
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? iso
    : date.toLocaleTimeString(undefined, { timeStyle: "short" });
};

/** What other copies changed, once applied (042 FR-010). It lives in memory
 * only. */
export function ChangesSummaryDialog({ open, summary, onDismiss, onOpenChange }: Props) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="What changed"
      description={`Applied from other copies at ${time(summary.at)}. Kept until you dismiss it or lock.`}
      size="md"
      footer={
        <>
          <Button onClick={onDismiss}>Dismiss</Button>
          <Button variant="primary" onClick={() => onOpenChange(false)}>
            Close
          </Button>
        </>
      }
    >
      <SummaryGroups summary={summary} />
    </Dialog>
  );
}
