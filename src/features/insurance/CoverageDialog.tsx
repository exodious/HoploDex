import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import {
  Button,
  Dialog,
  formChanges,
  MoneyField,
  Select,
  UNREADABLE,
  useCloseGuard,
} from "../../components";
import { dollarsToInput, formatDollars, parseDollars } from "../../lib/money";
import { CommandFailure } from "../../services/tauriClient";
import { useCollection, useStorageLocations } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { useSessionScope } from "../session/sessionScope";
import { resumedValues, useDirtyForm, useResumedDraftTaken } from "../session/usePendingDraft";
import type { DraftTarget } from "../session/usePendingDraft";
import { useRecordSubject } from "../firearms/recordSubject";
import type { RecordSubject, RecordSubjectProps } from "../firearms/recordSubject";
import {
  blanketAt,
  expiryLabel,
  groupShortfall,
  isExcluded,
  isGroup,
  overCoverageLimit,
  overLimitUnit,
} from "./coverage";
import type { CoveragePlace } from "./coverage";
import type { AssignCoverageInput, BlanketSummary } from "./types";
import "../firearms/forms.css";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";

const NOT_SCHEDULED = "none";

export type CoverageDialogProps = RecordSubjectProps & {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSave: (input: AssignCoverageInput) => Promise<void>;
  /** An accessory on no firearm, which unscheduled coverage may leave out
   * (026 FR-006, FR-007). */
  unattached?: boolean;
};

/** Schedules a firearm or an accessory under an insurance policy with its own
 * coverage amount, or leaves it unscheduled (001 US3, FR-014, FR-036;
 * 006 FR-009). An unscheduled record needs no assignment: the unscheduled
 * coverage in force takes it in. */
export function CoverageDialog({
  open,
  onOpenChange,
  onSave,
  unattached,
  ...record
}: CoverageDialogProps) {
  const subject = useRecordSubject(record as RecordSubjectProps);
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Insurance coverage"
      description={`Whether ${subject.name} is scheduled on its own policy, or left to your unscheduled coverage.`}
      bare
    >
      <CoverageForm
        subject={subject}
        unattached={unattached}
        onSave={onSave}
        onCancel={() => onOpenChange(false)}
      />
    </Dialog>
  );
}

/** What leaving the record unscheduled means today (026 FR-012, FR-018). */
function unscheduledNote(
  subject: RecordSubject,
  blanket: BlanketSummary | null,
  excluded: boolean,
  valueNote: string,
  place: CoveragePlace,
): string {
  const { noun, estimatedValue: value } = subject;
  if (!blanket) {
    // 029 FR-009: unscheduled coverage applies where a record is kept.
    if (place.anyUnscheduled) {
      return place.name == null
        ? `It has no storage location, and the unscheduled coverage in force applies only at chosen locations, so an unscheduled ${noun} is uninsured. Choose a storage location for this ${noun}, or schedule it on a policy.`
        : `No unscheduled coverage in force applies at ${place.name}, so an unscheduled ${noun} is uninsured. Make a policy's unscheduled coverage apply there, or schedule this ${noun} on a policy.`;
    }
    return `No unscheduled coverage is in force, so an unscheduled ${noun} is uninsured. Add a policy with unscheduled coverage on the Insurance page, or schedule this ${noun} on a policy.`;
  }
  if (excluded) {
    return `${blanket.policyName} doesn't cover accessories that aren't mounted on a firearm, so this accessory would be uninsured. Mount it on a firearm, or schedule it on a policy.`;
  }
  const others = noun === "firearm" ? "every other firearm" : "everything else";
  const sentences = [
    `Not scheduled, so it falls under the unscheduled coverage of ${blanket.policyName}, along with ${others} that isn't scheduled.`,
    `Its value counts toward that coverage's ${formatDollars(blanket.limit)} limit.`,
  ];
  const each = blanket.limitPerRecord;
  if (each == null) {
    sentences.push(
      "The limit per firearm or accessory isn't recorded, so coverage can't be confirmed.",
    );
  } else {
    const together = blanket.mountedAccessoriesShareLimit;
    sentences.push(
      together
        ? `It pays at most ${formatDollars(each)} for a firearm and its mounted accessories together.`
        : `It pays at most ${formatDollars(each)} for each ${noun}.`,
    );
    const unit = overLimitUnit(subject, blanket);
    if (unit && isGroup(unit)) {
      sentences.push(groupShortfall(unit));
    } else if (value != null && value > each) {
      const atLeast = together && !unit ? "at least " : "";
      sentences.push(
        `That leaves ${atLeast}${formatDollars(value - each)} of this ${noun} uncovered.`,
      );
    }
  }
  if (value != null && value > 0 && subject.insurancePolicyId == null && blanket.underInsured) {
    sentences.push(overCoverageLimit(blanket.policyName));
  }
  if (value != null) sentences.push(valueNote);
  return sentences.join(" ");
}

/** The version of this form's kept drafts (003 research.md §16). Raise it when
 * {@link CoverageValues} changes shape, so older drafts are only discarded. */
export const FORM_VERSION = 1;

/** The form's input, as a kept draft holds it. */
interface CoverageValues {
  policyId: string;
  amount: string;
}

function CoverageForm({
  subject,
  unattached,
  onSave,
  onCancel,
}: {
  subject: RecordSubject;
  unattached?: boolean;
  onSave: (input: AssignCoverageInput) => Promise<void>;
  onCancel: () => void;
}) {
  const { policies, summary, loaded: listed, error } = useCollection();
  const { locations } = useStorageLocations();
  const loaded = listed && !error;
  const { open: goTo } = useNavigation();
  const [initialPolicyId] = useState(
    subject.insurancePolicyId != null ? String(subject.insurancePolicyId) : NOT_SCHEDULED,
  );
  const [initialAmount] = useState(() => dollarsToInput(subject.scheduledCoverageAmount));
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const target: DraftTarget = {
    formVersion: FORM_VERSION,
    kind: subject.kind,
    mode: "coverage",
    targetId: subject.id,
  };
  // Pending changes the user resumed start as unsaved input (003 FR-039).
  const [resumed] = useState(() =>
    resumedValues<CoverageValues>(scope, target, {
      policyId: initialPolicyId,
      amount: initialAmount,
    }),
  );
  useResumedDraftTaken(target);
  const [policyId, setPolicyId] = useState(resumed.policyId);
  const [amount, setAmount] = useState(resumed.amount);
  const [submitted, setSubmitted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [serverError, setServerError] = useState<string | null>(null);
  // A resumed draft's policy that no longer exists goes back to the saved
  // coverage, amount and all, once the policies have loaded (014 FR-020).
  useEffect(() => {
    if (!loaded || policyId === NOT_SCHEDULED) return;
    if (policies.some((policy) => String(policy.id) === policyId)) return;
    setPolicyId(initialPolicyId);
    setAmount(initialAmount);
    // Once, when the collection has loaded.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loaded]);

  const scheduled = policyId !== NOT_SCHEDULED;
  const valueNote =
    subject.estimatedValue != null
      ? `Its estimated replacement value is ${formatDollars(subject.estimatedValue)}.`
      : "It has no estimated value yet, so coverage can't be checked.";
  // 029 FR-009: the unscheduled coverage in force where the record is kept.
  const blanket = blanketAt(summary, subject.storageLocationId);
  const place: CoveragePlace = {
    name: locations.find((l) => l.id === subject.storageLocationId)?.name ?? null,
    anyUnscheduled: (summary?.unscheduled.length ?? 0) > 0,
  };
  const excluded = isExcluded(
    { record: { kind: subject.kind, id: subject.id }, unattached },
    blanket,
  );
  const parsedAmount = parseDollars(amount);
  const amountError = !scheduled
    ? undefined
    : !parsedAmount.ok
      ? parsedAmount.error
      : parsedAmount.dollars == null
        ? "Enter the amount scheduled on the policy."
        : undefined;

  // Closing or quitting asks about unsaved input first (003 FR-010),
  // and a lock keeps it (003 FR-039).
  const values: CoverageValues = { policyId, amount };
  // 014 FR-002, FR-019: the amount is compared in whole dollars, and only
  // while scheduled, as a save stores it.
  const saved: CoverageValues = { policyId: initialPolicyId, amount: initialAmount };
  const { isDirty, changeFor } = formChanges({
    saved,
    current: values,
    fields: ["policyId", "amount"] as const,
    stored: (field, state) => {
      if (field === "policyId") return state.policyId;
      if (state.policyId === NOT_SCHEDULED) return "";
      const parsed = parseDollars(state.amount);
      return parsed.ok ? String(parsed.dollars ?? "") : UNREADABLE;
    },
    editing: true,
    display: (field) =>
      field === "amount"
        ? subject.scheduledCoverageAmount != null && initialPolicyId !== NOT_SCHEDULED
          ? formatDollars(subject.scheduledCoverageAmount)
          : null
        : (policies.find((p) => String(p.id) === initialPolicyId)?.name ?? "Not scheduled"),
    revert: (field) => {
      if (field === "amount") {
        setAmount(initialAmount);
        return;
      }
      setPolicyId(initialPolicyId);
      // 014 FR-012: back to unscheduled, the hidden amount leaves nothing the
      // record doesn't have; back to a schedule, an emptied amount is refilled.
      if (initialPolicyId === NOT_SCHEDULED || amount.trim() === "") setAmount(initialAmount);
    },
  });
  const requestClose = useCloseGuard(isDirty, onCancel);
  useDirtyForm({
    label: `${subject.name} (coverage)`,
    isDirty,
    submit: save,
    draft: { ...target, values },
  });

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    // Nothing differs from what is saved: Save says so and does nothing (014 FR-016).
    if (!isDirty) return;
    void save();
  }

  /** Validates and saves; resolves whether it was saved. */
  async function save(): Promise<boolean> {
    setSubmitted(true);
    if (amountError) return false;

    setSubmitting(true);
    setServerError(null);
    try {
      await onSave(
        scheduled && parsedAmount.ok && parsedAmount.dollars != null
          ? { policyId: Number(policyId), scheduledCoverageAmount: parsedAmount.dollars }
          : { policyId: null },
      );
      return true;
    } catch (e) {
      setServerError(e instanceof CommandFailure ? e.message : "Coverage couldn't be saved.");
      return false;
    } finally {
      setSubmitting(false);
    }
  }

  if (policies.length === 0) {
    return (
      <>
        <div className="hd-dialog__body">
          <p className="hd-form-note">
            You haven’t added any insurance policies yet. Add one on the Insurance page, then come
            back to schedule this {subject.noun} on it. A policy’s unscheduled coverage takes in
            what you don’t schedule, with no assignment needed.
          </p>
        </div>
        <footer className="hd-dialog__footer">
          <Button variant="secondary" onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="primary" onClick={() => goTo({ page: "insurance" })}>
            Go to Insurance
          </Button>
        </footer>
      </>
    );
  }

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {serverError && (
          <p className="hd-banner hd-banner--error" role="alert">
            {serverError}
          </p>
        )}
        <Select
          label="Policy"
          value={policyId}
          onValueChange={setPolicyId}
          options={[
            {
              value: NOT_SCHEDULED,
              label: "Not scheduled",
              detail: excluded
                ? "Uninsured: not mounted on a firearm"
                : blanket
                  ? `Unscheduled coverage of ${blanket.policyName}`
                  : "Uninsured today",
            },
            ...policies.map((p) => ({
              value: String(p.id),
              label: p.name,
              detail: `${p.insuranceCompany} · ${expiryLabel(p)}`,
            })),
          ]}
          change={changeFor("policyId")}
        />
        {!scheduled && (
          <p className="hd-form-note">
            {unscheduledNote(subject, blanket, excluded, valueNote, place)}
          </p>
        )}
        {scheduled && (
          <MoneyField
            label="Scheduled amount"
            required
            value={amount}
            onValueChange={setAmount}
            error={submitted ? amountError : undefined}
            change={changeFor("amount")}
            fieldClassName="hd-field--third"
            hint={valueNote}
          />
        )}
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={requestClose} disabled={submitting}>
          Cancel
        </Button>
        <Button
          type="submit"
          variant="primary"
          pending={submitting}
          unavailable={isDirty ? undefined : "No changes to save"}
        >
          Save coverage
        </Button>
      </footer>
    </form>
  );
}
