import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog, Icon } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { choosing, kept } from "./choosing";
import { ConflictRows } from "./ConflictRows";
import type { Choice, Conflict, LinkProblem, Picked } from "./types";
import "./linked-copies.css";

// Compare with another copy, one short step at a time (042 FR-022 to FR-026):
// a line or two of words and one main action on each, never a wall of text.

const STEPS = ["What happened", "Choose the file", "Passphrase", "Choose", "Next copy"] as const;

interface Props {
  open: boolean;
  /** The copy that does not match, named as it names itself; none when the
   * comparison wasn't opened from that copy's problem. */
  otherName?: string;
  /** What was found wrong with that copy. */
  problem?: LinkProblem["kind"];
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

const WRONG = {
  numbering: "has files out of order.",
  tampering: "sent changes that don't add up.",
} as const;

/** A line of a step's text, or one with its pictured bold opening. */
type Line = string | [bold: string, rest: string];

function whatHappened(otherName?: string, problem?: LinkProblem["kind"]): Line[] {
  const can =
    "You can compare this collection with the other copy's file and choose what to keep from each. Nothing is deleted from this copy.";
  if (!otherName) return [can];
  const wrong: Line =
    problem === "numbering" || problem === "tampering"
      ? [`“${otherName}” ${WRONG[problem]}`, ""]
      : [
          `“${otherName}” and this copy no longer hold the same records.`,
          "Sending changes can't fix that.",
        ];
  return [wrong, can];
}

function done(applied: number, otherName?: string): Line[] {
  const from = otherName ? `“${otherName}”` : "the other copy";
  const taken =
    applied === 0
      ? `Nothing was taken from ${from}.`
      : `${applied} ${applied === 1 ? "change was" : "changes were"} taken from ${from}.`;
  const then = otherName
    ? `for “${otherName}”, then remove the old “${otherName}” from the list.`
    : "for the other computer, then remove the old copy from the list.";
  return [
    [`Done. ${taken}`, "This copy now holds what you chose."],
    `To use both computers again, make a new linked copy from this one ${then} The app does neither on its own.`,
  ];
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
      // A refused file replaces any earlier choice (042 FR-022).
      setFile(null);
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
      if (!(e instanceof CommandFailure && e.code === "PASSPHRASE_CANCELED")) {
        const refused = ["LINK_COPY_UNREADABLE", "VALIDATION_ERROR"];
        if (e instanceof CommandFailure && refused.includes(e.code)) setFile(null);
        setProblem(e instanceof Error ? e.message : "That copy couldn't be opened.");
      }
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
        const now = e.details?.rows as Conflict[];
        setRows(now);
        setChosen(kept(chosen, rows, now));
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

  const text = [
    whatHappened(otherName, props.problem),
    [
      `${otherName ? `Choose the collection file of “${otherName}”.` : "Choose the other copy's collection file."} If it is on the other computer, copy it here first.`,
    ],
    [
      [
        `Type the passphrase of ${otherName ? `“${otherName}”` : "the other copy"} in the passphrase window.`,
        "",
      ] as Line,
      "The window is open in front of this one. Nothing is typed on this page.",
    ],
    [
      "Choose for each difference. Nothing is applied until every row has a choice, and nothing is deleted from this copy.",
    ],
    done(applied, otherName),
  ][step];
  const all = (to: Choice) => setChosen((now) => ({ ...now, ...choosing(to, rows) }));

  return (
    <form className="hd-dialog__form" onSubmit={(e) => void apply(e)} noValidate>
      <div className="hd-dialog__body hd-form-section">
        <p>{`Step ${step + 1} of ${STEPS.length}`}</p>
        <ol className="hd-link-steps" aria-label="Steps">
          {STEPS.map((name, index) => (
            <li key={name} aria-current={index === step ? "step" : undefined}>
              <span aria-hidden="true" className="hd-link-steps__mark">
                {index < step ? <Icon name="check" size={14} /> : index + 1}
              </span>
              {name}
              {index < step && <span className="hd-sr-only"> (done)</span>}
            </li>
          ))}
        </ol>
        <div className="hd-link-section" data-testid="step-text">
          {text.map((line) =>
            typeof line === "string" ? (
              <p key={line}>{line}</p>
            ) : (
              <p key={line[0]}>
                <strong>{line[0]}</strong> {line[1]}
              </p>
            ),
          )}
          {step === 1 && (
            <>
              <div className="hd-link-inline">
                <Button icon="upload" onClick={() => void chooseFile()}>
                  Choose file…
                </Button>
                <output>{file?.label}</output>
              </div>
              <p>Next, the app asks for that copy's passphrase in its own window.</p>
            </>
          )}
        </div>
        {problem && (
          <p className="hd-banner hd-banner--error" role="alert">
            {problem}
          </p>
        )}
        {step === 4 && (
          <div className="hd-link-actions">
            <Button variant="primary" icon="plus" onClick={onMakeLinkedCopy}>
              Make a linked copy…
            </Button>
          </div>
        )}
        {step === 3 && (
          <>
            <div className="hd-link-record__head">
              <h3>{`${rows.length} ${rows.length === 1 ? "difference" : "differences"}`}</h3>
              <div className="hd-link-bulk">
                <Button onClick={() => all("mine")}>Keep all mine</Button>
                <Button onClick={() => all("theirs")}>Take all theirs</Button>
              </div>
            </div>
            <ConflictRows
              rows={rows}
              chosen={chosen}
              onChoose={(changes) => setChosen((now) => ({ ...now, ...changes }))}
              otherName={() => otherName ?? "The other copy"}
              shortcuts
            />
          </>
        )}
      </div>
      <footer className="hd-dialog__footer">
        {step === 4 ? (
          <Button type="button" variant="primary" onClick={() => close(props)}>
            Finish
          </Button>
        ) : (
          <>
            <Button disabled={pending} onClick={() => close(props)}>
              Cancel
            </Button>
            {step === 1 && (
              <Button
                onClick={() => {
                  setProblem(null);
                  setStep(0);
                }}
              >
                Back
              </Button>
            )}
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
