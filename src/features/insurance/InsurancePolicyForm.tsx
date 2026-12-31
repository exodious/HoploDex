import { useRef, useState, useEffect } from "react";
import type { FormEvent } from "react";
import {
  Button,
  Checkbox,
  ChoiceCards,
  DateField,
  formChanges,
  MoneyField,
  MultiSelect,
  TextArea,
  TextField,
  UNREADABLE,
  useCloseGuard,
} from "../../components";
import { parseDateInput } from "../../lib/dates";
import { firstRefusedField, focusFormField } from "../../lib/formFocus";
import { dollarsToInput, formatDollars, parseDollars } from "../../lib/money";
import { MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS, textLengthError } from "../../lib/textLimits";
import { CommandFailure } from "../../services/tauriClient";
import { useStorageLocations } from "../app/collectionStore";
import { LocationFormDialog } from "../locations/LocationFormDialog";
import { draftWithLocationText } from "../locations/locationDraft";
import { useSessionScope } from "../session/sessionScope";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { resumedValues, useDirtyForm, useResumedDraftTaken } from "../session/usePendingDraft";
import type { DraftTarget } from "../session/usePendingDraft";
import type { InsurancePolicy, InsurancePolicyInput } from "./types";
import "../firearms/forms.css";

export interface InsurancePolicyFormProps {
  initialValues?: InsurancePolicy;
  onSubmit: (input: InsurancePolicyInput) => Promise<void>;
  onCancel?: () => void;
}

/** The version of this form's kept drafts (003 research.md §16). Raise it when
 * `FormState` changes shape, so older drafts are only discarded. 3: where the
 * unscheduled coverage applies (029 research.md §7). */
export const FORM_VERSION = 3;

interface FormState {
  name: string;
  policyNumber: string;
  insuranceCompany: string;
  companyContact: string;
  agentName: string;
  agentContact: string;
  notes: string;
  /** "yes" while the checkbox is ticked (026 FR-013). */
  hasUnscheduled: "" | "yes";
  blanketCoverageLimit: string;
  limitPerRecord: string;
  mountedShare: "" | "separate" | "together";
  coversUnattached: "" | "covered" | "not_covered";
  /** 029 FR-007: where it applies; nothing is chosen for a new policy. */
  appliesWhere: "" | "every" | "chosen";
  /** The chosen locations' ids, as text, with "chosen". */
  locationIds: string[];
  /** Typed in "New storage location…" on top of this form, kept with its draft
   * (#491); "" when that dialog holds nothing. */
  newLocationName: string;
  newLocationNotes: string;
  effectiveStartDate: string;
  effectiveEndDate: string;
}

type Field = keyof FormState;

/** A recorded yes-or-no as its card's value, or "" when there is none. */
function choice<Y extends string, N extends string>(
  recorded: boolean | null | undefined,
  yes: Y,
  no: N,
): Y | N | "" {
  return recorded == null ? "" : recorded ? yes : no;
}

function toFormState(policy?: InsurancePolicy): FormState {
  return {
    name: policy?.name ?? "",
    policyNumber: policy?.policyNumber ?? "",
    insuranceCompany: policy?.insuranceCompany ?? "",
    companyContact: policy?.companyContact ?? "",
    agentName: policy?.agentName ?? "",
    agentContact: policy?.agentContact ?? "",
    notes: policy?.notes ?? "",
    hasUnscheduled: policy?.blanketCoverageLimit != null ? "yes" : "",
    blanketCoverageLimit: policy ? dollarsToInput(policy.blanketCoverageLimit) : "",
    limitPerRecord: policy ? dollarsToInput(policy.limitPerRecord) : "",
    mountedShare: choice(policy?.mountedAccessoriesShareLimit, "together", "separate"),
    coversUnattached: choice(policy?.coversUnattachedAccessories, "covered", "not_covered"),
    appliesWhere: choice(policy?.coversEveryStorageLocation, "every", "chosen"),
    locationIds: (policy?.storageLocationIds ?? []).map(String),
    newLocationName: "",
    newLocationNotes: "",
    effectiveStartDate: policy?.effectiveStartDate ?? "",
    effectiveEndDate: policy?.effectiveEndDate ?? "",
  };
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

/** 008 research.md §10: the free-text fields with a
 * maximum, by their label (the backend's, so the two messages match). */
const TEXT_LIMITS: readonly (readonly [Field, string, number])[] = [
  ["name", "Policy name", MAX_SHORT_TEXT_CHARS],
  ["policyNumber", "Policy number", MAX_SHORT_TEXT_CHARS],
  ["insuranceCompany", "Insurance company", MAX_SHORT_TEXT_CHARS],
  ["companyContact", "Company contact", MAX_SHORT_TEXT_CHARS],
  ["agentName", "Agent name", MAX_SHORT_TEXT_CHARS],
  ["agentContact", "Agent contact", MAX_SHORT_TEXT_CHARS],
  ["notes", "Notes", MAX_LONG_TEXT_CHARS],
];

/** The fields over their maximum. They show their message at once, not on
 * leaving the field, since text is usually pasted in. */
function lengthErrors(form: FormState): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  for (const [field, label, max] of TEXT_LIMITS) {
    const problem = textLengthError(label, form[field] as string, max);
    if (problem) errors[field] = problem;
  }
  return errors;
}

function validate(form: FormState): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  if (form.name.trim() === "") errors.name = "Give the policy a name you'll recognize.";
  if (form.policyNumber.trim() === "") errors.policyNumber = "Enter the policy number.";
  if (form.insuranceCompany.trim() === "") errors.insuranceCompany = "Enter the insurance company.";
  Object.assign(errors, lengthErrors(form));
  if (form.hasUnscheduled) Object.assign(errors, unscheduledErrors(form));

  const start = parseDateInput(form.effectiveStartDate);
  const end = parseDateInput(form.effectiveEndDate);
  if (!start.ok) errors.effectiveStartDate = start.error;
  else if (!start.iso) errors.effectiveStartDate = "Enter the date coverage starts.";
  if (!end.ok) errors.effectiveEndDate = end.error;
  else if (!end.iso) errors.effectiveEndDate = "Enter the date coverage ends.";
  else if (start.ok && start.iso && end.iso <= start.iso) {
    errors.effectiveEndDate = "The end date must be after the start date.";
  }
  return errors;
}

/** 026 FR-001, FR-002: with the box ticked all four are required. */
function unscheduledErrors(form: FormState): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  const limit = parseDollars(form.blanketCoverageLimit);
  if (!limit.ok) errors.blanketCoverageLimit = limit.error;
  else if (limit.dollars == null) {
    errors.blanketCoverageLimit = "Enter the unscheduled coverage limit.";
  }
  const each = parseDollars(form.limitPerRecord);
  if (!each.ok) errors.limitPerRecord = each.error;
  else if (each.dollars == null) {
    errors.limitPerRecord = "Enter the limit per firearm or accessory.";
  } else if (limit.ok && limit.dollars != null && each.dollars > limit.dollars) {
    errors.limitPerRecord = `This can't be more than the unscheduled coverage limit (${formatDollars(limit.dollars)}).`;
  }
  if (!form.mountedShare) {
    errors.mountedShare = "Choose how a firearm and its mounted accessories count.";
  }
  if (!form.coversUnattached) {
    errors.coversUnattached = "Choose whether accessories not mounted on a firearm are covered.";
  }
  if (!form.appliesWhere) {
    errors.appliesWhere = "Choose where the unscheduled coverage applies.";
  } else if (form.appliesWhere === "chosen" && form.locationIds.length === 0) {
    errors.locationIds = "Choose at least one location.";
  }
  return errors;
}

const UNSCHEDULED_FIELDS: readonly Field[] = [
  "blanketCoverageLimit",
  "limitPerRecord",
  "mountedShare",
  "coversUnattached",
  "appliesWhere",
  "locationIds",
];

/** What a save stores for `field` (014 FR-002, FR-003). */
function storedValue(field: Field, form: FormState): string {
  // 026 FR-013: with the box unticked, a save stores none of them.
  if (UNSCHEDULED_FIELDS.includes(field) && !form.hasUnscheduled) return "";
  // 029 FR-007: the locations only count while "only chosen" is the choice.
  if (field === "locationIds") {
    return form.appliesWhere === "chosen" ? [...form.locationIds].sort().join(",") : "";
  }
  if (field === "blanketCoverageLimit" || field === "limitPerRecord") {
    const parsed = parseDollars(form[field]);
    return parsed.ok ? String(parsed.dollars ?? "") : UNREADABLE;
  }
  if (field === "effectiveStartDate" || field === "effectiveEndDate") {
    const parsed = parseDateInput(form[field]);
    return parsed.ok ? (parsed.iso ?? "") : UNREADABLE;
  }
  return (form[field] as string).trim();
}

const FIELD_ORDER: Field[] = [
  "name",
  "policyNumber",
  "insuranceCompany",
  "hasUnscheduled",
  "blanketCoverageLimit",
  "limitPerRecord",
  "mountedShare",
  "coversUnattached",
  "appliesWhere",
  "locationIds",
  "effectiveStartDate",
  "effectiveEndDate",
  "companyContact",
  "agentName",
  "agentContact",
  "notes",
];

/** The server's names for the fields it calls something else. */
const SERVER_NAMES: Partial<Record<Field, string>> = {
  mountedShare: "mountedAccessoriesShareLimit",
  coversUnattached: "coversUnattachedAccessories",
  appliesWhere: "coversEveryStorageLocation",
  locationIds: "storageLocationIds",
};

/** What each choice's changed-field marker calls a saved value. */
const SAVED_CHOICES: Record<string, string> = {
  yes: "Ticked",
  separate: "Separate",
  together: "Together",
  covered: "Covered",
  not_covered: "Not covered",
  every: "Every location",
  chosen: "Only chosen locations",
};

/** Create/edit form for an insurance policy (001 US3, FR-027). Renders its own
 * dialog body and footer (use inside `<Dialog bare>`). */
export function InsurancePolicyForm({
  initialValues,
  onSubmit,
  onCancel,
}: InsurancePolicyFormProps) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const target: DraftTarget = {
    formVersion: FORM_VERSION,
    kind: "policy",
    mode: initialValues ? "edit" : "add",
    targetId: initialValues?.id ?? null,
  };
  // Pending changes the user resumed start as unsaved input (003 FR-039).
  const [form, setForm] = useState<FormState>(() =>
    resumedValues(scope, target, toFormState(initialValues)),
  );
  useResumedDraftTaken(target);
  const [pristine] = useState(() => toFormState(initialValues));
  const formRef = useRef<HTMLFormElement>(null);
  const [touched, setTouched] = useState<Partial<Record<Field, boolean>>>({});
  const [submitted, setSubmitted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [serverError, setServerError] = useState<CommandFailure | null>(null);
  const { locations } = useStorageLocations();
  const [addingLocation, setAddingLocation] = useState(false);
  // A resumed form reopens the dialog on top of itself (#491). After the mount,
  // so that the dialog beneath has taken its focus first.
  useEffect(() => {
    if (form.newLocationName || form.newLocationNotes) setAddingLocation(true);
    // Only as the form opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const clientErrors = validate(form);
  const overLength = lengthErrors(form);
  const errorFor = (field: Field): string | undefined =>
    overLength[field] ??
    (touched[field] || submitted
      ? (clientErrors[field] ?? serverError?.fieldErrors?.[SERVER_NAMES[field] ?? field])
      : undefined);
  // Blurring an empty field doesn't flag it; "required" errors wait for a
  // submit attempt.
  const touch = (field: Field) => () => {
    if (storedValue(field, form) !== "") setTouched((t) => ({ ...t, [field]: true }));
  };
  const bind = (field: Field) => ({
    value: form[field] as string,
    onChange: (e: { target: { value: string } }) =>
      setForm((prev) => ({ ...prev, [field]: e.target.value })),
    onBlur: touch(field),
    error: errorFor(field),
    change: changeFor(field),
  });
  const set = (field: Field) => (text: string) => setForm((prev) => ({ ...prev, [field]: text }));

  // 014 FR-002, FR-019: one comparison for the markers, Save, the quit
  // question and the pending changes kept at a lock.
  const { isDirty, changeFor } = formChanges({
    saved: pristine,
    current: form,
    fields: FIELD_ORDER,
    stored: storedValue,
    editing: initialValues != null,
    display: (field) => {
      if (field === "hasUnscheduled") return pristine.hasUnscheduled ? "Ticked" : "Not ticked";
      if (field === "mountedShare" || field === "coversUnattached" || field === "appliesWhere") {
        return SAVED_CHOICES[pristine[field]];
      }
      if (field === "locationIds") {
        return (
          pristine.locationIds
            .map((id) => locations.find((l) => String(l.id) === id)?.name)
            .filter(Boolean)
            .join(", ") || "None"
        );
      }
      return pristine[field] as string;
    },
    revert: (field) => {
      setTouched((t) => ({ ...t, [field]: false }));
      setForm((prev) => ({ ...prev, [field]: pristine[field] }));
      // 014 FR-012: back to "only chosen", the locations it had come back too.
      if (field === "appliesWhere")
        setForm((prev) => ({ ...prev, locationIds: pristine.locationIds }));
    },
  });
  const requestClose = useCloseGuard(isDirty, () => onCancel?.());

  const kept = draftWithLocationText(form);
  // Closing or quitting asks about unsaved input first (003 FR-010),
  // and a lock keeps it (003 FR-039).
  useDirtyForm({
    label: initialValues ? `${initialValues.name} (edit)` : "New insurance policy",
    isDirty,
    submit: save,
    draft: { ...target, values: kept.values },
    holdsText: kept.holdsText,
  });

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // Nothing differs from what is saved: Save says so and does nothing (014 FR-016).
    if (initialValues && !isDirty) return;
    void save();
  }

  /** Validates and saves; resolves whether it was saved. */
  async function save(): Promise<boolean> {
    setSubmitted(true);
    const firstInvalid = FIELD_ORDER.find((field) => clientErrors[field]);
    if (firstInvalid) {
      focusFormField(formRef.current, firstInvalid);
      return false;
    }

    const dollars = (text: string) => {
      const parsed = parseDollars(text);
      return parsed.ok ? parsed.dollars : null;
    };
    const unscheduled = form.hasUnscheduled !== "";
    const input: InsurancePolicyInput = {
      name: form.name.trim(),
      policyNumber: form.policyNumber.trim(),
      insuranceCompany: form.insuranceCompany.trim(),
      companyContact: blankToNull(form.companyContact),
      agentName: blankToNull(form.agentName),
      agentContact: blankToNull(form.agentContact),
      notes: blankToNull(form.notes),
      // Unticked, it is a schedule-only policy (001 FR-036, 026 FR-013).
      blanketCoverageLimit: unscheduled ? dollars(form.blanketCoverageLimit) : null,
      limitPerRecord: unscheduled ? dollars(form.limitPerRecord) : null,
      mountedAccessoriesShareLimit: unscheduled ? form.mountedShare === "together" : null,
      coversUnattachedAccessories: unscheduled ? form.coversUnattached === "covered" : null,
      // 029 FR-007: where it applies, and the locations only when chosen.
      coversEveryStorageLocation: unscheduled ? form.appliesWhere === "every" : null,
      storageLocationIds:
        unscheduled && form.appliesWhere === "chosen" ? form.locationIds.map(Number) : [],
      effectiveStartDate: (parseDateInput(form.effectiveStartDate) as { iso: string }).iso,
      effectiveEndDate: (parseDateInput(form.effectiveEndDate) as { iso: string }).iso,
    };

    setSubmitting(true);
    setServerError(null);
    try {
      await onSubmit(input);
      return true;
    } catch (error) {
      if (error instanceof CommandFailure) {
        setServerError(error);
        // A field the backend refused (009 FR-008: a duplicate name) takes the
        // focus, as a field the form's own check refused does.
        const refused = firstRefusedField(FIELD_ORDER, error.fieldErrors, SERVER_NAMES);
        if (refused) focusFormField(formRef.current, refused);
        return false;
      }
      throw error;
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <form ref={formRef} className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body">
        {serverError && !serverError.fieldErrors && (
          <p className="hd-banner hd-banner--error hd-form-banner" role="alert">
            {serverError.message}
          </p>
        )}

        <section className="hd-form-section" aria-labelledby="pf-policy">
          <h3 className="hd-form-section__title" id="pf-policy">
            Policy
          </h3>
          <div className="hd-form-grid hd-form-grid--2">
            <div data-field="name">
              <TextField
                label="Policy name"
                required
                placeholder="e.g. Homeowner's firearms rider"
                hint="Each policy needs its own name."
                autoFocus={!initialValues}
                {...bind("name")}
              />
            </div>
            <div data-field="policyNumber">
              <TextField
                label="Policy number"
                required
                className="hd-serial"
                {...bind("policyNumber")}
              />
            </div>
            <div data-field="insuranceCompany">
              <TextField label="Insurance company" required {...bind("insuranceCompany")} />
            </div>
          </div>
        </section>

        <section className="hd-form-section" aria-labelledby="pf-unscheduled">
          <h3 className="hd-form-section__title" id="pf-unscheduled">
            Unscheduled coverage
          </h3>
          <div data-field="hasUnscheduled">
            <Checkbox
              label="This policy has unscheduled coverage"
              checked={form.hasUnscheduled === "yes"}
              onCheckedChange={(on) =>
                setForm((prev) => ({ ...prev, hasUnscheduled: on ? "yes" : "" }))
              }
              change={changeFor("hasUnscheduled")}
              hint="Covers firearms and accessories that aren't scheduled. Leave off for a policy that covers only what is scheduled on it."
            />
          </div>
          {form.hasUnscheduled && (
            <>
              <div data-field="blanketCoverageLimit">
                <MoneyField
                  label="Unscheduled coverage limit"
                  required
                  value={form.blanketCoverageLimit}
                  onValueChange={set("blanketCoverageLimit")}
                  onBlur={touch("blanketCoverageLimit")}
                  error={errorFor("blanketCoverageLimit")}
                  change={changeFor("blanketCoverageLimit")}
                  fieldClassName="hd-field--quarter"
                  hint="Shared by every firearm and accessory not scheduled individually, while the policy is in force."
                />
              </div>
              <div data-field="limitPerRecord">
                <MoneyField
                  label="Limit per firearm or accessory"
                  required
                  value={form.limitPerRecord}
                  onValueChange={set("limitPerRecord")}
                  onBlur={touch("limitPerRecord")}
                  error={errorFor("limitPerRecord")}
                  change={changeFor("limitPerRecord")}
                  fieldClassName="hd-field--quarter"
                  hint="The most this policy pays for each unscheduled firearm or accessory."
                />
              </div>
              <div data-field="mountedShare">
                <ChoiceCards<"separate" | "together">
                  label="How a firearm and its mounted accessories count"
                  required
                  value={form.mountedShare}
                  onChange={(mountedShare) => setForm((prev) => ({ ...prev, mountedShare }))}
                  options={[
                    {
                      value: "separate",
                      label: "Separate",
                      description: "Each has its own limit.",
                    },
                    { value: "together", label: "Together", description: "They share one limit." },
                  ]}
                  error={errorFor("mountedShare")}
                  change={changeFor("mountedShare")}
                />
              </div>
              <div data-field="coversUnattached">
                <ChoiceCards<"covered" | "not_covered">
                  label="Accessories not mounted on a firearm"
                  required
                  value={form.coversUnattached}
                  onChange={(coversUnattached) =>
                    setForm((prev) => ({ ...prev, coversUnattached }))
                  }
                  options={[
                    {
                      value: "covered",
                      label: "Covered",
                      description: "The policy covers them too.",
                    },
                    {
                      value: "not_covered",
                      label: "Not covered",
                      description: "Covered only while mounted.",
                    },
                  ]}
                  error={errorFor("coversUnattached")}
                  change={changeFor("coversUnattached")}
                />
              </div>
              <div data-field="appliesWhere">
                <ChoiceCards<"every" | "chosen">
                  label="Where it applies"
                  required
                  value={form.appliesWhere}
                  onChange={(appliesWhere) => setForm((prev) => ({ ...prev, appliesWhere }))}
                  options={[
                    {
                      value: "every",
                      label: "Every location",
                      description: "Records with no storage location too.",
                    },
                    {
                      value: "chosen",
                      label: "Only chosen locations",
                      description: "Only what is kept there.",
                    },
                  ]}
                  error={errorFor("appliesWhere")}
                  change={changeFor("appliesWhere")}
                />
              </div>
              {form.appliesWhere === "chosen" && (
                <div data-field="locationIds">
                  <MultiSelect
                    label="Locations"
                    required
                    noun="locations"
                    values={form.locationIds}
                    onValuesChange={(locationIds) => setForm((prev) => ({ ...prev, locationIds }))}
                    options={locations.map((l) => ({ value: String(l.id), label: l.name }))}
                    placeholder="Choose locations"
                    emptyText="No storage locations yet."
                    action={{
                      label: "New storage location…",
                      onSelect: () => setAddingLocation(true),
                    }}
                    error={errorFor("locationIds")}
                    change={changeFor("locationIds")}
                  />
                </div>
              )}
            </>
          )}
        </section>

        <section className="hd-form-section" aria-labelledby="pf-term">
          <h3 className="hd-form-section__title" id="pf-term">
            Term
          </h3>
          <div className="hd-form-grid hd-form-grid--4">
            <div data-field="effectiveStartDate">
              <DateField
                label="Coverage starts"
                required
                value={form.effectiveStartDate}
                onValueChange={set("effectiveStartDate")}
                onBlur={touch("effectiveStartDate")}
                error={errorFor("effectiveStartDate")}
                change={changeFor("effectiveStartDate")}
              />
            </div>
            <div data-field="effectiveEndDate">
              <DateField
                label="Coverage ends"
                required
                value={form.effectiveEndDate}
                onValueChange={set("effectiveEndDate")}
                onBlur={touch("effectiveEndDate")}
                error={errorFor("effectiveEndDate")}
                change={changeFor("effectiveEndDate")}
                hint="You'll be warned 30 days before this date."
              />
            </div>
          </div>
        </section>

        <section className="hd-form-section" aria-labelledby="pf-contacts">
          <h3 className="hd-form-section__title" id="pf-contacts">
            Contacts
          </h3>
          <div className="hd-form-grid hd-form-grid--2">
            <div data-field="companyContact">
              <TextField
                label="Company contact"
                placeholder="Claims phone, email, or address"
                {...bind("companyContact")}
              />
            </div>
          </div>
          <div className="hd-form-grid hd-form-grid--2">
            <div data-field="agentName">
              <TextField label="Agent name" {...bind("agentName")} />
            </div>
            <div data-field="agentContact">
              <TextField
                label="Agent contact"
                placeholder="Phone or email"
                {...bind("agentContact")}
              />
            </div>
          </div>
        </section>

        <section className="hd-form-section" aria-labelledby="pf-notes">
          <h3 className="hd-form-section__title" id="pf-notes">
            Other details
          </h3>
          <div data-field="notes">
            <TextArea
              label="Notes"
              hint="Renewal reminders, endorsements, where the paperwork is kept — anything worth recording."
              rows={4}
              value={form.notes}
              onChange={(e) => setForm((prev) => ({ ...prev, notes: e.target.value }))}
              error={errorFor("notes")}
              change={changeFor("notes")}
              limit={MAX_LONG_TEXT_CHARS}
            />
          </div>
        </section>
      </div>

      <LocationFormDialog
        open={addingLocation}
        onOpenChange={setAddingLocation}
        kept={{
          name: form.newLocationName,
          notes: form.newLocationNotes,
          onChange: (newLocationName, newLocationNotes) =>
            setForm((prev) => ({ ...prev, newLocationName, newLocationNotes })),
        }}
        onSaved={(saved) =>
          setForm((prev) => ({
            ...prev,
            locationIds: [...new Set([...prev.locationIds, String(saved.id)])],
          }))
        }
      />
      <footer className="hd-dialog__footer">
        <p className="hd-dialog__footer-note">
          <span aria-hidden className="hd-required-mark">
            *
          </span>{" "}
          Required
        </p>
        {onCancel && (
          <Button variant="secondary" onClick={requestClose} disabled={submitting}>
            Cancel
          </Button>
        )}
        <Button
          type="submit"
          variant="primary"
          pending={submitting}
          unavailable={initialValues && !isDirty ? "No changes to save" : undefined}
        >
          {initialValues ? "Save changes" : "Add policy"}
        </Button>
      </footer>
    </form>
  );
}
