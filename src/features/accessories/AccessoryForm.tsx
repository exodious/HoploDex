import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import { flushSync } from "react-dom";
import {
  Button,
  DateField,
  formChanges,
  MoneyField,
  Select,
  TextArea,
  TextField,
  UNREADABLE,
  useCloseGuard,
} from "../../components";
import { futureDateError, parseDateInput, todayIso } from "../../lib/dates";
import { firstRefusedField, focusFormField } from "../../lib/formFocus";
import { dollarsToInput, parseDollars } from "../../lib/money";
import { MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS, textLengthError } from "../../lib/textLimits";
import { CommandFailure } from "../../services/tauriClient";
import {
  NO_STORAGE_LOCATIONS,
  useAccessoryKinds,
  useStorageLocations,
} from "../app/collectionStore";
import { LocationSelect } from "../locations/LocationSelect";
import { draftWithLocationText } from "../locations/locationDraft";
import { useHostLocation, useLocationName } from "../locations/useHostLocation";
import { caliberGuessed, caliberHint, caliberReducer } from "../firearms/caliberDerivation";
import { CaliberSuggestion, GuessTag } from "../firearms/CaliberMarks";
import type { CaliberAction, CaliberMode, CaliberState } from "../firearms/caliberDerivation";
import { EntryField } from "../firearms/EntryField";
import { controlCharacterError, entryTextError, snapNote } from "../firearms/entryText";
import { settleEntry } from "../firearms/firearmsService";
import {
  ACQUISITION_FROM_HINTS,
  ACQUISITION_TYPE_OPTIONS,
  acquisitionTypeLabel,
} from "../firearms/types";
import type { AcquisitionType, DerivedCaliber } from "../firearms/types";
import "../firearms/forms.css";
import { MountChooser } from "../mounts/MountChooser";
import { MountedEditor } from "../mounts/MountedEditor";
import {
  NO_MOUNTED_CHANGES,
  mountChangesInput,
  readMountedChanges,
  resumeMountedChanges,
  storedMounted,
} from "../mounts/mountedChanges";
import type { MountedChanges } from "../mounts/mountedChanges";
import type { MountChange } from "../mounts/mountsService";
import { recordKey } from "../mounts/recordKey";
import { accessoryNameText, recordNameText } from "../mounts/recordNames";
import type { MountDetail, RecordLabel } from "../mounts/types";
import { reviewDateErrors, valueDateFor } from "../review/valueDate";
import { useSessionScope } from "../session/sessionScope";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { resumedValues, useDirtyForm, useResumedDraftTaken } from "../session/usePendingDraft";
import type { DraftTarget } from "../session/usePendingDraft";
import type { Accessory, AccessoryInput } from "./types";

// 006 contracts/ui-accessories.md §3 (006 FR-001 to FR-005,
// FR-027): the accessory form, laid out as the firearm form is.

export interface AccessoryFormProps {
  /** Present in edit mode; omitted when creating a new record. `mount` is
   * the record's `get_accessory` detail: the form shows `mount.chain[0]`, its
   * direct host, as Mounted on (006 FR-010). */
  initialValues?: Accessory & { mount?: MountDetail };
  /** The record whose "Mount > New accessory…" opened the form
   * (006 contracts/ui-accessories.md §5): Mounted on starts as this, and can be changed
   * or cleared. */
  presetMountedOn?: RecordLabel;
  onSubmit: (input: AccessoryInput, mountChanges?: MountChange[]) => Promise<void>;
  onCancel?: () => void;
  /** "mounted": opens at the Mounted list (014 FR-028). */
  focusField?: "mounted";
}

/** The version of this form's kept drafts (specs/003 research.md §16). Raise
 * it when `FormState` changes shape, so older drafts are only discarded. 2: the
 * Mounted list's changes (014 research.md §8). 3: Value updated and Last
 * verified (023 research.md §9). 4: the storage location (029 research.md §7). */
export const FORM_VERSION = 4;

/** The How acquired drop-down's value for a blank choice, which the select
 * can't hold as "". */
const NOT_RECORDED = "none";

/** 006 FR-002: shown under Kind. */
const KIND_HINT = "A suppressor is recorded as a firearm.";

/** 006 FR-005: shown under Estimated value. */
const VALUE_HINT =
  "The value of this accessory as a whole, everything it describes included. Leave out any firearm or accessory recorded separately, such as one mounted on it.";

/** Under Kind when `list_accessory_kinds` failed: it has nothing to offer,
 * and the user should know why rather than see an empty choice. */
const KIND_LIST_FAILED =
  "The list of kinds couldn't be loaded, so none can be chosen. Restart HoploDex to try again.";

/** The fields with suggestions and snapping (006 FR-003: the same entry commands
 * as the firearm form's). */
type AccessoryEntryField = "make" | "model" | "cartridge" | "caliber" | "acquisitionSource";

interface FormState {
  /** A kind id; "" is none chosen. */
  accessoryKindId: string;
  make: string;
  model: string;
  caliber: string;
  /** The caliber's state beside its text (specs/004 research.md §8), as
   * strings so a kept draft carries them; "" is none. */
  caliberMode: CaliberMode;
  caliberSource: "" | DerivedCaliber["source"];
  caliberSuggestion: string;
  caliberPrompt: string;
  cartridge: string;
  serialNumber: string;
  /** 006 FR-010: the record it is mounted on, as the
   * chooser names it; `null` is not mounted. */
  mountedOn: RecordLabel | null;
  /** 029 FR-004: a location id, "" for none. Ignored on save while the accessory
   * is mounted, which shows its host's location instead. */
  storageLocationId: string;
  /** Typed in "New storage location…" on top of this form, kept with its draft
   * (#491); "" when that dialog holds nothing. */
  newLocationName: string;
  newLocationNotes: string;
  notes: string;
  estimatedValue: string;
  /** 023 FR-004, FR-009: as FirearmForm's. */
  valueUpdatedOn: string;
  /** 023 research.md §9: Value updated follows the amount until it is edited. */
  valueDateEdited: boolean;
  verifiedOn: string;
  /** "" is not recorded (027 FR-001). */
  acquisitionType: AcquisitionType | "";
  acquisitionSource: string;
  acquisitionDate: string;
  acquisitionPrice: string;
  /** 014 FR-024: the Mounted list's changes, saved with the record. */
  mounted: MountedChanges;
}

type Field = keyof FormState;

function toFormState(
  accessory?: AccessoryFormProps["initialValues"],
  preset?: RecordLabel,
): FormState {
  return {
    accessoryKindId: accessory ? String(accessory.accessoryKindId) : "",
    make: accessory?.make ?? "",
    model: accessory?.model ?? "",
    caliber: accessory?.caliber ?? "",
    // specs/004 FR-006: a saved record's caliber counts as already edited.
    caliberMode: accessory ? "edited" : "derived",
    caliberSource: "",
    caliberSuggestion: "",
    caliberPrompt: "",
    cartridge: accessory?.cartridge ?? "",
    serialNumber: accessory?.serialNumber ?? "",
    storageLocationId:
      accessory?.storageLocationId == null ? "" : String(accessory.storageLocationId),
    newLocationName: "",
    newLocationNotes: "",
    mountedOn: accessory
      ? accessory.mountedOn
        ? (accessory.mount?.chain[0] ?? null)
        : null
      : (preset ?? null),
    notes: accessory?.notes ?? "",
    estimatedValue: dollarsToInput(accessory?.estimatedValue ?? null),
    valueUpdatedOn: accessory?.valueUpdatedOn ?? "",
    valueDateEdited: false,
    verifiedOn: accessory?.verifiedOn ?? "",
    acquisitionType: accessory?.acquisitionType ?? "",
    acquisitionSource: accessory?.acquisitionSource ?? "",
    acquisitionDate: accessory?.acquisitionDate ?? "",
    acquisitionPrice: dollarsToInput(accessory?.acquisitionPrice ?? null),
    mounted: NO_MOUNTED_CHANGES,
  };
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

/** 008 research.md §10: the free-text fields with a
 * maximum, by their label (the backend's, so the two messages match). */
const TEXT_LIMITS: readonly (readonly [Field, string, number])[] = [
  ["serialNumber", "Serial number", MAX_SHORT_TEXT_CHARS],
  ["acquisitionSource", "Acquired from", MAX_SHORT_TEXT_CHARS],
  ["notes", "Notes", MAX_LONG_TEXT_CHARS],
];

/** The fields over their maximum. They show their message at once, not on
 * leaving the field, since text is usually pasted in. */
function lengthErrors(form: FormState): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  for (const [field, label, max] of TEXT_LIMITS) {
    const problem = textLengthError(label, String(form[field]), max);
    if (problem) errors[field] = problem;
  }
  return errors;
}

/** Client-side mirror of the backend's validation, so the user gets
 * immediate feedback instead of a round-trip error. */
function validate(form: FormState, saved: FormState): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  if (form.accessoryKindId === "") errors.accessoryKindId = "Choose a kind.";
  // 006 FR-001: required, as a firearm's, so the accessory has a name of its own.
  if (form.make.trim() === "") errors.make = "Enter the make.";
  if (form.model.trim() === "") errors.model = "Enter the model.";
  for (const [field, label] of [
    ["make", "Make"],
    ["model", "Model"],
    ["cartridge", "Cartridge"],
    ["caliber", "Caliber"],
  ] as const) {
    const problem = entryTextError(label, form[field]);
    if (problem) errors[field] = problem;
  }
  // 027 FR-011: only a changed value, so a saved one with a control character
  // doesn't block other edits.
  if (form.acquisitionSource.trim() !== saved.acquisitionSource.trim()) {
    const problem = controlCharacterError("Acquired from", form.acquisitionSource);
    if (problem) errors.acquisitionSource = problem;
  }
  Object.assign(errors, lengthErrors(form));
  for (const field of ["estimatedValue", "acquisitionPrice"] as const) {
    const parsed = parseDollars(form[field]);
    if (!parsed.ok) errors[field] = parsed.error;
  }
  Object.assign(errors, reviewDateErrors(form, saved));
  const acquired = parseDateInput(form.acquisitionDate);
  if (!acquired.ok) errors.acquisitionDate = acquired.error;
  else {
    const future = futureDateError(acquired.iso, "Acquisition date");
    if (future) errors.acquisitionDate = future;
  }
  return errors;
}

function dollars(text: string): number | null {
  const parsed = parseDollars(text);
  return parsed.ok ? parsed.dollars : null;
}

function isoDate(text: string): string | null {
  const parsed = parseDateInput(text);
  return parsed.ok ? parsed.iso : null;
}

/** Order used to focus the first invalid field after a failed submit. */
const FIELD_ORDER: Field[] = [
  "accessoryKindId",
  "make",
  "model",
  "cartridge",
  "caliber",
  "serialNumber",
  "mountedOn",
  "mounted",
  "storageLocationId",
  "estimatedValue",
  "valueUpdatedOn",
  "verifiedOn",
  "acquisitionType",
  "acquisitionSource",
  "acquisitionDate",
  "acquisitionPrice",
  "notes",
];

/** What a save stores for `field` (014 FR-002, FR-003, FR-005). */
function storedValue(field: Field, form: FormState, disposed: boolean): string {
  switch (field) {
    case "mountedOn":
      return disposed || !form.mountedOn ? "" : recordKey(form.mountedOn.record);
    case "mounted":
      return disposed ? "" : storedMounted(form.mounted);
    case "estimatedValue":
    case "acquisitionPrice": {
      const parsed = parseDollars(form[field]);
      return parsed.ok ? String(parsed.dollars ?? "") : UNREADABLE;
    }
    case "acquisitionDate":
    case "valueUpdatedOn":
    case "verifiedOn": {
      const parsed = parseDateInput(form[field]);
      return parsed.ok ? (parsed.iso ?? "") : UNREADABLE;
    }
    default:
      return String(form[field] ?? "").trim();
  }
}

function isEntryField(name: string | undefined): name is AccessoryEntryField {
  return (
    name === "make" ||
    name === "model" ||
    name === "cartridge" ||
    name === "caliber" ||
    name === "acquisitionSource"
  );
}

/** Create/edit form for an accessory's record (006 US1). Insurance coverage and
 * the disposition are set from the record's own panel and dialogs, so a save
 * here carries them over unchanged. Renders its own dialog body and footer
 * (use inside `<Dialog bare>`). */
export function AccessoryForm({
  initialValues,
  presetMountedOn,
  onSubmit,
  onCancel,
  focusField,
}: AccessoryFormProps) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const kinds = useAccessoryKinds();
  const target: DraftTarget = {
    formVersion: FORM_VERSION,
    kind: "accessory",
    mode: initialValues ? "edit" : "add",
    targetId: initialValues?.id ?? null,
  };
  // 014 FR-024: what is mounted directly on the record, as saved.
  const [savedMounted] = useState(() =>
    (initialValues?.mount?.mounted ?? [])
      .filter((entry) => entry.depth <= 1)
      .map((entry) => entry.label),
  );
  // Pending changes the user resumed start as unsaved input (specs/003 FR-039).
  const [form, setForm] = useState<FormState>(() => {
    const resumed = resumedValues(scope, target, toFormState(initialValues, presetMountedOn));
    // A kept draft comes from the database: its list is read, never trusted,
    // and keeps only what still changes something (014 FR-020).
    const mounted = resumeMountedChanges(
      readMountedChanges(resumed.mounted),
      savedMounted,
      initialValues ? { kind: "accessory", id: initialValues.id } : null,
    );
    return { ...resumed, mounted };
  });
  useEffect(() => {
    if (focusField !== "mounted") return;
    // From the record page's "Change what's mounted…" (014 FR-028).
    const field = document.getElementById("af-mounted-add");
    field?.focus({ preventScroll: true });
    field?.scrollIntoView?.({ block: "center" });
  }, [focusField]);
  useResumedDraftTaken(target);
  const [pristine] = useState(() => toFormState(initialValues, presetMountedOn));
  // 029 FR-004: the storage location, which a mounted accessory takes from its host.
  const { locations } = useStorageLocations();
  const locationName = useLocationName();
  const mountedLocation = useHostLocation(
    initialValues?.status === "disposed" ? null : (form.mountedOn?.record ?? null),
  );
  const formLocation = form.storageLocationId === "" ? null : Number(form.storageLocationId);
  // A resumed draft's location that no longer exists goes back to the saved
  // one (014 FR-020; 029 research.md §7).
  useEffect(() => {
    if (
      // Not before the list is read: a resumed form opens ahead of it (#491).
      locations !== NO_STORAGE_LOCATIONS.locations &&
      form.storageLocationId !== "" &&
      !locations.some((location) => String(location.id) === form.storageLocationId)
    ) {
      setForm((prev) => ({ ...prev, storageLocationId: pristine.storageLocationId }));
    }
    // When the locations change; the form's own choice is checked then.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [locations]);
  function updateAmount(text: string) {
    setForm((prev) => ({
      ...prev,
      estimatedValue: text,
      valueUpdatedOn: prev.valueDateEdited
        ? prev.valueUpdatedOn
        : valueDateFor(text, pristine.estimatedValue, pristine.valueUpdatedOn),
    }));
  }
  // The latest form, for a settle response to check the field still holds
  // what was sent.
  const latestForm = useRef(form);
  latestForm.current = form;
  // What each entry field was last settled to (a saved value counts as
  // settled, specs/004 FR-014), the cartridge and caliber it derived, and
  // the settles still in flight.
  const lastSettled = useRef<Record<AccessoryEntryField, string>>({
    make: (initialValues?.make ?? "").trim(),
    model: (initialValues?.model ?? "").trim(),
    cartridge: (initialValues?.cartridge ?? "").trim(),
    caliber: (initialValues?.caliber ?? "").trim(),
    acquisitionSource: (initialValues?.acquisitionSource ?? "").trim(),
  });
  const derivedFrom = useRef<CaliberState["derivedFrom"]>(null);
  const settling = useRef(new Set<Promise<boolean>>());
  // specs/004 contracts/ui-entry.md §2: the note under a field that was
  // snapped, until the field is edited again.
  const [entryNotes, setEntryNotes] = useState<Partial<Record<AccessoryEntryField, string>>>({});
  const [touched, setTouched] = useState<Partial<Record<Field, boolean>>>({});
  const [submitted, setSubmitted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [serverError, setServerError] = useState<CommandFailure | null>(null);
  const formRef = useRef<HTMLFormElement>(null);

  const clientErrors = validate(form, pristine);
  const overLength = lengthErrors(form);
  const errorFor = (field: Field): string | undefined =>
    overLength[field] ??
    (touched[field] || submitted
      ? (clientErrors[field] ?? serverError?.fieldErrors?.[field])
      : undefined);
  // Blurring an empty field doesn't flag it; "required" errors wait for a
  // submit attempt, so tabbing through the form isn't a wall of red.
  const touch = (field: Field) => () => {
    if (String(form[field]).trim() !== "") setTouched((t) => ({ ...t, [field]: true }));
  };

  function update<K extends Field>(key: K, value: FormState[K]) {
    setForm((prev) => ({ ...prev, [key]: value }));
  }

  /** Runs the caliber reducer (specs/004 research.md §8) over the form's
   * caliber fields; an accessory always derives its caliber from the
   * cartridge. `derivedFrom` is set before a cartridge action. */
  function withCaliber(prev: FormState, action: CaliberAction): FormState {
    const next = caliberReducer(
      {
        caliber: prev.caliber,
        mode: prev.caliberMode,
        source: prev.caliberSource || null,
        suggestion: prev.caliberSuggestion || null,
        prompt: prev.caliberPrompt || null,
        derivedFrom: derivedFrom.current,
      },
      action,
      true,
    );
    return {
      ...prev,
      caliber: next.caliber,
      caliberMode: next.mode,
      caliberSource: next.source ?? "",
      caliberSuggestion: next.suggestion ?? "",
      caliberPrompt: next.prompt ?? "",
    };
  }

  function applyCaliber(action: CaliberAction) {
    setForm((prev) => withCaliber(prev, action));
  }

  /** specs/004 contracts/ui-entry.md §2–§3: settles an entry field,
   * when it was left or a suggestion was picked. Only text that changed since
   * it was last settled and, editing, differs from the saved value is sent
   * (004 FR-014); the answer is applied only if the field still holds what was
   * sent. Resolves whether the value was changed by snapping. A cartridge
   * also gets the caliber it derives. */
  function settle(field: AccessoryEntryField): Promise<boolean> {
    const text = latestForm.current[field];
    const trimmed = text.trim();
    if (trimmed === lastSettled.current[field]) return Promise.resolve(false);
    const previous = lastSettled.current[field];
    lastSettled.current[field] = trimmed;
    if (trimmed === "" || (initialValues && trimmed === (initialValues[field] ?? "").trim())) {
      // Cleared, or typed back to the saved value (never settled): a derived
      // caliber empties, an edited one loses its suggestion.
      if (field === "cartridge") {
        derivedFrom.current = null;
        if (trimmed === "" || latestForm.current.caliberMode === "edited") {
          applyCaliber({ type: "cartridgeCleared" });
        }
      }
      return Promise.resolve(false);
    }
    const run = (async () => {
      let settled;
      try {
        settled = await settleEntry(scope, field, text);
      } catch {
        // Only guidance: saving still checks the field. Leaving it again
        // tries once more.
        lastSettled.current[field] = previous;
        return false;
      }
      if (latestForm.current[field] !== text) return false;
      if (field === "cartridge") {
        derivedFrom.current = { cartridge: settled.value, derived: settled.derivedCaliber };
        applyCaliber({
          type: "cartridgeSettled",
          cartridge: settled.value,
          derived: settled.derivedCaliber,
        });
      }
      if (settled.changedBy === null) return false;
      lastSettled.current[field] = settled.value.trim();
      const note = snapNote(settled.changedBy, settled.value);
      flushSync(() => {
        setEntryNotes((notes) => ({ ...notes, [field]: note }));
        if (field === "caliber") {
          applyCaliber({ type: "caliberTyped", caliber: settled.value });
        } else {
          update(field, settled.value);
        }
      });
      return true;
    })();
    settling.current.add(run);
    void run.finally(() => settling.current.delete(run));
    return run;
  }

  /** The user typed in an entry field: its note goes. */
  function editEntry(field: AccessoryEntryField, text: string) {
    setEntryNotes((notes) => (notes[field] ? { ...notes, [field]: undefined } : notes));
    if (field === "caliber") applyCaliber({ type: "caliberTyped", caliber: text });
    else update(field, text);
  }

  /** The user picked a suggestion: the field takes it and settles at once. */
  function pickEntry(field: AccessoryEntryField, value: string) {
    flushSync(() => editEntry(field, value));
    void settle(field);
  }

  function leaveEntry(field: AccessoryEntryField) {
    touch(field)();
    if (field === "caliber") applyCaliber({ type: "caliberLeft" });
    void settle(field);
  }

  const caliberState: CaliberState = {
    caliber: form.caliber,
    mode: form.caliberMode,
    source: form.caliberSource || null,
    suggestion: form.caliberSuggestion || null,
    prompt: form.caliberPrompt || null,
    derivedFrom: null,
  };

  // 006 FR-002: the offered kinds in list order, plus the record's own when it
  // is no longer offered.
  const ownKindId = initialValues?.accessoryKindId;
  const kindOptions = kinds.kinds
    .filter((kind) => kind.offered || kind.id === ownKindId)
    .map((kind) => ({ value: String(kind.id), label: kind.name }));
  const kindHint =
    kinds.failed && !errorFor("accessoryKindId") ? `${KIND_HINT} ${KIND_LIST_FAILED}` : KIND_HINT;

  // Closing or quitting asks about unsaved input first (003 FR-010),
  // and a lock keeps it (003 FR-039), labeled with the accessory's name (006 FR-027).
  const ownKindName = kinds.kinds.find((kind) => kind.id === ownKindId)?.name ?? "Accessory";
  // 014 FR-002, FR-019: one comparison for the markers, Save, the quit
  // question and the pending changes kept at a lock.
  const disposed = initialValues?.status === "disposed";
  const { isDirty, changeFor } = formChanges({
    saved: pristine,
    current: form,
    fields: FIELD_ORDER,
    stored: (field, state) => storedValue(field, state, disposed),
    editing: initialValues != null,
    display: (field) => {
      if (field === "accessoryKindId")
        return kinds.kinds.find((kind) => String(kind.id) === pristine.accessoryKindId)?.name;
      if (field === "acquisitionType")
        return acquisitionTypeLabel(pristine.acquisitionType || null) ?? "Not recorded";
      if (field === "mountedOn")
        return pristine.mountedOn ? recordNameText(pristine.mountedOn) : "Not mounted";
      if (field === "storageLocationId")
        return locationName(
          pristine.storageLocationId === "" ? null : Number(pristine.storageLocationId),
        );
      return String(pristine[field] ?? "");
    },
    revert: (field) => {
      setTouched((t) => ({ ...t, [field]: false }));
      if (isEntryField(field)) {
        lastSettled.current[field] = String(pristine[field]).trim();
        setEntryNotes((notes) => ({ ...notes, [field]: undefined }));
      }
      if (field === "cartridge") derivedFrom.current = null;
      if (field === "estimatedValue") {
        updateAmount(pristine.estimatedValue);
        return;
      }
      if (field === "valueUpdatedOn") {
        setForm((prev) => ({
          ...prev,
          valueUpdatedOn: valueDateFor(
            prev.estimatedValue,
            pristine.estimatedValue,
            pristine.valueUpdatedOn,
          ),
          valueDateEdited: false,
        }));
        return;
      }
      setForm((prev) => ({
        ...prev,
        [field]: pristine[field],
        ...(field === "caliber"
          ? {
              caliberMode: pristine.caliberMode,
              caliberSource: pristine.caliberSource,
            }
          : {}),
        ...(field === "cartridge" || field === "caliber"
          ? { caliberSuggestion: "", caliberPrompt: "" }
          : {}),
      }));
    },
  });
  const requestClose = useCloseGuard(isDirty, () => onCancel?.());
  const kept = draftWithLocationText(form);
  useDirtyForm({
    label: initialValues
      ? `${accessoryNameText(initialValues.make, initialValues.model, ownKindName)} (edit)`
      : "New accessory",
    isDirty,
    submit: save,
    draft: { ...target, values: kept.values },
    holdsText: kept.holdsText,
  });

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    // Nothing differs from what is saved: Save says so and does nothing (014 FR-016).
    if (initialValues && !isDirty) return;
    void save();
  }

  /** Validates and saves; resolves whether it was saved. */
  async function save(): Promise<boolean> {
    // specs/004 contracts/ui-entry.md §2: wait for any settle in flight, then
    // settle the field that has focus (Enter pressed inside it). If that
    // changes its value the note shows and nothing is saved: the user reviews
    // the change, then saves again.
    if (settling.current.size > 0) await Promise.all([...settling.current]);
    const focused = formRef.current?.contains(document.activeElement)
      ? document.activeElement?.closest<HTMLElement>("[data-field]")?.dataset.field
      : undefined;
    if (isEntryField(focused) && (await settle(focused))) return false;

    // What the form holds now, after any settle above changed it.
    const form = latestForm.current;
    const clientErrors = validate(form, pristine);
    setSubmitted(true);
    const firstInvalid = FIELD_ORDER.find((field) => clientErrors[field]);
    if (firstInvalid) {
      focusFormField(formRef.current, firstInvalid);
      return false;
    }

    // Status, disposition and coverage are the record page's and its
    // dialogs' to change, so a save here keeps what the record has.
    const input: AccessoryInput = {
      storageLocationId: form.storageLocationId === "" ? null : Number(form.storageLocationId),
      accessoryKindId: Number(form.accessoryKindId),
      make: form.make.trim(),
      model: form.model.trim(),
      serialNumber: blankToNull(form.serialNumber),
      caliber: blankToNull(form.caliber),
      cartridge: blankToNull(form.cartridge),
      notes: blankToNull(form.notes),
      status: initialValues?.status ?? "active",
      estimatedValue: dollars(form.estimatedValue),
      valueUpdatedOn: isoDate(form.valueUpdatedOn),
      verifiedOn: isoDate(form.verifiedOn),
      acquisitionType: form.acquisitionType || null,
      acquisitionSource: blankToNull(form.acquisitionSource),
      acquisitionDate: isoDate(form.acquisitionDate),
      acquisitionPrice: dollars(form.acquisitionPrice),
      dispositionType: initialValues?.dispositionType ?? null,
      dispositionRecipient: initialValues?.dispositionRecipient ?? null,
      dispositionDate: initialValues?.dispositionDate ?? null,
      dispositionPrice: initialValues?.dispositionPrice ?? null,
      insurancePolicyId: initialValues?.insurancePolicyId ?? null,
      scheduledCoverageAmount: initialValues?.scheduledCoverageAmount ?? null,
      // A disposed record is never mounted (006 FR-014).
      mountedOn: initialValues?.status === "disposed" ? null : (form.mountedOn?.record ?? null),
    };
    return submitInput(input);
  }

  async function submitInput(input: AccessoryInput): Promise<boolean> {
    setSubmitting(true);
    setServerError(null);
    try {
      await onSubmit(
        input,
        disposed ? [] : mountChangesInput(latestForm.current.mounted, savedMounted),
      );
      return true;
    } catch (error) {
      if (error instanceof CommandFailure) {
        flushSync(() => setServerError(error));
        // A field the backend refused takes the focus, as one the form's own
        // check refused does.
        const refused = firstRefusedField(FIELD_ORDER, error.fieldErrors);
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

        <section className="hd-form-section" aria-labelledby="af-identification">
          <h3 className="hd-form-section__title" id="af-identification">
            Identification
          </h3>
          <div data-field="accessoryKindId">
            <Select
              label="Kind"
              required
              fieldClassName="hd-field--third"
              value={form.accessoryKindId === "" ? undefined : form.accessoryKindId}
              onValueChange={(value) => {
                update("accessoryKindId", value);
                touch("accessoryKindId")();
              }}
              options={kindOptions}
              error={errorFor("accessoryKindId")}
              change={changeFor("accessoryKindId")}
              hint={kindHint}
            />
          </div>

          <div className="hd-form-grid hd-form-grid--2">
            <div data-field="make">
              <EntryField
                field="make"
                label="Make"
                required
                value={form.make}
                onValueChange={(text) => editEntry("make", text)}
                onPick={(value) => pickEntry("make", value)}
                onLeave={() => leaveEntry("make")}
                note={entryNotes.make}
                error={errorFor("make")}
                change={changeFor("make")}
                placeholder="e.g. Leupold"
              />
            </div>
            <div data-field="model">
              <EntryField
                field="model"
                label="Model"
                required
                make={form.make}
                value={form.model}
                onValueChange={(text) => editEntry("model", text)}
                onPick={(value) => pickEntry("model", value)}
                onLeave={() => leaveEntry("model")}
                note={entryNotes.model}
                error={errorFor("model")}
                change={changeFor("model")}
                placeholder="e.g. VX-5HD 3-15x44"
              />
            </div>
          </div>

          {/* specs/004 contracts/ui-entry.md §3: the cartridge, then the
              caliber it fills in, to its right. */}
          <div className="hd-form-grid hd-form-grid--2">
            <div data-field="cartridge">
              <EntryField
                field="cartridge"
                label="Cartridge"
                value={form.cartridge}
                onValueChange={(text) => editEntry("cartridge", text)}
                onPick={(value) => pickEntry("cartridge", value)}
                onLeave={() => leaveEntry("cartridge")}
                note={entryNotes.cartridge}
                error={errorFor("cartridge")}
                change={changeFor("cartridge")}
                hint="Optional. The round it takes, e.g. 5.56x45mm NATO."
                placeholder="e.g. 5.56x45mm NATO"
              />
            </div>
            <div data-field="caliber" className="hd-form-stack">
              <EntryField
                field="caliber"
                id="af-caliber"
                label="Caliber"
                value={form.caliber}
                onValueChange={(text) => editEntry("caliber", text)}
                onPick={(value) => pickEntry("caliber", value)}
                onLeave={() => leaveEntry("caliber")}
                note={entryNotes.caliber}
                error={errorFor("caliber")}
                change={changeFor("caliber")}
                hint={caliberHint(caliberState)}
                placeholder="e.g. 5.56mm"
                trailing={caliberGuessed(caliberState) && <GuessTag fieldId="af-caliber" />}
              />
              {form.caliberSuggestion && (
                <CaliberSuggestion
                  suggestion={form.caliberSuggestion}
                  onUse={() => applyCaliber({ type: "suggestionUsed" })}
                />
              )}
            </div>
          </div>

          {/* 006 FR-004: free text, no uniqueness, and no "no serial number" box. */}
          <div data-field="serialNumber">
            <TextField
              label="Serial number"
              className="hd-serial"
              fieldClassName="hd-field--third"
              value={form.serialNumber}
              onChange={(e) => update("serialNumber", e.target.value)}
              onBlur={touch("serialNumber")}
              error={errorFor("serialNumber")}
              change={changeFor("serialNumber")}
              spellCheck={false}
            />
          </div>

          {/* 006 contracts/ui-accessories.md §4, §3 row 5. */}
          {initialValues?.status !== "disposed" && (
            <div data-field="mountedOn">
              <MountChooser
                value={form.mountedOn}
                onChange={(label) => update("mountedOn", label)}
                record={initialValues ? { kind: "accessory", id: initialValues.id } : null}
                hint="The firearm or accessory it is on now, if any."
                error={errorFor("mountedOn")}
                change={changeFor("mountedOn")}
                saved={pristine.mountedOn}
                exclude={new Set(form.mounted.adds.map((add) => recordKey(add.label.record)))}
              />
            </div>
          )}
          {/* 029 FR-004: a mounted accessory is where its host is. */}
          <div data-field="storageLocationId">
            <LocationSelect
              newLocation={{
                name: form.newLocationName,
                notes: form.newLocationNotes,
                onChange: (newLocationName, newLocationNotes) =>
                  setForm((prev) => ({ ...prev, newLocationName, newLocationNotes })),
              }}
              value={mountedLocation !== undefined ? mountedLocation : formLocation}
              onChange={(id) => update("storageLocationId", id == null ? "" : String(id))}
              disabled={form.mountedOn != null && !disposed}
              hint={
                form.mountedOn != null && !disposed
                  ? `It is wherever ${recordNameText(form.mountedOn)} is. Unmount it to choose another location.`
                  : "Where this accessory is kept."
              }
              error={errorFor("storageLocationId")}
              change={changeFor("storageLocationId")}
            />
          </div>
          {initialValues && !disposed && (
            <MountedEditor
              record={{ kind: "accessory", id: initialValues.id }}
              saved={savedMounted}
              changes={form.mounted}
              onChange={(mounted) => update("mounted", mounted)}
              mountedOn={form.mountedOn}
              addId="af-mounted-add"
              error={errorFor("mounted")}
            />
          )}
        </section>

        <section className="hd-form-section" aria-labelledby="af-value">
          <h3 className="hd-form-section__title" id="af-value">
            Value and verification
          </h3>
          {/* 023 FR-004, FR-009 (023 contracts/ui-review-dates.md §3), as FirearmForm's. */}
          <div className="hd-form-grid hd-form-grid--4 hd-form-grid--level">
            <div data-field="estimatedValue">
              <MoneyField
                label="Estimated value"
                value={form.estimatedValue}
                onValueChange={updateAmount}
                onBlur={touch("estimatedValue")}
                error={errorFor("estimatedValue")}
                change={changeFor("estimatedValue")}
                hint={VALUE_HINT}
              />
            </div>
            <div data-field="valueUpdatedOn">
              <DateField
                label="Value updated"
                value={form.valueUpdatedOn}
                max={todayIso()}
                onValueChange={(text) =>
                  setForm((prev) => ({ ...prev, valueUpdatedOn: text, valueDateEdited: true }))
                }
                onBlur={touch("valueUpdatedOn")}
                error={errorFor("valueUpdatedOn")}
                change={changeFor("valueUpdatedOn")}
                hint="Filled in with today when the value changes."
              />
            </div>
            <div data-field="verifiedOn">
              <DateField
                label="Last verified"
                value={form.verifiedOn}
                max={todayIso()}
                onValueChange={(text) => update("verifiedOn", text)}
                onBlur={touch("verifiedOn")}
                error={errorFor("verifiedOn")}
                change={changeFor("verifiedOn")}
                hint="When you last saw it in person."
              />
            </div>
          </div>
        </section>

        <section className="hd-form-section" aria-labelledby="af-acquisition">
          <h3 className="hd-form-section__title" id="af-acquisition">
            Acquisition
          </h3>
          <div className="hd-form-grid hd-form-grid--4">
            <Select
              label="How acquired"
              value={form.acquisitionType || NOT_RECORDED}
              onValueChange={(value) =>
                update("acquisitionType", value === NOT_RECORDED ? "" : (value as AcquisitionType))
              }
              options={[
                { value: NOT_RECORDED, label: "Not recorded" },
                ...ACQUISITION_TYPE_OPTIONS,
              ]}
              change={changeFor("acquisitionType")}
            />
            <div className="hd-form-span-3" data-field="acquisitionSource">
              <EntryField
                field="acquisitionSource"
                label="Acquired from"
                value={form.acquisitionSource}
                onValueChange={(text) => editEntry("acquisitionSource", text)}
                onPick={(value) => pickEntry("acquisitionSource", value)}
                onLeave={() => leaveEntry("acquisitionSource")}
                note={entryNotes.acquisitionSource}
                error={errorFor("acquisitionSource")}
                change={changeFor("acquisitionSource")}
                hint={
                  form.acquisitionType ? ACQUISITION_FROM_HINTS[form.acquisitionType] : undefined
                }
                placeholder="Seller, shop, or person"
              />
            </div>
            <div data-field="acquisitionDate">
              <DateField
                label="Date acquired"
                value={form.acquisitionDate}
                max={todayIso()}
                onValueChange={(text) => update("acquisitionDate", text)}
                onBlur={touch("acquisitionDate")}
                error={errorFor("acquisitionDate")}
                change={changeFor("acquisitionDate")}
              />
            </div>
            <div data-field="acquisitionPrice">
              <MoneyField
                label="Price paid"
                value={form.acquisitionPrice}
                onValueChange={(text) => update("acquisitionPrice", text)}
                onBlur={touch("acquisitionPrice")}
                error={errorFor("acquisitionPrice")}
                change={changeFor("acquisitionPrice")}
              />
            </div>
          </div>
        </section>

        <section className="hd-form-section" aria-labelledby="af-condition">
          <h3 className="hd-form-section__title" id="af-condition">
            Condition and notes
          </h3>
          <div data-field="notes">
            <TextArea
              label="Notes"
              value={form.notes}
              onChange={(e) => update("notes", e.target.value)}
              error={errorFor("notes")}
              change={changeFor("notes")}
              limit={MAX_LONG_TEXT_CHARS}
              hint="Condition, markings, settings — anything worth recording. All of it is searchable."
              rows={4}
            />
          </div>
        </section>
      </div>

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
          Save
        </Button>
      </footer>
    </form>
  );
}
