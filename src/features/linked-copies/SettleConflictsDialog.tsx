import { useId, useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog } from "../../components";
import { choosing, kept } from "./choosing";
import { ConflictRows } from "./ConflictRows";
import { SummaryGroups } from "./SummaryGroups";
import type { ChangesSummary, Choice, Conflict } from "./types";
import "./linked-copies.css";

interface Props {
  open: boolean;
  conflicts: Conflict[];
  /** What applies along with them, needing no choice (042 FR-009). */
  others?: ChangesSummary;
  /** The choices came back: nothing was applied, and these are the rows now. */
  refusedAgain?: boolean;
  /** Something arrived, which is why they came back. */
  arrived?: boolean;
  onApply: (choices: Record<string, Choice>) => void | Promise<unknown>;
  onOpenChange: (open: boolean) => void;
}

function counted(conflicts: Conflict[]) {
  const n = conflicts.length;
  const many = n === 1 ? "change from another copy" : "changes from other copies";
  if (conflicts.some((row) => row.refusal))
    return `${n} ${many} ${n === 1 ? "needs" : "need"} a choice.`;
  return `${n} ${many} ${n === 1 ? "conflicts" : "conflict"} with changes made here.`;
}

function why(conflicts: Conflict[]) {
  const one = conflicts.length === 1;
  const each = one
    ? "Nothing is applied until you choose."
    : "Choose for each; nothing is applied until every row has a choice.";
  if (conflicts.some((row) => row.refusal))
    return `${one ? "This change can't be saved as it is." : "Some of these changes can't be saved as they are."} ${each}`;
  const senders = new Set(conflicts.map((row) => row.from));
  const where = senders.size === 1 ? `“${[...senders][0]}”` : "other copies";
  return `${one ? "This was" : "These were"} changed on this copy and on ${where} before either saw the other. ${each}`;
}

/** The count of what applies along with the choices, and the list on request. */
function Others({ others }: { others: ChangesSummary }) {
  const [open, setOpen] = useState(false);
  const list = useId();
  const n = others.new.length + others.changed.length + others.deleted.length;
  if (n === 0) return null;
  const it = n === 1 ? "it" : "them";
  return (
    <>
      <p>
        {n === 1
          ? "1 other change from other copies applies with these."
          : `${n} other changes from other copies apply with these.`}{" "}
        <button
          type="button"
          className="hd-link-button"
          aria-expanded={open}
          aria-controls={list}
          onClick={() => setOpen(!open)}
        >
          {open ? `Hide ${it}` : `Show ${it}`}
        </button>
      </p>
      <div id={list}>{open && <SummaryGroups summary={others} />}</div>
    </>
  );
}

/** One choice per row, none made for the person; nothing applies until every
 * row has one (042 FR-005, FR-008, FR-009). */
export function SettleConflictsDialog({
  open,
  conflicts,
  others,
  refusedAgain = false,
  arrived = false,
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
      description={counted(conflicts)}
      size="lg"
      bare
      dismissible={!pending}
    >
      {/* Mounted only while open, so every opening starts with no choice made. */}
      <SettleForm
        conflicts={conflicts}
        others={others}
        refusedAgain={refusedAgain}
        arrived={arrived}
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
  others,
  refusedAgain,
  arrived,
  onApply,
  onCancel,
  pending,
  setPending,
}: Pick<Props, "conflicts" | "others" | "onApply"> & {
  refusedAgain: boolean;
  arrived: boolean;
  onCancel: () => void;
  pending: boolean;
  setPending: (pending: boolean) => void;
}) {
  const [chosen, setChosen] = useState<Record<string, Choice>>({});
  const [error, setError] = useState<string | null>(null);
  const [listed, setListed] = useState(conflicts);
  const [refusedNow, setRefusedNow] = useState(false);
  if (listed !== conflicts) {
    setListed(conflicts);
    setChosen(kept(chosen, listed, conflicts));
    setRefusedNow(
      conflicts.some((row) => row.refusal && !listed.some((r) => r.key === row.key && r.refusal)),
    );
  }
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
        {refusedAgain && !error && refusedNow && (
          <p className="hd-banner hd-banner--error" role="alert">
            The save rules refused some changes again, and nothing was applied. Choose again for the
            rows below.
          </p>
        )}
        {refusedAgain && !error && arrived && (
          <p className="hd-banner hd-banner--error" role="alert">
            More changes arrived, and nothing was applied. Check the list, then apply again.
          </p>
        )}
        {error && (
          <p className="hd-banner hd-banner--error" role="alert">
            {error}
          </p>
        )}
        <p className="hd-link-box">{why(conflicts)}</p>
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
        {others && <Others others={others} />}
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
