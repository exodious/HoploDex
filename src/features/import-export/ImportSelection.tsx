import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  SegmentedControl,
  Select,
  TextField,
  useToast,
} from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { SEARCH_DEBOUNCE_MS, useDebounced } from "../browse/searchHooks";
import { useCollection } from "../app/collectionStore";
import type { RestoreSourceInfo } from "../restore/types";
import { useSessionScope } from "../session/sessionScope";
import * as importDatabaseService from "./importDatabaseService";
import { ImportPolicies } from "./ImportPolicies";
import type {
  DatabaseImportResult,
  ImportCheck,
  ImportChoice,
  ImportKind,
  ImportList,
  ImportPolicyAnswer,
  ImportRow,
} from "./types";
import "../locations/locations.css";
import "../firearms/forms.css";
import "./importExport.css";

/** At most this many rows are drawn, as Add to location does (its `MAX_ROWS`);
 * a search narrows to the rest (032 FR-009, the owner's answer to P1). */
export const MAX_ROWS = 200;

type HowHere = "replace" | "addAsNew";

const NOUNS: Record<ImportKind, [string, string]> = {
  firearm: ["firearm", "firearms"],
  accessory: ["accessory", "accessories"],
  policy: ["insurance policy", "insurance policies"],
};
const EMPTY: Record<ImportKind, string> = {
  firearm: "This database has no firearms.",
  accessory: "This database has no accessories.",
  policy: "This database has no insurance policies.",
};

const COUNT_KEY = { firearm: "firearms", accessory: "accessories", policy: "policies" } as const;
const keyOf = (row: ImportRow) => `${row.kind}:${row.backupId}`;
const count = (n: number, [one, many]: [string, string]) => `${n} ${n === 1 ? one : many}`;
const records = (n: number) => count(n, ["record", "records"]);

/** "2 photos, 1 document", or for a policy "1 document". */
function attachments(row: ImportRow): string {
  const documents = count(row.documentCount, ["document", "documents"]);
  return row.kind === "policy"
    ? documents
    : `${count(row.photoCount, ["photo", "photos"])}, ${documents}`;
}

/** What a row says under its name (032 contracts/ui.md "The selection screen"). */
function rowHint(row: ImportRow): string {
  if (row.status === "blocked") return row.blockedReason ?? "It can't be imported.";
  return [
    row.serialNumber && `Serial ${row.serialNumber}`,
    attachments(row),
    row.policyLabel,
    row.status === "here" ? `Already here: ${row.matchedLabel ?? "a record"}` : "New here",
  ]
    .filter(Boolean)
    .join(" · ");
}

function counted(c: { firearms: number; accessories: number; policies: number }): string {
  return (["firearm", "accessory", "policy"] as const)
    .map((kind, i) => [kind, [c.firearms, c.accessories, c.policies][i]] as const)
    .filter(([, n]) => n > 0)
    .map(([kind, n]) => count(n, NOUNS[kind]))
    .join(", ");
}

/** The toast: what was saved, and the notes (spelling changes, a nickname left
 * empty, items left unmounted). */
function importedText(name: string, r: DatabaseImportResult): string {
  const done = [
    r.created.firearms + r.created.accessories + r.created.policies > 0 &&
      `added ${counted(r.created)}`,
    r.replaced.firearms + r.replaced.accessories + r.replaced.policies > 0 &&
      `replaced ${counted(r.replaced)}`,
  ].filter(Boolean);
  return [
    `Imported from ${name}${done.length > 0 ? `: ${done.join("; ")}` : ""}.`,
    `${count(r.photos, ["photo", "photos"])} and ${count(r.documents, ["document", "documents"])} came with them.`,
    ...r.notes,
  ].join(" ");
}

function failureText(error: unknown): string {
  return error instanceof CommandFailure ? error.message : "The import didn't finish.";
}

export interface ImportSelectionProps {
  source: RestoreSourceInfo;
  /** Closes the dialog, which closes the sources. */
  onClose: () => void;
  /** Set while a check runs, and left set when it is stopped. */
  checking?: { current: boolean };
}

/** The other database's records as a searchable checklist, then the policies
 * step and the confirmation, then the import (032 FR-006 to FR-012). What is
 * ticked is kept by record across searches, the switch and the filter. */
export function ImportSelection({ source, onClose, checking }: ImportSelectionProps) {
  const scope = useSessionScope();
  const notify = useToast();
  const collection = useCollection();
  const [search, setSearch] = useState("");
  const query = useDebounced(search.trim(), SEARCH_DEBOUNCE_MS);
  const [kind, setKind] = useState<ImportKind>("firearm");
  const [hideHere, setHideHere] = useState(false);
  const [list, setList] = useState<ImportList | null>(null);
  const [counts, setCounts] = useState<ImportList["counts"] | null>(null);
  const [listError, setListError] = useState<string | null>(null);

  const [chosen, setChosen] = useState<ReadonlyMap<string, ImportRow>>(new Map());
  const [answers, setAnswers] = useState<ReadonlyMap<string, HowHere>>(new Map());
  const [itemsOff, setItemsOff] = useState<ReadonlySet<string>>(new Set());

  const [step, setStep] = useState<"choose" | "policies">("choose");
  const [check, setCheck] = useState<ImportCheck | null>(null);
  const [policyAnswers, setPolicyAnswers] = useState<Record<number, ImportPolicyAnswer>>({});
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [refusals, setRefusals] = useState<ImportCheck["refusals"]>([]);

  useEffect(() => {
    let current = true;
    importDatabaseService
      .listImportRecords(scope, source.sourceId, query, kind, hideHere, MAX_ROWS)
      .then(
        (listed) => {
          if (!current) return;
          setList(listed);
          setCounts(listed.counts);
          setListError(null);
        },
        (e: unknown) => current && setListError(failureText(e)),
      );
    return () => {
      current = false;
    };
  }, [scope, source.sourceId, query, kind, hideHere]);

  // A mounted item comes with its firearm unless it was unticked, at every
  // depth (032 FR-012). One already here or blocked is not brought in, but what
  // it carries still is: it mounts on the record here, or arrives unmounted.
  const itemsOf = (host: ImportRow): ImportRow[] =>
    host.items.flatMap((item) =>
      item.status !== "new"
        ? itemsOf(item)
        : itemsOff.has(keyOf(item))
          ? []
          : [item, ...itemsOf(item)],
    );
  const picked = [...chosen.values()];
  const total = picked.length + picked.reduce((n, row) => n + itemsOf(row).length, 0);
  const unanswered = picked.filter((row) => row.status === "here" && !answers.has(keyOf(row)));
  const ready = total > 0 && unanswered.length === 0 && !busy;

  function buildChoices(): ImportChoice[] {
    return picked.flatMap((row) => [
      {
        kind: row.kind,
        backupId: row.backupId,
        how: row.status === "new" ? "new" : (answers.get(keyOf(row)) ?? "new"),
      },
      ...itemsOf(row).map((item) => ({
        kind: item.kind,
        backupId: item.backupId,
        how: "new" as const,
      })),
    ]);
  }

  function tick(row: ImportRow, on: boolean) {
    const key = keyOf(row);
    setChosen((now) => {
      const next = new Map(now);
      if (on) next.set(key, row);
      else next.delete(key);
      return next;
    });
    if (!on) {
      setAnswers((now) => {
        const next = new Map(now);
        next.delete(key);
        return next;
      });
    }
  }

  function tickItem(item: ImportRow, on: boolean) {
    setItemsOff((now) => {
      const next = new Set(now);
      if (on) next.delete(keyOf(item));
      else next.add(keyOf(item));
      return next;
    });
  }

  // "Select all shown" ticks only the new rows drawn, never one already here (P1 A).
  function selectAllShown() {
    setChosen((now) => {
      const next = new Map(now);
      for (const row of list?.rows ?? []) if (row.status === "new") next.set(keyOf(row), row);
      return next;
    });
  }

  function chooseNone() {
    setChosen(new Map());
    setAnswers(new Map());
    setItemsOff(new Set());
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!ready) return;
    setBusy(true);
    setError(null);
    setRefusals([]);
    try {
      if (checking) checking.current = true;
      const checked = await importDatabaseService.checkImport(
        scope,
        source.sourceId,
        buildChoices(),
      );
      if (checking) checking.current = false;
      if (checked.refusals.length > 0) {
        setRefusals(checked.refusals);
        return;
      }
      setCheck(checked);
      if (checked.policyQuestions.length > 0) setStep("policies");
      else if (checked.replaces.length > 0) setConfirming(true);
      else await apply(checked, false);
    } catch (e) {
      // A stopped check stays marked for the note its closing source brings.
      const stopped = e instanceof CommandFailure && e.code === "OPERATION_STOPPED";
      if (checking && !stopped) checking.current = false;
      setError(failureText(e));
    } finally {
      setBusy(false);
    }
  }

  async function apply(checked: ImportCheck, confirmed: boolean) {
    setBusy(true);
    setError(null);
    try {
      const insurance: Record<number, ImportPolicyAnswer> = {};
      for (const question of checked.policyQuestions) {
        const answer = policyAnswers[question.policyBackupId];
        if (answer) insurance[question.policyBackupId] = answer;
      }
      const done = await importDatabaseService.applyImport(scope, {
        sourceId: source.sourceId,
        choices: buildChoices(),
        answers: { insurance },
        confirmed,
      });
      notify(importedText(source.name, done));
      await collection.refresh();
      onClose();
    } catch (e) {
      setError(failureText(e));
    } finally {
      setBusy(false);
    }
  }

  // After the policy questions, anything replaced is confirmed first.
  function proceed(checked: ImportCheck) {
    if (checked.replaces.length > 0) setConfirming(true);
    else void apply(checked, false);
  }

  const replacing = picked.filter((row) => answers.get(keyOf(row)) === "replace");
  const replacingText = (["firearm", "accessory", "policy"] as const)
    .map((k) => [k, replacing.filter((row) => row.kind === k).length] as const)
    .filter(([, n]) => n > 0)
    .map(([k, n]) => count(n, NOUNS[k]))
    .join(" and ");

  if (step === "policies" && check) {
    return (
      <>
        <ImportPolicies
          questions={check.policyQuestions}
          answers={policyAnswers}
          notes={[...check.notes, ...check.unmounted]}
          count={total}
          busy={busy}
          error={error}
          onAnswer={(id, answer) => setPolicyAnswers((now) => ({ ...now, [id]: answer }))}
          onBack={() => {
            setStep("choose");
            setError(null);
          }}
          onImport={() => proceed(check)}
        />
        {confirmation()}
      </>
    );
  }

  function confirmation() {
    return (
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={`Replace ${replacingText}?`}
        description={`Their details will be overwritten with what ${source.name} holds. Nothing is removed from them: their photos and documents stay, and any the other database has that they lack are added.`}
        confirmLabel="Replace and import"
        destructive={false}
        onConfirm={() => (check ? apply(check, true) : undefined)}
      />
    );
  }

  // The items a host carries, each level under its host; the path names the
  // hosts above a deeper item, so a search hit on it shows where it sits (032 FR-012).
  function nestedItems(host: ImportRow, included: boolean, trail: string[]) {
    if (host.items.length === 0) return null;
    const top = trail[0];
    const path = trail.length > 1 ? `On ${trail.join(" > ")}` : null;
    const via =
      trail.length === 1 || host.status === "new"
        ? null
        : host.status === "here"
          ? `mounts on ${host.label}, already here`
          : `arrives unmounted, ${host.label} can't be imported`;
    return (
      <ul className="hd-checklist__nested" aria-label={`Mounted on ${host.label}`}>
        {host.items.map((item) => {
          const isNew = item.status === "new";
          const on = included && isNew && !itemsOff.has(keyOf(item));
          const hint = !isNew
            ? rowHint(item)
            : via
              ? `Comes with ${top}${included ? "" : " when you choose it"}; ${via}`
              : [included ? rowHint(item) : `Comes with ${host.label} when you choose it`, path]
                  .filter(Boolean)
                  .join(" · ");
          return (
            <li key={keyOf(item)}>
              <Checkbox
                label={item.label}
                hint={hint}
                checked={on}
                disabled={!included || !isNew}
                onCheckedChange={(value) => tickItem(item, value)}
              />
              {nestedItems(item, isNew ? on : included, [...trail, item.label])}
            </li>
          );
        })}
      </ul>
    );
  }

  const shown = list?.rows ?? [];
  const label = (name: string, n: number | undefined) =>
    n === undefined ? name : `${name} (${n})`;
  const answerOptions = (row: ImportRow) => [
    { value: "replace", label: "Replace existing" },
    ...(row.kind === "policy"
      ? []
      : [
          {
            value: "addAsNew",
            label: "Add as new",
            disabled: row.addAsNew === "forbidden",
            detail: row.addAsNew === "forbidden" ? (row.addAsNewReason ?? undefined) : undefined,
          },
        ]),
  ];

  return (
    <form className="hd-dialog__form" onSubmit={(event) => void handleSubmit(event)} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {(error ?? listError) && (
          <p className="hd-banner hd-banner--error" role="alert">
            {error ?? listError}
          </p>
        )}
        {refusals.length > 0 && (
          <div className="hd-banner hd-banner--error" role="alert">
            <p>Nothing was imported. These records can’t be saved as chosen:</p>
            <ul>
              {refusals.map((refusal) => (
                <li key={`${refusal.record}-${refusal.reason}`}>
                  {refusal.record}: {refusal.reason}
                </li>
              ))}
            </ul>
          </div>
        )}
        <TextField
          label="Search"
          type="search"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder="Make, model or serial number"
          autoComplete="off"
        />
        <SegmentedControl<ImportKind>
          label="Show"
          value={kind}
          onChange={setKind}
          options={[
            { value: "firearm", label: label("Firearms", counts?.firearms) },
            { value: "accessory", label: label("Accessories", counts?.accessories) },
            { value: "policy", label: label("Policies", counts?.policies) },
          ]}
        />
        <div className="hd-bulk hd-bulk--list">
          <span className="hd-bulk__label">{`${shown.length} shown, ${total} chosen`}</span>
          <Button size="sm" onClick={selectAllShown}>
            Select all shown
          </Button>
          <Button size="sm" onClick={chooseNone} disabled={chosen.size === 0}>
            Choose none
          </Button>
          <SegmentedControl<"show" | "hide">
            label="Records already here"
            size="sm"
            value={hideHere ? "hide" : "show"}
            onChange={(value) => setHideHere(value === "hide")}
            options={[
              { value: "show", label: "Show" },
              { value: "hide", label: "Hide" },
            ]}
          />
        </div>
        {list !== null && shown.length === 0 && (
          <p className="hd-form-note">
            {query !== ""
              ? `Nothing matches “${query}”.`
              : counts?.[COUNT_KEY[kind]] === 0
                ? EMPTY[kind]
                : "Everything of this kind is already here."}
          </p>
        )}
        {shown.length > 0 && (
          <ul className="hd-checklist" aria-label={`${NOUNS[kind][1]} in ${source.name}`}>
            {shown.map((row) => {
              const key = keyOf(row);
              const ticked = chosen.has(key);
              return (
                <li key={key}>
                  <Checkbox
                    label={row.label}
                    hint={rowHint(row)}
                    checked={ticked}
                    disabled={row.status === "blocked"}
                    onCheckedChange={(on) => tick(row, on)}
                  />
                  {ticked && row.status === "here" && (
                    <div className="hd-checklist__answer">
                      <Select
                        label="This record is already here. Replace it, or add it as a new record?"
                        value={answers.get(key) ?? ""}
                        onValueChange={(value) =>
                          setAnswers((now) => new Map(now).set(key, value as HowHere))
                        }
                        options={answerOptions(row)}
                      />
                    </div>
                  )}
                  {nestedItems(row, ticked, [row.label])}
                </li>
              );
            })}
          </ul>
        )}
        {list !== null && list.total > shown.length && (
          <p className="hd-form-note">
            Showing the first {MAX_ROWS} of {list.total}. Search to find the rest.
          </p>
        )}
      </div>
      <footer className="hd-dialog__footer">
        {unanswered.length > 0 && (
          <p className="hd-dialog__footer-note">
            {unanswered.length === 1
              ? "1 chosen record needs an answer"
              : `${unanswered.length} chosen records need an answer`}
          </p>
        )}
        <Button variant="secondary" onClick={onClose} disabled={busy}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" disabled={!ready} pending={busy}>
          {total === 0 ? "Import records" : `Import ${records(total)}`}
        </Button>
      </footer>
      {confirmation()}
    </form>
  );
}
