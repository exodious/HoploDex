import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog } from "../../components";
import { choosing } from "./choosing";
import { ConflictRows } from "./ConflictRows";
import type { Choice, Conflict } from "./types";
import "./linked-copies.css";

interface Props {
  open: boolean;
  conflicts: Conflict[];
  /** The choices came back: nothing was applied, and these are the rows now. */
  refusedAgain?: boolean;
  onApply: (choices: Record<string, Choice>) => void | Promise<unknown>;
  onOpenChange: (open: boolean) => void;
}

/** One choice per row, none made for the person; nothing applies until every
 * row has one (042 FR-005, FR-008, FR-009). */
export function SettleConflictsDialog({
  open,
  conflicts,
  refusedAgain = false,
  onApply,
  onOpenChange,
}: Props) {
  // Held here so that nothing dismisses the dialog while the choices are applied.
  const [pending, setPending] = useState(false);
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Settle conflicts"
      description="Nothing from other copies is applied until every row has a choice. Your own changes keep being sent."
      size="lg"
      bare
      dismissible={!pending}
    >
      {/* Mounted only while open, so every opening starts with no choice made. */}
      <SettleForm
        conflicts={conflicts}
        refusedAgain={refusedAgain}
        onApply={onApply}
        onCancel={() => onOpenChange(false)}
        pending={pending}
        setPending={setPending}
      />
    </Dialog>
  );
}

function SettleForm({
  conflicts,
  refusedAgain,
  onApply,
  onCancel,
  pending,
  setPending,
}: Pick<Props, "conflicts" | "onApply"> & {
  refusedAgain: boolean;
  onCancel: () => void;
  pending: boolean;
  setPending: (pending: boolean) => void;
}) {
  const [chosen, setChosen] = useState<Record<string, Choice>>({});
  const [error, setError] = useState<string | null>(null);
  const complete = conflicts.length > 0 && conflicts.every((row) => chosen[row.key]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    event.stopPropagation();
    if (!complete || pending) return;
    setPending(true);
    setError(null);
    try {
      await onApply(chosen);
    } catch (e) {
      setError(e instanceof Error ? e.message : "The choices couldn't be applied.");
    } finally {
      setPending(false);
    }
  }

  const all = (to: Choice) => setChosen((now) => ({ ...now, ...choosing(to, conflicts) }));

  return (
    <form className="hd-dialog__form" onSubmit={(e) => void submit(e)} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {refusedAgain && !error && (
          <p className="hd-banner hd-banner--error" role="alert">
            {conflicts.some((row) => row.refusal)
              ? "The save rules refused some changes again"
              : "The conflicts changed since they were listed"}
            , and nothing was applied. Choose again for the rows below.
          </p>
        )}
        {error && (
          <p className="hd-banner hd-banner--error" role="alert">
            {error}
          </p>
        )}
        <div className="hd-link-bulk">
          <Button onClick={() => all("mine")}>Keep everything mine</Button>
          <Button onClick={() => all("theirs")}>Take everything theirs</Button>
        </div>
        <ConflictRows
          rows={conflicts}
          chosen={chosen}
          onChoose={(changes) => setChosen((now) => ({ ...now, ...changes }))}
          otherName={(row) => row.from}
          shortcuts
        />
      </div>
      <footer className="hd-dialog__footer">
        <Button disabled={pending} onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" disabled={!complete} pending={pending}>
          Apply choices
        </Button>
      </footer>
    </form>
  );
}
