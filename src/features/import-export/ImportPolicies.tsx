import type { FormEvent } from "react";
import { Button } from "../../components";
import { keepEnterOut } from "../../components/radioKeys";
import { formatDate } from "../../lib/dates";
import type { ImportPolicyAnswer, ImportPolicyQuestion } from "./types";
import "../firearms/forms.css";
import "../restore/restore.css";
import "./importExport.css";

export interface ImportPoliciesProps {
  questions: ImportPolicyQuestion[];
  /** By the policy's row in the source; none is preselected (032 FR-011). */
  answers: Record<number, ImportPolicyAnswer | undefined>;
  /** Lines that say what happens without asking: an ended policy's records
   * arrive unscheduled, items arrive unmounted. */
  notes: string[];
  /** The records the button imports. */
  count: number;
  busy: boolean;
  /** Why the import that followed didn't finish. */
  error?: string | null;
  onAnswer: (policyBackupId: number, answer: ImportPolicyAnswer) => void;
  onBack: () => void;
  onImport: () => void;
}

/** The step after "Import N records" when a chosen record is scheduled on a
 * policy that is not here (032 FR-011, contracts/ui.md "Policies step"): one
 * question per policy, as 031 asks it, with neither answer chosen. */
export function ImportPolicies({
  questions,
  answers,
  notes,
  count,
  busy,
  error,
  onAnswer,
  onBack,
  onImport,
}: ImportPoliciesProps) {
  const answered = questions.every((question) => answers[question.policyBackupId] !== undefined);

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (answered && !busy) onImport();
  }

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {error && (
          <p className="hd-banner hd-banner--error" role="alert">
            {error}
          </p>
        )}
        <p className="hd-form-note">
          Some of the records you chose are scheduled on insurance policies that aren’t here yet.
          Choose what to do with each policy.
        </p>
        {questions.map((question) => {
          const name = `import-policy-${question.policyBackupId}`;
          const answer = answers[question.policyBackupId];
          return (
            <fieldset key={question.policyBackupId} className="hd-restore-question">
              <legend>{question.policyName}</legend>
              <p className="hd-hint">
                {formatDate(question.startDate)} to {formatDate(question.endDate)}. Covers{" "}
                {question.records.join(", ")}.
              </p>
              <label>
                <input
                  type="radio"
                  name={name}
                  checked={answer === "withoutPolicy"}
                  onChange={() => onAnswer(question.policyBackupId, "withoutPolicy")}
                  onKeyDown={keepEnterOut}
                />
                Copy those records unscheduled
              </label>
              <label>
                <input
                  type="radio"
                  name={name}
                  checked={answer === "alsoCopyPolicy"}
                  disabled={!question.canCopyPolicy}
                  onChange={() => onAnswer(question.policyBackupId, "alsoCopyPolicy")}
                  onKeyDown={keepEnterOut}
                />
                Also copy the policy and its documents, and schedule them on it
              </label>
              {!question.canCopyPolicy && question.reason && (
                <p className="hd-hint" role="note">
                  The policy can’t be copied: {question.reason}
                </p>
              )}
            </fieldset>
          );
        })}
        {notes.length > 0 && (
          <ul className="hd-restore-staying">
            {notes.map((note) => (
              <li key={note} className="hd-hint">
                {note}
              </li>
            ))}
          </ul>
        )}
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={onBack} disabled={busy}>
          Back
        </Button>
        <Button type="submit" variant="primary" disabled={!answered} pending={busy}>
          {`Import ${count} ${count === 1 ? "record" : "records"}`}
        </Button>
      </footer>
    </form>
  );
}
