import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { ConflictRows } from "./ConflictRows";
import type { Choice, Conflict, Picked } from "./types";
import "./linked-copies.css";

// Compare with another copy, one short step at a time (042 FR-022 to FR-026):
// a line or two of words and one main action on each, never a wall of text.

const STEPS = ["What happened", "Choose the file", "Passphrase", "Choose", "Next copy"] as const;

interface Props {
  open: boolean;
  /** The copy that does not match, named as it names itself; none when the
   * comparison wasn't opened from that copy's problem. */
  otherName?: string;
  onChooseFile: () => Promise<Picked | null>;
  /** Opens the file the token names; the passphrase is asked in the app's own window. */
  onCompare: (token: string) => Promise<Conflict[]>;
  onApply: (choices: Record<string, Choice>) => Promise<number>;
  onMakeLinkedCopy: () => void;
  /** Drops the comparison: the backend securely deletes its scratch copy. */
  onDiscard: () => void | Promise<unknown>;
  onOpenChange: (open: boolean) => void;
}

export function CompareOtherCopyDialog(props: Props) {
  // Held here so that nothing dismisses the dialog while the choices are applied.
  const [pending, setPending] = useState(false);
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => (open ? props.onOpenChange(true) : close(props))}
      title="Compare with another copy"
      size="lg"
      tall
      bare
      dismissible={!pending}
    >
      {/* Mounted only while open, so every opening starts at step 1. */}
      <Steps {...props} pending={pending} setPending={setPending} />
    </Dialog>
  );
}

function close({ onDiscard, onOpenChange }: Pick<Props, "onDiscard" | "onOpenChange">) {
  void onDiscard();
  onOpenChange(false);
}

function Steps(props: Props & { pending: boolean; setPending: (pending: boolean) => void }) {
  const { otherName, onChooseFile, onCompare, onApply, onMakeLinkedCopy, onDiscard } = props;
  const { pending, setPending } = props;
  const [step, setStep] = useState(0);
  const [file, setFile] = useState<Picked | null>(null);
  const [rows, setRows] = useState<Conflict[]>([]);
  const [chosen, setChosen] = useState<Record<string, Choice>>({});
  const [applied, setApplied] = useState(0);
  const [problem, setProblem] = useState<string | null>(null);
  const complete = rows.length > 0 && rows.every((row) => chosen[row.key]);

  async function chooseFile() {
    setProblem(null);
    try {
      const picked = await onChooseFile();
      if (picked) setFile(picked);
    } catch (e) {
      setProblem(e instanceof Error ? e.message : "That file couldn't be chosen.");
    }
  }

  async function compare() {
    if (!file) return;
    setProblem(null);
    setStep(2);
    try {
      const found = await onCompare(file.token);
      setRows(found);
      setChosen({});
      setStep(3);
    } catch (e) {
      setStep(1);
      // Canceling the passphrase window is the person's own answer, not a fault.
      if (!(e instanceof CommandFailure && e.code === "PASSPHRASE_CANCELED"))
        setProblem(e instanceof Error ? e.message : "That copy couldn't be opened.");
    }
  }

  async function apply(event: FormEvent) {
    event.preventDefault();
    event.stopPropagation();
    if (!complete || pending) return;
    setPending(true);
    setProblem(null);
    try {
      setApplied(await onApply(chosen));
      setStep(4);
    } catch (e) {
      if (e instanceof CommandFailure && e.code === "LINK_ROWS_CHANGED") {
        setRows(e.details?.rows as Conflict[]);
        setChosen({});
      }
      setProblem(e instanceof Error ? e.message : "The choices couldn't be applied.");
    } finally {
      setPending(false);
    }
  }

  function back() {
    void onDiscard();
    setFile(null);
    setRows([]);
    setChosen({});
    setStep(1);
  }

  const from = otherName ?? "the other copy";
  const text = [
    `${otherName ? `${otherName} and this copy no longer match. ` : ""}You can take what you choose from ${otherName ? "that" : "another"} copy. Nothing is deleted from this copy.`,
    "Choose the other copy's file. Next, HoploDex asks for that copy's passphrase.",
    "Enter that copy's passphrase in the passphrase window. It is never typed here.",
    `Choose what to take from ${from}. Nothing is chosen for you.`,
    `Took ${applied} ${applied === 1 ? "change" : "changes"} from ${from}. To keep the copies together from now on, make a linked copy.`,
  ][step];

  return (
    <form className="hd-dialog__form" onSubmit={(e) => void apply(e)} noValidate>
      <div className="hd-dialog__body hd-form-section">
        <p>{`Step ${step + 1} of ${STEPS.length}`}</p>
        <ol className="hd-link-steps" aria-label="Steps">
          {STEPS.map((name, index) => (
            <li key={name} aria-current={index === step ? "step" : undefined}>
              {name}
              {index < step && <span className="hd-sr-only"> (done)</span>}
            </li>
          ))}
        </ol>
        <p data-testid="step-text">{text}</p>
        {problem && (
          <p className="hd-banner hd-banner--error" role="alert">
            {problem}
          </p>
        )}
        {step === 1 && (
          <div className="hd-link-inline">
            <Button onClick={() => void chooseFile()}>Choose file…</Button>
            <output>{file?.label}</output>
          </div>
        )}
        {step === 3 && (
          <>
            <h3>{`${rows.length} ${rows.length === 1 ? "difference" : "differences"}`}</h3>
            <ConflictRows
              rows={rows}
              chosen={chosen}
              onChoose={(changes) => setChosen((now) => ({ ...now, ...changes }))}
              otherName={() => otherName ?? "The other copy"}
            />
          </>
        )}
      </div>
      <footer className="hd-dialog__footer">
        {step === 4 ? (
          <>
            <Button onClick={onMakeLinkedCopy}>Make a linked copy…</Button>
            <Button type="button" variant="primary" onClick={() => close(props)}>
              Finish
            </Button>
          </>
        ) : (
          <>
            <Button disabled={pending} onClick={() => close(props)}>
              Cancel
            </Button>
            {step === 3 && (
              <Button disabled={pending} onClick={back}>
                Back
              </Button>
            )}
            {step === 0 && (
              <Button variant="primary" onClick={() => setStep(1)}>
                Next
              </Button>
            )}
            {step === 1 && (
              <Button variant="primary" disabled={!file} onClick={() => void compare()}>
                Next
              </Button>
            )}
            {step === 3 && (
              <Button type="submit" variant="primary" disabled={!complete} pending={pending}>
                Apply choices
              </Button>
            )}
          </>
        )}
      </footer>
    </form>
  );
}
