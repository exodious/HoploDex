import { useEffect, useState } from "react";
import { Button, Checkbox, TextField } from "../../components";
import { bytesToDataUrl } from "../../lib/bytes";
import type { SessionScope } from "../session/sessionScope";
import { asksAboutPolicy } from "./canRestore";
import * as restoreService from "./restoreService";
import type { Difference, InsuranceAnswer, RestoreAnswers, RestoreComparison } from "./types";
import "./restore.css";

export interface ComparisonProps {
  scope: SessionScope;
  sourceId: number;
  comparison: RestoreComparison;
  chosen: ReadonlySet<string>;
  onChosenChange: (chosen: Set<string>) => void;
  answers: RestoreAnswers;
  onAnswersChange: (answers: RestoreAnswers) => void;
}

const TABLE_SECTIONS: Difference["section"][] = ["field", "mainPhoto", "mount", "coverage"];

/** One record's or policy's differences with the backup, and the choices
 * (031 FR-010 to FR-013, FR-021): a table of what differs, each row with a box
 * to choose it, with nothing chosen at first except what a deleted record
 * brings back; photos, documents, mounts and the records of a policy beneath. */
export function Comparison({
  scope,
  sourceId,
  comparison,
  chosen,
  onChosenChange,
  answers,
  onAnswersChange,
}: ComparisonProps) {
  const rows = comparison.differences.filter((d) => TABLE_SECTIONS.includes(d.section));
  const photos = comparison.differences.filter((d) => d.section === "photo");
  const documents = comparison.differences.filter((d) => d.section === "document");
  const mountedItems = comparison.differences.filter((d) => d.section === "mountedItem");
  const policyRecords = comparison.differences.filter((d) => d.section === "policyRecord");
  const all = comparison.differences.map((d) => d.key);

  function toggle(key: string, on: boolean) {
    const next = new Set(chosen);
    if (on) next.add(key);
    else next.delete(key);
    onChosenChange(next);
  }

  if (!comparison.heldInBackup) {
    return <p className="hd-banner">The backup doesn’t hold {comparison.label}.</p>;
  }
  if (comparison.mode === "changed" && comparison.differences.length === 0) {
    return <p className="hd-banner">Nothing differs between {comparison.label} and this backup.</p>;
  }

  return (
    <div className="hd-restore-compare">
      {comparison.refusal && (
        <p className="hd-banner hd-banner--error" role="alert">
          {comparison.refusal}
        </p>
      )}
      {comparison.notes.map((note) => (
        <p key={note} className="hd-banner">
          {note}
        </p>
      ))}
      {comparison.mode === "deleted" && comparison.fields.length > 0 && (
        <dl className="hd-restore-fields" aria-label={`${comparison.label} as it was`}>
          {comparison.fields.map((line) => (
            <div key={line.label}>
              <dt>{line.label}</dt>
              <dd>{line.value}</dd>
            </div>
          ))}
        </dl>
      )}
      {comparison.nicknameTaken && (
        <TextField
          label="Nickname"
          value={answers.nickname ?? ""}
          onChange={(event) => onAnswersChange({ ...answers, nickname: event.target.value })}
          hint="Another firearm has this nickname. Give another, or leave it empty for none."
        />
      )}
      {rows.length > 0 && (
        <>
          <div className="hd-restore-compare__head">
            <h3>What differs</h3>
            <Button
              size="sm"
              onClick={() => onChosenChange(new Set(all))}
              disabled={all.every((key) => chosen.has(key))}
            >
              Choose all
            </Button>
          </div>
          <table className="hd-table hd-restore-table">
            <colgroup>
              <col className="hd-col--select" />
              <col span={3} />
            </colgroup>
            <thead>
              <tr>
                <th scope="col" className="hd-col--select">
                  <span className="hd-sr-only">Restore</span>
                </th>
                <th scope="col">Field</th>
                <th scope="col">Now</th>
                <th scope="col">In the backup</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.key}>
                  <td className="hd-col--select">
                    <Checkbox
                      hideLabel
                      label={`Restore ${row.label}`}
                      checked={chosen.has(row.key)}
                      onCheckedChange={(on) => toggle(row.key, on)}
                    />
                  </td>
                  <th scope="row">{row.label}</th>
                  <td>{row.now}</td>
                  <td>{row.backup}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {photos.length > 0 && (
        <section aria-label="Photos in the backup only">
          <h3>Photos only in the backup</h3>
          <ul className="hd-restore-attachments">
            {photos.map((photo) => (
              <li key={photo.key}>
                <Checkbox
                  label={`Restore ${photo.backup}`}
                  checked={chosen.has(photo.key)}
                  onCheckedChange={(on) => toggle(photo.key, on)}
                />
                {photo.backupId !== null && (
                  <Thumbnail scope={scope} sourceId={sourceId} photoId={photo.backupId} />
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
      {documents.length > 0 && (
        <section aria-label="Documents in the backup only">
          <h3>Documents only in the backup</h3>
          <ul className="hd-restore-attachments">
            {documents.map((document) => (
              <li key={document.key}>
                <Checkbox
                  label={`Restore ${document.backup}`}
                  checked={chosen.has(document.key)}
                  onCheckedChange={(on) => toggle(document.key, on)}
                />
              </li>
            ))}
          </ul>
        </section>
      )}
      {mountedItems.length > 0 && (
        <section aria-label="Items mounted on it">
          <h3>Mounted on it, and still in the collection</h3>
          <ul className="hd-restore-attachments">
            {mountedItems.map((item) => (
              <li key={item.key}>
                <Checkbox
                  label={`Mount ${item.label} on it again (now: ${item.now})`}
                  checked={chosen.has(item.key)}
                  onCheckedChange={(on) => toggle(item.key, on)}
                />
              </li>
            ))}
          </ul>
        </section>
      )}
      {policyRecords.length > 0 && (
        <section aria-label="Records it covered">
          <h3>Records it covered</h3>
          <ul className="hd-restore-attachments">
            {policyRecords.map((record) => (
              <li key={record.key}>
                <Checkbox
                  label={`Schedule ${record.label} on it again with ${record.backup} (now: ${record.now})`}
                  checked={chosen.has(record.key)}
                  onCheckedChange={(on) => toggle(record.key, on)}
                />
              </li>
            ))}
          </ul>
        </section>
      )}
      {comparison.staying.length > 0 && (
        <section aria-label="Staying as they are">
          <h3>Added since, and staying</h3>
          <ul className="hd-restore-staying">
            {comparison.staying.map((line, index) => (
              <li key={`${index}-${line.value}-${line.label}`}>
                {line.label} <span className="hd-hint">({line.value})</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {comparison.insuranceQuestion && asksAboutPolicy(comparison, chosen) && (
        <InsuranceQuestionView
          question={comparison.insuranceQuestion}
          answer={answers.insurance}
          onAnswer={(insurance) => onAnswersChange({ ...answers, insurance })}
        />
      )}
    </div>
  );
}

function InsuranceQuestionView({
  question,
  answer,
  onAnswer,
}: {
  question: NonNullable<RestoreComparison["insuranceQuestion"]>;
  answer: InsuranceAnswer | undefined;
  onAnswer: (answer: InsuranceAnswer) => void;
}) {
  return (
    <fieldset className="hd-restore-question">
      <legend>
        This was scheduled on the policy “{question.policyName}”, which is no longer in the
        collection and has not ended. What should happen?
      </legend>
      <label>
        <input
          type="radio"
          name="restore-insurance"
          checked={answer === "withoutPolicy"}
          onChange={() => onAnswer("withoutPolicy")}
        />
        Restore it and ignore the policy (it comes back unscheduled)
      </label>
      <label>
        <input
          type="radio"
          name="restore-insurance"
          checked={answer === "alsoRestorePolicy"}
          disabled={!question.canRestorePolicy}
          onChange={() => onAnswer("alsoRestorePolicy")}
        />
        Also restore the policy, and schedule it on the policy again
      </label>
      {!question.canRestorePolicy && question.reason && (
        <p className="hd-hint" role="note">
          The policy can’t be restored: {question.reason}
        </p>
      )}
    </fieldset>
  );
}

function Thumbnail({
  scope,
  sourceId,
  photoId,
}: {
  scope: SessionScope;
  sourceId: number;
  photoId: number;
}) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    restoreService.getRestoreThumbnail(scope, sourceId, photoId).then(
      (bytes) => current && setUrl(bytesToDataUrl(new Uint8Array(bytes), "image/jpeg")),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [scope, sourceId, photoId]);
  return url ? <img className="hd-restore-thumb" src={url} alt="" /> : null;
}
