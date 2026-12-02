import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import { flushSync } from "react-dom";
import {
  Button,
  Checkbox,
  ChoiceCards,
  ConfirmDialog,
  DateField,
  DecimalField,
  Disclosure,
  MoneyField,
  Select,
  TextArea,
  TextField,
  UNREADABLE,
  changedFields,
  savedText,
  useCloseGuard,
} from "../../components";
import type { FieldChange } from "../../components";
import {
  dispositionOrderError,
  formatDate,
  futureDateError,
  parseDateInput,
  todayIso,
} from "../../lib/dates";
import {
  formatWeight,
  inchesToInput,
  parseInches,
  parseWeight,
  weightToInputs,
} from "../../lib/measure";
import { dollarsToInput, parseDollars } from "../../lib/money";
import { firstRefusedField, focusFormField } from "../../lib/formFocus";
import { MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS, textLengthError } from "../../lib/textLimits";
import { CommandFailure } from "../../services/tauriClient";
import {
  firearmName,
  useActionTypes,
  useFirearmTypes,
  useRegistrationClasses,
  useStorageLocations,
} from "../app/collectionStore";
import { TypeDrawing } from "../browse/TypeDrawing";
import { useSessionScope } from "../session/sessionScope";
import { reviewDateErrors, valueDateFor } from "../review/valueDate";
import { resumedValues, useDirtyForm, useResumedDraftTaken } from "../session/usePendingDraft";
import type { DraftTarget } from "../session/usePendingDraft";
import { IdentificationGuide } from "./IdentificationGuide";
import type { GuidePart } from "./IdentificationGuide";
import { caliberHint, caliberReducer } from "./caliberDerivation";
import type { CaliberAction, CaliberMode, CaliberState } from "./caliberDerivation";
import { LocationSelect } from "../locations/LocationSelect";
import { useHostLocation, useLocationName } from "../locations/useHostLocation";
import { NO_STORAGE_LOCATION } from "../locations/types";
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
import { recordNameText } from "../mounts/recordNames";
import type { MountDetail, RecordLabel } from "../mounts/types";
import { EntryField } from "./EntryField";
import { controlCharacterError, entryTextError, snapNote } from "./entryText";
import { settleEntry } from "./firearmsService";
import {
  ACQUISITION_FROM_HINTS,
  ACQUISITION_TYPE_OPTIONS,
  CONDITION_OPTIONS,
  DISPOSITION_TYPE_OPTIONS,
  ORIGIN_OPTIONS,
  acquisitionTypeLabel,
  cartridgeLabel,
  conditionLabel,
  firearmTypeOption,
  originLabel,
} from "./types";
import type {
  AcquisitionType,
  ActionType,
  ActionTypesOutput,
  Condition,
  DerivedCaliber,
  DispositionType,
  EntryFieldName,
  Firearm,
  FirearmInput,
  FirearmTypeOption,
  Origin,
} from "./types";
import "./forms.css";

/** 002 research.md §7: not four digits, or
 * outside 1400 to the current local year, is the same error. */
function yearOfManufactureError(text: string): string | undefined {
  if (text === "") return undefined;
  const year = Number(text);
  const currentYear = new Date().getFullYear();
  if (text.length !== 4 || !Number.isInteger(year) || year < 1400 || year > currentYear) {
    return `Year of manufacture must be a four-digit year from 1400 to ${currentYear}.`;
  }
  return undefined;
}

/** The fields with suggestions and snapping (004 FR-009; 005 research.md §7). */
const ENTRY_FIELDS: readonly EntryFieldName[] = [
  "make",
  "model",
  "cartridge",
  "caliber",
  "registrationForm",
  "registeredTo",
  "acquisitionSource",
];

function isEntryField(name: string | undefined): name is EntryFieldName {
  return ENTRY_FIELDS.some((field) => field === name);
}

/** 004 FR-017: the actions the Action choice
 * offers for a firearm type, in list order. A type that maps none (Other, or
 * none chosen yet) offers the whole list. */
function actionsForType(actionTypes: ActionTypesOutput, firearmTypeId: string): ActionType[] {
  const mapped =
    firearmTypeId === "" ? undefined : actionTypes.allowedByFirearmType[Number(firearmTypeId)];
  if (!mapped || mapped.length === 0) return actionTypes.actions;
  return actionTypes.actions.filter((action) => mapped.includes(action.id));
}

/** Under Action when `list_action_types` failed: it has nothing to offer, and
 * the user should know why rather than see an empty choice. */
const ACTION_LIST_FAILED =
  "The list of actions couldn't be loaded, so none can be chosen. Restart HoploDex to try again.";

/** Under Type when `list_firearm_types` failed: it has nothing to offer, and
 * the user should know why rather than see an empty choice. */
const TYPE_LIST_FAILED =
  "The list of types couldn't be loaded, so none can be chosen. Restart HoploDex to try again.";

/** Under Registered as when `list_registration_classes` failed: it has
 * nothing to offer, and the user should know why. */
const REGISTRATION_LIST_FAILED =
  "The list of classifications couldn't be loaded, so none can be chosen. Restart HoploDex to try again.";

/** 005 FR-002 (005 research.md §15): a suppressor's
 * caliber is its bore, and its cartridge the most powerful one it is rated
 * for. */
const SUPPRESSOR_CALIBER_HINT = "The bore diameter.";
const SUPPRESSOR_CARTRIDGE_HINT = "The most powerful cartridge the suppressor is rated for.";

/** The fields a type omits (005 FR-003) and whether it works its caliber out
 * from the cartridge (005 FR-002); with no type chosen, every field applies and
 * the caliber is derived. */
type FieldRules = Pick<
  FirearmTypeOption,
  "actionTypeApplies" | "barrelLengthApplies" | "capacityApplies" | "caliberFromCartridge"
>;

const ALL_FIELDS_APPLY: FieldRules = {
  actionTypeApplies: true,
  barrelLengthApplies: true,
  capacityApplies: true,
  caliberFromCartridge: true,
};

/** 005 contracts/ui-registration.md §1: what changing to a type that omits a
 * recorded field will clear at save, or "" when nothing is recorded there.
 * The values stay in the form until then. */
function clearedFieldsNote(
  typeName: string,
  rules: FieldRules,
  form: FormState,
  actionName: string | undefined,
): string {
  const names: string[] = [];
  const values: string[] = [];
  if (!rules.actionTypeApplies && form.actionTypeId !== "") {
    names.push("action");
    values.push(actionName ?? "the action");
  }
  if (!rules.barrelLengthApplies && form.barrelLength.trim() !== "") {
    names.push("barrel length");
    values.push(`${form.barrelLength.trim()} in`);
  }
  if (!rules.capacityApplies && form.capacity !== "") {
    names.push("capacity");
    values.push(`${form.capacity} ${form.capacity === "1" ? "round" : "rounds"}`);
  }
  if (names.length === 0) return "";
  const join = (items: string[], last: string) =>
    items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} ${last} ${items.at(-1)}`;
  // The note names everything the type omits, not just what is recorded.
  const omitted = [
    !rules.actionTypeApplies && "action",
    !rules.barrelLengthApplies && "barrel length",
    !rules.capacityApplies && "capacity",
  ].filter((name): name is string => name !== false);
  return `A ${typeName} has no ${join(omitted, "or")}, so ${join(values, "and")} will be cleared when you save.`;
}

/** 002 FR-010 and research.md §8: what changing
 * origin away from `from` to `to` would discard, given the form's current
 * importer/country/original-marks values — `null` when nothing is lost. */
type OriginDiscard = "country" | "importerAndMarks";

function importMarked(origin: Origin | ""): boolean {
  return origin === "imported" || origin === "reimported";
}

type DiscardableFields = Pick<
  FormState,
  | "countryOfManufacture"
  | "importerName"
  | "originalMake"
  | "originalModel"
  | "originalSerialNumber"
>;

function originDiscard(
  from: Origin | "",
  to: Origin | "",
  form: DiscardableFields,
): OriginDiscard | null {
  if (from === "imported" && to === "reimported") {
    return form.countryOfManufacture.trim() !== "" ? "country" : null;
  }
  if (importMarked(from) && !importMarked(to)) {
    const hasImporter = form.importerName.trim() !== "";
    const hasCountry = form.countryOfManufacture.trim() !== "";
    // 002 US2: the "Original maker's marks"
    // fieldset only exists for an import-marked origin, so it is discarded
    // alongside importer and country (002 T024).
    const hasOriginalMarks =
      form.originalMake.trim() !== "" ||
      form.originalModel.trim() !== "" ||
      form.originalSerialNumber.trim() !== "";
    return hasImporter || hasCountry || hasOriginalMarks ? "importerAndMarks" : null;
  }
  return null;
}

/** specs/002-firearm-identification: the fields folded into the "Origin and
 * year of manufacture" group. Optional and unused by most records, so the
 * group starts closed unless one of them is recorded, and opens itself when
 * an error lands on one of them. */
const ORIGIN_GROUP_FIELDS = [
  "origin",
  "yearOfManufacture",
  "countryOfManufacture",
  "importerName",
  "originalMake",
  "originalModel",
  "originalSerialNumber",
] as const satisfies readonly (keyof FormState)[];

function hasOriginGroupValue(form: FormState): boolean {
  return ORIGIN_GROUP_FIELDS.some((field) => form[field].trim() !== "");
}

/** What the closed group says it holds: the recorded values read back as a
 * sentence or two, so closing it never hides one. */
function originGroupSummary(form: FormState): string {
  const sentences: string[] = [];
  const country = form.countryOfManufacture.trim();
  const importer = form.importerName.trim();
  if (form.origin !== "") {
    let origin = originLabel(form.origin);
    if (form.origin === "imported" && country) origin += ` from ${country}`;
    if (importMarked(form.origin) && importer) origin += ` by ${importer}`;
    sentences.push(origin);
  }
  if (form.yearOfManufacture !== "") sentences.push(`Made in ${form.yearOfManufacture}`);
  if (
    importMarked(form.origin) &&
    [form.originalMake, form.originalModel, form.originalSerialNumber].some((v) => v.trim())
  ) {
    sentences.push("Original maker's marks recorded");
  }
  if (sentences.length === 0) return "Optional: where and when it was made, and who imported it.";
  // An importer's name often ends in "Inc." or "Co.": don't double the stop.
  return sentences
    .map((sentence) => (sentence.endsWith(".") ? sentence : `${sentence}.`))
    .join(" ");
}

/** 005 FR-007, FR-009: the fields folded into the
 * Registration group, which starts closed unless one is recorded and opens
 * itself when an error lands on one of them. */
const REGISTRATION_GROUP_FIELDS = [
  "registrationClassId",
  "registrationForm",
  "registrationApproved",
  "registeredTo",
] as const satisfies readonly (keyof FormState)[];

function hasRegistrationValue(form: FormState): boolean {
  return REGISTRATION_GROUP_FIELDS.some((field) => form[field].trim() !== "");
}

/** The recorded details (not the classification), in the order the form
 * shows them. */
function registrationDetailsSummary(form: FormState): string[] {
  const formName = form.registrationForm.trim();
  const approved = form.registrationApproved.trim();
  const parts: string[] = [];
  if (formName && approved) parts.push(`${formName}, approved ${formatDate(approved)}`);
  else if (formName) parts.push(formName);
  else if (approved) parts.push(`Approved ${formatDate(approved)}`);
  const to = form.registeredTo.trim();
  if (to) parts.push(`Registered to ${to}`);
  return parts;
}

/** What the closed group says it holds: the recorded parts read back,
 * leaving out what is missing (005 contracts/ui-registration.md §2). */
function registrationGroupSummary(form: FormState, className: string | undefined): string {
  const sentences: string[] = [];
  if (form.registrationClassId !== "" && className) sentences.push(`Registered as ${className}`);
  sentences.push(...registrationDetailsSummary(form));
  if (sentences.length === 0)
    return "Optional: what the firearm is registered as, and the approval.";
  return sentences
    .map((sentence) => (sentence.endsWith(".") ? sentence : `${sentence}.`))
    .join(" ");
}

/** The question before Unspecified discards details (005 FR-012): names only the
 * parts that have a value. */
function discardRegistrationDescription(form: FormState): string {
  const items: string[] = [];
  if (form.registrationForm.trim()) items.push(`the form “${form.registrationForm.trim()}”`);
  if (form.registrationApproved.trim()) items.push("the approved date");
  if (form.registeredTo.trim()) items.push(`Registered to “${form.registeredTo.trim()}”`);
  const list =
    items.length < 2
      ? items.join("")
      : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
  return `Clearing what the firearm is registered as will discard ${list}. They can't be recovered once saved.`;
}

/** 001 FR-039: the physical details, folded into their own group on the same
 * rules as the origin group (optional, closed unless recorded, opened by an
 * error inside it). */
const PHYSICAL_GROUP_FIELDS = [
  "barrelLength",
  "overallLength",
  "weightPounds",
  "weightOunces",
  "capacity",
  "finish",
  "condition",
] as const satisfies readonly (keyof FormState)[];

/** The group's fields the type in effect offers (005 FR-003). */
function offeredPhysicalFields(rules: FieldRules) {
  return PHYSICAL_GROUP_FIELDS.filter(
    (field) =>
      (field !== "barrelLength" || rules.barrelLengthApplies) &&
      (field !== "capacity" || rules.capacityApplies),
  );
}

function hasPhysicalGroupValue(form: FormState, rules: FieldRules): boolean {
  return offeredPhysicalFields(rules).some((field) => form[field].trim() !== "");
}

/** The closed physical details group's read-back, in the record page's
 * units: "16.25 in barrel, 36 in overall. 2 lb 8.5 oz. 30 rounds." */
function physicalGroupSummary(form: FormState, rules: FieldRules): string {
  const sentences: string[] = [];
  const lengths = [
    rules.barrelLengthApplies && form.barrelLength && `${form.barrelLength} in barrel`,
    form.overallLength && `${form.overallLength} in overall`,
  ].filter(Boolean);
  if (lengths.length > 0) sentences.push(lengths.join(", "));
  const weight = [
    form.weightPounds && `${form.weightPounds} lb`,
    form.weightOunces && `${form.weightOunces} oz`,
  ].filter(Boolean);
  if (weight.length > 0) sentences.push(weight.join(" "));
  if (rules.capacityApplies && form.capacity !== "") {
    sentences.push(`${form.capacity} ${form.capacity === "1" ? "round" : "rounds"}`);
  }
  if (form.finish.trim() !== "") sentences.push(`Finish: ${form.finish.trim()}`);
  if (form.condition !== "") sentences.push(`Condition: ${conditionLabel(form.condition)}`);
  if (sentences.length === 0) {
    return rules.barrelLengthApplies && rules.capacityApplies
      ? "Optional: lengths, weight, capacity, finish and condition."
      : "Optional: length, weight, finish and condition.";
  }
  return sentences
    .map((sentence) => (sentence.endsWith(".") ? sentence : `${sentence}.`))
    .join(" ");
}

/** A field the form can open on, for the record page's "Add" links. */
export type FocusField = "notes" | "accessories" | "registration" | "mounted";

/** How long the section stays highlighted after the form opens on a field. */
const HIGHLIGHT_MS = 1800;

export interface FirearmFormProps {
  /** Present in edit mode; omitted when creating a new record. `mount` is
   * the record's `get_firearm` detail: the form shows `mount.chain[0]`, its
   * direct host, as Mounted on (006 FR-010). */
  initialValues?: Firearm & { mount?: MountDetail };
  /** Opens with this field scrolled into view, focused, and its section
   * briefly highlighted (001 FR-038). */
  focusField?: FocusField;
  /** `confirmedWarnings` resends after an `ORIGINAL_MARKS_MATCH` (002 FR-009). */
  onSubmit: (
    input: FirearmInput,
    confirmedWarnings?: boolean,
    mountChanges?: MountChange[],
  ) => Promise<void>;
  onCancel?: () => void;
}

/** The version of this form's kept drafts (003 research.md §16). Raise it when
 * `FormState` changes shape, so older drafts are only discarded. 2: the
 * cartridge and the caliber's state (004 research.md §8). 3: the registration
 * classification and details (005). 4: the Mounted on choice (006 research.md
 * §19). 5: the Mounted list's changes (014 research.md §8). 6: Value updated and
 * Last verified (023 research.md §9). 7: the storage location (029 research.md §7). */
export const FORM_VERSION = 7;

interface FormState {
  make: string;
  model: string;
  nickname: string;
  caliber: string;
  /** The caliber's state beside its text (004 research.md §8), as strings so a
   * kept draft carries them; "" is none. */
  caliberMode: CaliberMode;
  caliberSource: "" | DerivedCaliber["source"];
  caliberSuggestion: string;
  caliberPrompt: string;
  cartridge: string;
  firearmTypeId: string;
  /** 004 FR-017: an action id; "" is
   * Unspecified. */
  actionTypeId: string;
  /** 006 FR-010: the record it is mounted on, as the
   * chooser names it; `null` is not mounted. */
  mountedOn: RecordLabel | null;
  /** 029 FR-004: a location id, "" for none. Ignored on save while the firearm
   * is mounted, which shows its host's location instead. */
  storageLocationId: string;
  serialNumber: string;
  noSerialAttested: boolean;
  notes: string;
  accessories: string;
  barrelLength: string;
  overallLength: string;
  weightPounds: string;
  weightOunces: string;
  capacity: string;
  finish: string;
  condition: Condition | "";
  estimatedValue: string;
  /** 023 FR-004, FR-009: "YYYY-MM-DD" as typed; "" is none. */
  valueUpdatedOn: string;
  /** 023 research.md §9: Value updated follows the amount until it is edited. */
  valueDateEdited: boolean;
  verifiedOn: string;
  /** "" is not recorded (027 FR-001). */
  acquisitionType: AcquisitionType | "";
  acquisitionSource: string;
  acquisitionDate: string;
  acquisitionPrice: string;
  dispositionType: DispositionType | "";
  dispositionRecipient: string;
  dispositionDate: string;
  dispositionPrice: string;
  origin: Origin | "";
  yearOfManufacture: string;
  countryOfManufacture: string;
  importerName: string;
  originalMake: string;
  originalModel: string;
  originalSerialNumber: string;
  /** 005 FR-007: a classification id; "" is
   * Unspecified. */
  registrationClassId: string;
  registrationForm: string;
  registrationApproved: string;
  registeredTo: string;
  /** 014 FR-024: the Mounted list's changes, saved with the record. */
  mounted: MountedChanges;
}

type Field = keyof FormState;

/** The name the backend gives a field when it rejects it. */
const SERVER_FIELD: Partial<Record<Field, string>> = {
  barrelLength: "barrelLengthHundredths",
  overallLength: "overallLengthHundredths",
  weightPounds: "weightTenthsOz",
};

/** Sent for the condition's "Not recorded" option: a Select item can't be "". */
const NOT_RECORDED = "none";

function weightFields(tenthsOz: number | null) {
  const { pounds, ounces } = weightToInputs(tenthsOz);
  return { weightPounds: pounds, weightOunces: ounces };
}

function toFormState(firearm?: FirearmFormProps["initialValues"]): FormState {
  return {
    make: firearm?.make ?? "",
    model: firearm?.model ?? "",
    nickname: firearm?.nickname ?? "",
    caliber: firearm?.caliber ?? "",
    // 004 FR-006: a saved firearm's caliber counts as already edited.
    caliberMode: firearm ? "edited" : "derived",
    caliberSource: "",
    caliberSuggestion: "",
    caliberPrompt: "",
    cartridge: firearm?.cartridge ?? "",
    firearmTypeId: firearm ? String(firearm.firearmTypeId) : "",
    actionTypeId: firearm?.actionTypeId == null ? "" : String(firearm.actionTypeId),
    mountedOn: firearm?.mountedOn ? (firearm.mount?.chain[0] ?? null) : null,
    storageLocationId: firearm?.storageLocationId == null ? "" : String(firearm.storageLocationId),
    serialNumber: firearm?.serialNumber ?? "",
    noSerialAttested: firearm?.noSerialAttested ?? false,
    notes: firearm?.notes ?? "",
    accessories: firearm?.accessories ?? "",
    barrelLength: inchesToInput(firearm?.barrelLengthHundredths ?? null),
    overallLength: inchesToInput(firearm?.overallLengthHundredths ?? null),
    ...weightFields(firearm?.weightTenthsOz ?? null),
    capacity: firearm?.capacity == null ? "" : String(firearm.capacity),
    finish: firearm?.finish ?? "",
    condition: firearm?.condition ?? "",
    estimatedValue: dollarsToInput(firearm?.estimatedValue ?? null),
    valueUpdatedOn: firearm?.valueUpdatedOn ?? "",
    valueDateEdited: false,
    verifiedOn: firearm?.verifiedOn ?? "",
    acquisitionType: firearm?.acquisitionType ?? "",
    acquisitionSource: firearm?.acquisitionSource ?? "",
    acquisitionDate: firearm?.acquisitionDate ?? "",
    acquisitionPrice: dollarsToInput(firearm?.acquisitionPrice ?? null),
    dispositionType: firearm?.dispositionType ?? "",
    dispositionRecipient: firearm?.dispositionRecipient ?? "",
    dispositionDate: firearm?.dispositionDate ?? "",
    dispositionPrice: dollarsToInput(firearm?.dispositionPrice ?? null),
    origin: firearm?.origin ?? "",
    yearOfManufacture: firearm?.yearOfManufacture == null ? "" : String(firearm.yearOfManufacture),
    countryOfManufacture: firearm?.countryOfManufacture ?? "",
    importerName: firearm?.importerName ?? "",
    originalMake: firearm?.originalMake ?? "",
    originalModel: firearm?.originalModel ?? "",
    originalSerialNumber: firearm?.originalSerialNumber ?? "",
    registrationClassId:
      firearm?.registrationClassId == null ? "" : String(firearm.registrationClassId),
    registrationForm: firearm?.registrationForm ?? "",
    registrationApproved: firearm?.registrationApproved ?? "",
    registeredTo: firearm?.registeredTo ?? "",
    mounted: NO_MOUNTED_CHANGES,
  };
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

/** 008 research.md §10: the free-text fields with a
 * maximum, by their label (the backend's, so the two messages match). The
 * disposition recipient counts only on a disposed record. */
const TEXT_LIMITS: readonly (readonly [Field, string, number])[] = [
  ["nickname", "Nickname", MAX_SHORT_TEXT_CHARS],
  ["serialNumber", "Serial number", MAX_SHORT_TEXT_CHARS],
  ["finish", "Finish", MAX_SHORT_TEXT_CHARS],
  ["acquisitionSource", "Acquired from", MAX_SHORT_TEXT_CHARS],
  ["dispositionRecipient", "Transferred to", MAX_SHORT_TEXT_CHARS],
  ["countryOfManufacture", "Country of manufacture", MAX_SHORT_TEXT_CHARS],
  ["importerName", "Importer", MAX_SHORT_TEXT_CHARS],
  ["originalMake", "Original maker", MAX_SHORT_TEXT_CHARS],
  ["originalModel", "Original model", MAX_SHORT_TEXT_CHARS],
  ["originalSerialNumber", "Original serial number", MAX_SHORT_TEXT_CHARS],
  ["notes", "Notes", MAX_LONG_TEXT_CHARS],
  ["accessories", "Accessories", MAX_LONG_TEXT_CHARS],
];

/** The fields over their maximum. They show their message at once, not on
 * leaving the field, since text is usually pasted in. */
function lengthErrors(form: FormState, disposed: boolean): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  for (const [field, label, max] of TEXT_LIMITS) {
    if (field === "dispositionRecipient" && !disposed) continue;
    const problem = textLengthError(label, String(form[field]), max);
    if (problem) errors[field] = problem;
  }
  return errors;
}

/** Client-side mirror of the backend's validation (serial attestation,
 * 001 FR-029; disposition completeness), plus amount and date formats, so the
 * user gets immediate feedback instead of a round-trip error. */
function validate(
  form: FormState,
  saved: FormState,
  disposed: boolean,
  rules: FieldRules,
): Partial<Record<Field, string>> {
  const errors: Partial<Record<Field, string>> = {};
  if (form.make.trim() === "") errors.make = "Enter the make.";
  if (form.model.trim() === "") errors.model = "Enter the model.";
  if (form.firearmTypeId === "") errors.firearmTypeId = "Choose a type.";
  if (form.caliber.trim() === "") errors.caliber = "Enter the caliber.";
  for (const [field, label] of [
    ["make", "Make"],
    ["model", "Model"],
    ["cartridge", "Cartridge"],
    ["caliber", "Caliber"],
    ["registrationForm", "Form"],
    ["registeredTo", "Registered to"],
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
  Object.assign(errors, lengthErrors(form, disposed));
  if (form.serialNumber.trim() === "" && !form.noSerialAttested) {
    errors.serialNumber = "Enter a serial number, or confirm this firearm has none.";
  }
  for (const field of ["estimatedValue", "acquisitionPrice"] as const) {
    const parsed = parseDollars(form[field]);
    if (!parsed.ok) errors[field] = parsed.error;
  }
  Object.assign(errors, reviewDateErrors(form, saved));
  for (const field of ["barrelLength", "overallLength"] as const) {
    // A length the type omits is cleared at save, so it isn't checked.
    if (field === "barrelLength" && !rules.barrelLengthApplies) continue;
    const parsed = parseInches(form[field]);
    if (!parsed.ok) errors[field] = parsed.error;
  }
  const weight = parseWeight(form.weightPounds, form.weightOunces);
  if (!weight.ok) {
    if (weight.errors.pounds) errors.weightPounds = weight.errors.pounds;
    if (weight.errors.ounces) errors.weightOunces = weight.errors.ounces;
  }
  if (rules.capacityApplies && form.capacity !== "" && !(Number(form.capacity) >= 1)) {
    errors.capacity = "Capacity must be at least 1.";
  }
  const acquired = parseDateInput(form.acquisitionDate);
  if (!acquired.ok) errors.acquisitionDate = acquired.error;
  else {
    const future = futureDateError(acquired.iso, "Acquisition date");
    if (future) errors.acquisitionDate = future;
  }

  // 005 FR-010: the approved date is a date and not in the future.
  const approved = parseDateInput(form.registrationApproved);
  if (!approved.ok) errors.registrationApproved = approved.error;
  else {
    const future = futureDateError(approved.iso, "Approved date");
    if (future) errors.registrationApproved = future;
  }

  const yearError = yearOfManufactureError(form.yearOfManufacture);
  if (yearError) errors.yearOfManufacture = yearError;

  if (disposed) {
    if (!form.dispositionType) errors.dispositionType = "Choose what happened to it.";
    if (form.dispositionRecipient.trim() === "")
      errors.dispositionRecipient = "Enter who received it.";
    const date = parseDateInput(form.dispositionDate);
    if (!date.ok) errors.dispositionDate = date.error;
    else if (!date.iso) errors.dispositionDate = "Enter the date.";
    else {
      const problem =
        futureDateError(date.iso, "Disposition date") ??
        dispositionOrderError(acquired.ok ? acquired.iso : null, date.iso);
      if (problem) errors.dispositionDate = problem;
    }
    const price = parseDollars(form.dispositionPrice);
    if (!price.ok) errors.dispositionPrice = price.error;
    else if (price.dollars == null) errors.dispositionPrice = "Enter the price, or 0.";
  }
  return errors;
}

function dollars(text: string): number | null {
  const parsed = parseDollars(text);
  return parsed.ok ? parsed.dollars : null;
}

/** The scaled integer for a physical-detail field already validated. */
function measure(parse: typeof parseInches, text: string): number | null {
  const parsed = parse(text);
  return parsed.ok ? parsed.value : null;
}

function isoDate(text: string): string | null {
  const parsed = parseDateInput(text);
  return parsed.ok ? parsed.iso : null;
}

/** Order used to focus the first invalid field after a failed submit. */
const FIELD_ORDER: Field[] = [
  "make",
  "model",
  "nickname",
  "firearmTypeId",
  "actionTypeId",
  "mountedOn",
  "mounted",
  "storageLocationId",
  "cartridge",
  "caliber",
  "serialNumber",
  "yearOfManufacture",
  "countryOfManufacture",
  "importerName",
  "originalMake",
  "originalModel",
  "originalSerialNumber",
  "registrationClassId",
  "registrationForm",
  "registrationApproved",
  "registeredTo",
  "barrelLength",
  "overallLength",
  "weightPounds",
  "weightOunces",
  "capacity",
  "finish",
  "estimatedValue",
  "valueUpdatedOn",
  "verifiedOn",
  "acquisitionType",
  "acquisitionSource",
  "acquisitionDate",
  "acquisitionPrice",
  "notes",
  "accessories",
  "dispositionType",
  "dispositionRecipient",
  "dispositionDate",
  "dispositionPrice",
];

/** The fields that show a changed marker (014 FR-006): the weight's pair shows
 * one, on pounds (014 FR-008). */
const MARKED_FIELDS: readonly Field[] = [
  ...FIELD_ORDER.filter((field) => field !== "weightOunces"),
  "origin",
  "noSerialAttested",
  "condition",
];

/** A whole number as stored, or {@link UNREADABLE}. */
function wholeNumber(text: string): string {
  if (text.trim() === "") return "";
  return /^\d+$/.test(text.trim()) ? String(Number(text.trim())) : UNREADABLE;
}

/** What a save would store for `field` (014 FR-002, FR-003, FR-005), as
 * `save` builds its input: a field the type or the classification leaves out
 * stores nothing, and the weight's two boxes store one total. */
/** Whether `field` is shown, and can be edited, while the form holds `form`:
 * a field another one hides or disables (the type's, the origin's, the
 * classification's, the serial number under "no serial number") is neither
 * saved nor marked, and its change shows on the field that hides it (014 FR-005). */
function shownUnder(field: Field, form: FormState, rules: FieldRules): boolean {
  switch (field) {
    case "actionTypeId":
      return rules.actionTypeApplies;
    case "barrelLength":
      return rules.barrelLengthApplies;
    case "capacity":
      return rules.capacityApplies;
    case "serialNumber":
      return !form.noSerialAttested;
    case "countryOfManufacture":
      return form.origin === "imported";
    case "importerName":
    case "originalMake":
    case "originalModel":
    case "originalSerialNumber":
      return importMarked(form.origin);
    case "registrationForm":
    case "registrationApproved":
    case "registeredTo":
      return form.registrationClassId !== "";
    default:
      return true;
  }
}

/** The fields a change of `field` hides, shows or clears (014 FR-012). */
const DEPENDENTS: Partial<Record<Field, readonly Field[]>> = {
  firearmTypeId: ["actionTypeId", "barrelLength", "capacity"],
  origin: [
    "countryOfManufacture",
    "importerName",
    "originalMake",
    "originalModel",
    "originalSerialNumber",
  ],
  registrationClassId: ["registrationForm", "registrationApproved", "registeredTo"],
  noSerialAttested: ["serialNumber"],
};

function storedValue(field: Field, form: FormState, rules: FieldRules, disposed: boolean): string {
  const date = (text: string) => {
    const parsed = parseDateInput(text);
    return parsed.ok ? (parsed.iso ?? "") : UNREADABLE;
  };
  const money = (text: string) => {
    const parsed = parseDollars(text);
    return parsed.ok ? String(parsed.dollars ?? "") : UNREADABLE;
  };
  const registered = form.registrationClassId !== "";
  // A field its controlling field hides stores nothing (014 FR-005), as `save` sends it.
  if (!shownUnder(field, form, rules)) return "";
  switch (field) {
    case "actionTypeId":
      return rules.actionTypeApplies ? form.actionTypeId : "";
    case "mountedOn":
      return disposed || !form.mountedOn ? "" : recordKey(form.mountedOn.record);
    case "mounted":
      return disposed ? "" : storedMounted(form.mounted);
    case "serialNumber":
      return form.noSerialAttested ? "" : form.serialNumber.trim();
    case "noSerialAttested":
      return String(form.noSerialAttested);
    case "barrelLength":
    case "overallLength": {
      if (field === "barrelLength" && !rules.barrelLengthApplies) return "";
      const parsed = parseInches(form[field]);
      return parsed.ok ? String(parsed.value ?? "") : UNREADABLE;
    }
    case "weightPounds":
    case "weightOunces": {
      const parsed = parseWeight(form.weightPounds, form.weightOunces);
      return parsed.ok ? String(parsed.value ?? "") : UNREADABLE;
    }
    case "capacity":
      return rules.capacityApplies ? wholeNumber(form.capacity) : "";
    case "yearOfManufacture":
      return wholeNumber(form.yearOfManufacture);
    case "estimatedValue":
    case "acquisitionPrice":
    case "dispositionPrice":
      return money(form[field]);
    case "acquisitionDate":
    case "dispositionDate":
    case "valueUpdatedOn":
    case "verifiedOn":
      return date(form[field]);
    case "registrationApproved":
      return registered ? date(form.registrationApproved) : "";
    case "registrationForm":
    case "registeredTo":
      return registered ? form[field].trim() : "";
    default:
      return String(form[field] ?? "").trim();
  }
}

/** Create/edit form for a firearm's record (001 US1). Insurance coverage is
 * set from the record's own coverage panel; a disposed record's
 * disposition details can be corrected here. Renders its own dialog body
 * and footer (use inside `<Dialog bare>`). */
export function FirearmForm({ initialValues, focusField, onSubmit, onCancel }: FirearmFormProps) {
  const scope = useSessionScope();
  const disposed = initialValues?.status === "disposed";
  const target: DraftTarget = {
    formVersion: FORM_VERSION,
    kind: "firearm",
    mode: initialValues ? "edit" : "add",
    targetId: initialValues?.id ?? null,
  };
  // 014 FR-024: what is mounted directly on the record, as saved.
  const [savedMounted] = useState(() =>
    (initialValues?.mount?.mounted ?? [])
      .filter((entry) => entry.depth <= 1)
      .map((entry) => entry.label),
  );
  // Pending changes the user resumed start as unsaved input (003 FR-039).
  const [form, setForm] = useState<FormState>(() => {
    const resumed = resumedValues(scope, target, toFormState(initialValues));
    // A kept draft comes from the database: its list is read, never trusted,
    // and keeps only what still changes something (014 FR-020).
    const mounted = resumeMountedChanges(
      readMountedChanges(resumed.mounted),
      savedMounted,
      initialValues ? { kind: "firearm", id: initialValues.id } : null,
    );
    return { ...resumed, mounted };
  });
  useResumedDraftTaken(target);
  // What is saved, never the resumed draft: every marker and revert refers to it
  // (014 FR-020). An add form compares with how it opened (014 FR-019a).
  const [pristine] = useState(() => toFormState(initialValues));
  function updateAmount(text: string) {
    setForm((prev) => ({
      ...prev,
      estimatedValue: text,
      valueUpdatedOn: prev.valueDateEdited
        ? prev.valueUpdatedOn
        : valueDateFor(text, pristine.estimatedValue, pristine.valueUpdatedOn),
    }));
  }
  // specs/004-cartridges-action-types: the latest form, for a settle
  // response to check the field still holds what was sent.
  const latestForm = useRef(form);
  latestForm.current = form;
  // What each entry field was last settled to (a saved value counts as
  // settled, 004 FR-014), the cartridge and caliber it derived, so a caliber left
  // empty is derived again at once, and the settles still in flight.
  const lastSettled = useRef<Record<EntryFieldName, string>>({
    make: (initialValues?.make ?? "").trim(),
    model: (initialValues?.model ?? "").trim(),
    cartridge: (initialValues?.cartridge ?? "").trim(),
    caliber: (initialValues?.caliber ?? "").trim(),
    registrationForm: (initialValues?.registrationForm ?? "").trim(),
    registeredTo: (initialValues?.registeredTo ?? "").trim(),
    acquisitionSource: (initialValues?.acquisitionSource ?? "").trim(),
  });
  const derivedFrom = useRef<CaliberState["derivedFrom"]>(null);
  const settling = useRef(new Set<Promise<boolean>>());
  // 004 contracts/ui-entry.md §2: the note under a field whose value was snapped,
  // until the field is edited again.
  const [entryNotes, setEntryNotes] = useState<Partial<Record<EntryFieldName, string>>>({});
  // 004 contracts/ui-entry.md §4: the note under Action after a change of type
  // cleared it, until an action is chosen or the type changes again.
  const [actionNote, setActionNote] = useState("");
  const actionTypes = useActionTypes();
  // 029 FR-004: the storage location, which a mounted firearm takes from its host.
  const { locations } = useStorageLocations();
  const locationName = useLocationName();
  const mountedLocation = useHostLocation(disposed ? null : (form.mountedOn?.record ?? null));
  const formLocation = form.storageLocationId === "" ? null : Number(form.storageLocationId);
  // A resumed draft's location that no longer exists goes back to the saved
  // one (014 FR-020; 029 research.md §7).
  useEffect(() => {
    if (
      form.storageLocationId !== "" &&
      !locations.some((location) => String(location.id) === form.storageLocationId)
    ) {
      setForm((prev) => ({ ...prev, storageLocationId: pristine.storageLocationId }));
    }
    // When the locations change; the form's own choice is checked then.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [locations]);
  const firearmTypes = useFirearmTypes();
  const registrationClasses = useRegistrationClasses();
  // 005 FR-003: the fields the type in effect
  // omits; with no type chosen yet, none.
  const rulesFor = (typeId: string): FieldRules =>
    typeId === "" ? ALL_FIELDS_APPLY : firearmTypeOption(firearmTypes.types, Number(typeId));
  // The note under Type once, announced when a change of type makes a
  // recorded field be cleared at save (005 contracts/ui-registration.md §1).
  const [typeAnnouncement, setTypeAnnouncement] = useState("");
  const [touched, setTouched] = useState<Partial<Record<Field, boolean>>>({});
  const [submitted, setSubmitted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [serverError, setServerError] = useState<CommandFailure | null>(null);
  const formRef = useRef<HTMLFormElement>(null);
  const notesRef = useRef<HTMLTextAreaElement>(null);
  const accessoriesRef = useRef<HTMLTextAreaElement>(null);
  // Motion-free under prefers-reduced-motion: still marked, so the user can
  // see where to type, but neither animated nor smooth-scrolled.
  const [highlight, setHighlight] = useState<"animated" | "static" | null>(null);
  // Which part the guide is open at, or null while it is closed.
  const [guidePart, setGuidePart] = useState<GuidePart | null>(null);
  const [originGroupOpen, setOriginGroupOpen] = useState(() => hasOriginGroupValue(form));
  const [registrationGroupOpen, setRegistrationGroupOpen] = useState(
    () => focusField === "registration" || hasRegistrationValue(form),
  );
  const registrationClassRef = useRef<HTMLDivElement>(null);
  // 005 FR-012: set while the question about
  // discarding the registration details is open.
  const [confirmingClear, setConfirmingClear] = useState(false);
  const [physicalGroupOpen, setPhysicalGroupOpen] = useState(() =>
    hasPhysicalGroupValue(form, rulesFor(form.firearmTypeId)),
  );
  const originGuideButtonRef = useRef<HTMLButtonElement>(null);
  const registrationGuideButtonRef = useRef<HTMLButtonElement>(null);
  // 002 FR-010: set while the discard
  // confirmation is open, holding the origin the user picked and what it
  // would discard.
  const [pendingOrigin, setPendingOrigin] = useState<{
    next: Origin | "";
    discard: OriginDiscard;
  } | null>(null);
  // 002 FR-009: set when a save returns
  // ORIGINAL_MARKS_MATCH, holding the input to resend if confirmed.
  const [pendingWarning, setPendingWarning] = useState<{
    input: FirearmInput;
    message: string;
  } | null>(null);

  useEffect(() => {
    if (focusField !== "mounted") return;
    // From the record page's "Change what's mounted…" (014 FR-028).
    const field = document.getElementById("ff-mounted-add");
    field?.focus({ preventScroll: true });
    field?.scrollIntoView?.({ block: "center" });
  }, [focusField]);

  useEffect(() => {
    if (focusField !== "registration") return;
    // From the record page's Registration panel: the section is open, and
    // Registered as is focused.
    const field = registrationClassRef.current?.querySelector<HTMLElement>("button");
    const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    field?.focus({ preventScroll: true });
    field?.scrollIntoView?.({ block: "center", behavior: reduceMotion ? "auto" : "smooth" });
  }, [focusField]);

  useEffect(() => {
    const field = focusField === "notes" ? notesRef.current : accessoriesRef.current;
    if (!focusField || focusField === "registration" || focusField === "mounted" || !field) return;
    const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    field.focus({ preventScroll: true });
    field.scrollIntoView?.({ block: "center", behavior: reduceMotion ? "auto" : "smooth" });
    setHighlight(reduceMotion ? "static" : "animated");
    const timer = setTimeout(() => setHighlight(null), HIGHLIGHT_MS);
    return () => clearTimeout(timer);
  }, [focusField]);

  const rules = rulesFor(form.firearmTypeId);
  const clientErrors = validate(form, pristine, disposed, rules);
  const overLength = lengthErrors(form, disposed);
  const errorFor = (field: Field): string | undefined =>
    overLength[field] ??
    (touched[field] || submitted
      ? (clientErrors[field] ?? serverError?.fieldErrors?.[SERVER_FIELD[field] ?? field])
      : undefined);
  // Blurring an empty field doesn't flag it; "required" errors wait for a
  // submit attempt, so tabbing through the form isn't a wall of red.
  const touch = (field: Field) => () => {
    if (String(form[field]).trim() !== "") setTouched((t) => ({ ...t, [field]: true }));
  };

  function update<K extends Field>(key: K, value: FormState[K]) {
    setForm((prev) => ({ ...prev, [key]: value }));
  }

  /** Runs the caliber reducer (004 research.md §8) over the form's caliber
   * fields, for the type `prev` holds: 005 research.md §15 reads whether it
   * derives from the type list on each transition. `derivedFrom` is set before
   * a cartridge action, so this only reads it. */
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
      rulesFor(prev.firearmTypeId).caliberFromCartridge,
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

  /** 004 contracts/ui-entry.md §2–§3: settles an entry field, when it
   * was left or a suggestion was picked. Only text that changed since it was
   * last settled and, editing, differs from the saved value is sent (004 FR-014);
   * the answer is applied only if the field still holds what was sent.
   * Resolves whether the value was changed by snapping. A cartridge also
   * gets the caliber it derives. */
  function settle(field: EntryFieldName): Promise<boolean> {
    const text = latestForm.current[field];
    const trimmed = text.trim();
    if (trimmed === lastSettled.current[field]) return Promise.resolve(false);
    const previous = lastSettled.current[field];
    lastSettled.current[field] = trimmed;
    if (trimmed === "" || (initialValues && trimmed === (initialValues[field] ?? "").trim())) {
      // Cleared, or typed back to the saved value (never settled, 004 FR-014): a
      // derived caliber empties, an edited one loses its suggestion.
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

  /** The user typed in an entry field: its note goes (004 contracts/ui-entry.md §2). */
  function editEntry(field: EntryFieldName, text: string) {
    setEntryNotes((notes) => (notes[field] ? { ...notes, [field]: undefined } : notes));
    if (field === "caliber") applyCaliber({ type: "caliberTyped", caliber: text });
    else update(field, text);
  }

  /** The user picked a suggestion: the field takes it and settles at once. */
  function pickEntry(field: EntryFieldName, value: string) {
    flushSync(() => editEntry(field, value));
    void settle(field);
  }

  function leaveEntry(field: EntryFieldName) {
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
  const typeName = firearmTypeOption(firearmTypes.types, Number(form.firearmTypeId)).label;
  const isSuppressor = form.firearmTypeId !== "" && typeName === "Suppressor";
  const caliberHintText =
    caliberHint(caliberState) ?? (isSuppressor ? SUPPRESSOR_CALIBER_HINT : undefined);
  // What the type in effect will clear at save. Derived from the form, so it
  // disappears when the type changes back or the values are removed.
  const typeNote = clearedFieldsNote(
    typeName,
    rules,
    form,
    actionTypes.actions.find((action) => String(action.id) === form.actionTypeId)?.name,
  );
  const caliberGuessed = form.caliberMode === "derived" && form.caliberSource === "guess";

  /** 004 FR-019: an action the new type doesn't allow is cleared, with a note. An
   * allowed action is kept, silently. */
  function changeType(value: string) {
    const chosen = actionTypes.actions.find((action) => String(action.id) === form.actionTypeId);
    const next = rulesFor(value);
    // A type with no action keeps the value until save, with the note under
    // Type (005 research.md §2); 004's clearing is for a type that has actions.
    const allowed = actionsForType(actionTypes, value);
    const cleared =
      next.actionTypeApplies &&
      chosen !== undefined &&
      !allowed.some((action) => action.id === chosen.id);
    const typeLabel = firearmTypeOption(firearmTypes.types, Number(value)).label;
    setActionNote(
      cleared ? `${chosen.name} doesn't apply to a ${typeLabel}, so the action was cleared.` : "",
    );
    setTypeAnnouncement(clearedFieldsNote(typeLabel, next, form, chosen?.name));
    // 005 FR-002: the caliber is kept as entered; the reducer follows whether
    // the new type derives it.
    setForm((prev) =>
      withCaliber(
        { ...prev, firearmTypeId: value, actionTypeId: cleared ? "" : prev.actionTypeId },
        { type: "typeChanged" },
      ),
    );
  }

  /** 005 FR-012: Unspecified with details recorded asks first; another
   * classification keeps the details; Unspecified with none clears at once. */
  function changeRegistrationClass(value: string) {
    if (value !== NOT_RECORDED) {
      update("registrationClassId", value);
      return;
    }
    if (registrationDetailsSummary(form).length > 0) setConfirmingClear(true);
    else update("registrationClassId", "");
  }

  function discardRegistration() {
    setEntryNotes((notes) => ({ ...notes, registrationForm: undefined, registeredTo: undefined }));
    setForm((prev) => ({
      ...prev,
      registrationClassId: "",
      registrationForm: "",
      registrationApproved: "",
      registeredTo: "",
    }));
    setConfirmingClear(false);
  }

  function handleOriginChange(next: Origin | "") {
    const discard = originDiscard(form.origin, next, form);
    if (discard) {
      setPendingOrigin({ next, discard });
    } else {
      update("origin", next);
    }
  }

  /** 002 contracts/ui-identification.md §3:
   * lists what will be discarded, by name and recorded value. */
  function discardedValuesDescription(): string {
    const items: string[] = [];
    if (pendingOrigin?.discard === "importerAndMarks" && form.importerName.trim() !== "") {
      items.push(`the importer (${form.importerName.trim()})`);
    }
    if (
      (pendingOrigin?.discard === "country" || pendingOrigin?.discard === "importerAndMarks") &&
      form.countryOfManufacture.trim() !== ""
    ) {
      items.push(`the country of manufacture (${form.countryOfManufacture.trim()})`);
    }
    if (pendingOrigin?.discard === "importerAndMarks") {
      const marks = [form.originalMake, form.originalModel, form.originalSerialNumber]
        .map((v) => v.trim())
        .filter((v) => v !== "");
      if (marks.length > 0) {
        items.push(`the original maker's marks (${marks.join(", ")})`);
      }
    }
    return `Changing the origin will discard ${items.join(" and ")}. It can't be recovered once saved.`;
  }

  function confirmOriginChange() {
    if (!pendingOrigin) return;
    const { next, discard } = pendingOrigin;
    setForm((prev) => ({
      ...prev,
      origin: next,
      countryOfManufacture: "",
      importerName: discard === "importerAndMarks" ? "" : prev.importerName,
      originalMake: discard === "importerAndMarks" ? "" : prev.originalMake,
      originalModel: discard === "importerAndMarks" ? "" : prev.originalModel,
      originalSerialNumber: discard === "importerAndMarks" ? "" : prev.originalSerialNumber,
    }));
    setPendingOrigin(null);
  }

  // 014 FR-002, FR-019: one comparison drives the markers, Save, the quit
  // question and the pending changes kept at a lock.
  const changed = changedFields(pristine, form, MARKED_FIELDS, (field, state) =>
    storedValue(field, state, rulesFor(state.firearmTypeId), disposed),
  );
  const isDirty = changed.size > 0;
  const requestClose = useCloseGuard(isDirty, () => onCancel?.());

  /** The saved value as a revert names it (014 FR-010). */
  function savedDisplay(field: Field): string {
    const saved = pristine;
    const unspecified = (name: string | undefined) => name ?? "Unspecified";
    switch (field) {
      case "firearmTypeId":
        return savedText(firearmTypeOption(firearmTypes.types, Number(saved.firearmTypeId)).label);
      case "actionTypeId":
        return unspecified(
          actionTypes.actions.find((action) => String(action.id) === saved.actionTypeId)?.name,
        );
      case "registrationClassId":
        return unspecified(
          registrationClasses.classes.find((item) => String(item.id) === saved.registrationClassId)
            ?.name,
        );
      case "origin":
        return savedText(ORIGIN_OPTIONS.find((option) => option.value === saved.origin)?.label);
      case "condition":
        return savedText(
          CONDITION_OPTIONS.find((option) => option.value === saved.condition)?.label,
        );
      case "dispositionType":
        return savedText(
          DISPOSITION_TYPE_OPTIONS.find((option) => option.value === saved.dispositionType)?.label,
        );
      case "acquisitionType":
        return acquisitionTypeLabel(saved.acquisitionType || null) ?? "Not recorded";
      case "mountedOn":
        return saved.mountedOn ? savedText(recordNameText(saved.mountedOn)) : "Not mounted";
      case "storageLocationId":
        return savedText(
          saved.storageLocationId === ""
            ? NO_STORAGE_LOCATION
            : locationName(Number(saved.storageLocationId)),
        );
      case "noSerialAttested":
        return saved.noSerialAttested ? "Checked" : "Not checked";
      case "weightPounds": {
        const parsed = parseWeight(saved.weightPounds, saved.weightOunces);
        return parsed.ok && parsed.value != null ? formatWeight(parsed.value) : "Not recorded";
      }
      default:
        return savedText(String(saved[field]));
    }
  }

  /** 014 FR-011, FR-012: puts `field` back as saved, with what its change
   * cleared (still empty) and what the edit brought: its note, its error and,
   * for an entry field, its next re-spelling until it is edited again. */
  function revert(field: Field) {
    const saved = pristine;
    setTouched((t) => ({ ...t, [field]: false }));
    if (isEntryField(field)) {
      lastSettled.current[field] = saved[field].trim();
      setEntryNotes((notes) => ({ ...notes, [field]: undefined }));
    }
    // 014 FR-012: with the field back as saved, each field it hides takes its
    // saved value (nothing left behind that the record doesn't have), and each it
    // shows that is empty (cleared by the change) does too; one the user filled
    // in, still shown, keeps the user's value.
    const dependents = DEPENDENTS[field];
    if (dependents) {
      if (field === "firearmTypeId") {
        setActionNote("");
        setTypeAnnouncement("");
      }
      if (field === "origin") {
        setPendingOrigin(null);
      }
      setForm((prev) => {
        const next: Record<string, unknown> = { ...prev, [field]: saved[field] };
        const reverted = next as unknown as FormState;
        const rules = rulesFor(reverted.firearmTypeId);
        const refused = (dependent: Field) =>
          dependent === "actionTypeId" &&
          !actionsForType(actionTypes, reverted.firearmTypeId).some(
            (action) => String(action.id) === reverted.actionTypeId,
          );
        for (const dependent of dependents) {
          if (
            !shownUnder(dependent, reverted, rules) ||
            String(next[dependent]).trim() === "" ||
            refused(dependent)
          )
            next[dependent] = saved[dependent];
        }
        return reverted;
      });
      return;
    }
    switch (field) {
      case "weightPounds":
        setForm((prev) => ({
          ...prev,
          weightPounds: saved.weightPounds,
          weightOunces: saved.weightOunces,
        }));
        return;
      case "cartridge":
        derivedFrom.current = null;
        setForm((prev) => ({
          ...prev,
          cartridge: saved.cartridge,
          caliberSuggestion: "",
          caliberPrompt: "",
        }));
        return;
      case "caliber":
        setForm((prev) => ({
          ...prev,
          caliber: saved.caliber,
          caliberMode: saved.caliberMode,
          caliberSource: saved.caliberSource,
          caliberSuggestion: "",
          caliberPrompt: "",
        }));
        return;
      case "estimatedValue":
        updateAmount(saved.estimatedValue);
        return;
      case "valueUpdatedOn":
        setForm((prev) => ({
          ...prev,
          valueUpdatedOn: valueDateFor(
            prev.estimatedValue,
            saved.estimatedValue,
            saved.valueUpdatedOn,
          ),
          valueDateEdited: false,
        }));
        return;
      default:
        update(field, saved[field]);
    }
  }

  /** Whether a revert of `field` would show: the field is shown and can be
   * edited, and the form can show its saved value (an action the current type
   * doesn't allow can't be). Otherwise the change shows on the field that
   * hides or limits it, which is itself changed (014 FR-005, FR-014). */
  function revertShows(field: Field): boolean {
    if (!shownUnder(field, form, rules)) return false;
    if (field === "actionTypeId" && pristine.actionTypeId !== "") {
      return actionsForType(actionTypes, form.firearmTypeId).some(
        (action) => String(action.id) === pristine.actionTypeId,
      );
    }
    return true;
  }

  /** The marker and revert for a changed field of an edit form (014 FR-006,
   * FR-014): add forms have nothing saved to mark. */
  const changeFor = (field: Field): FieldChange | undefined =>
    initialValues && changed.has(field) && revertShows(field)
      ? { saved: savedDisplay(field), onRevert: () => revert(field) }
      : undefined;
  const groupChanged = (fields: readonly Field[]) =>
    initialValues != null && fields.some((field) => changed.has(field));

  // Closing or quitting asks about unsaved input first (specs/003 FR-010),
  // and a lock keeps it (003 FR-039).
  useDirtyForm({
    label: initialValues ? `${firearmName(initialValues)} (edit)` : "New firearm",
    isDirty,
    submit: save,
    draft: { ...target, values: form },
  });

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    // Nothing differs from what is saved: Save says so and does nothing (014 FR-016).
    if (initialValues && !isDirty) return;
    void save();
  }

  /** Validates and saves; resolves whether it was saved. */
  async function save(): Promise<boolean> {
    // 004 contracts/ui-entry.md §2: wait for any settle in flight, then settle
    // the field that has focus (Enter pressed inside it). If that changes its
    // value the note shows and nothing is saved: the user reviews the
    // change, then saves again.
    if (settling.current.size > 0) await Promise.all([...settling.current]);
    const focused = formRef.current?.contains(document.activeElement)
      ? document.activeElement?.closest<HTMLElement>("[data-field]")?.dataset.field
      : undefined;
    if (isEntryField(focused) && (await settle(focused))) return false;

    // What the form holds now, after any settle above changed it.
    const form = latestForm.current;
    const rules = rulesFor(form.firearmTypeId);
    const clientErrors = validate(form, pristine, disposed, rules);
    setSubmitted(true);
    const firstInvalid = FIELD_ORDER.find((field) => clientErrors[field]);
    if (firstInvalid) {
      if ((ORIGIN_GROUP_FIELDS as readonly Field[]).includes(firstInvalid)) {
        flushSync(() => setOriginGroupOpen(true));
      }
      if ((PHYSICAL_GROUP_FIELDS as readonly Field[]).includes(firstInvalid)) {
        flushSync(() => setPhysicalGroupOpen(true));
      }
      if ((REGISTRATION_GROUP_FIELDS as readonly Field[]).includes(firstInvalid)) {
        flushSync(() => setRegistrationGroupOpen(true));
      }
      focusFormField(formRef.current, firstInvalid);
      return false;
    }

    const weight = parseWeight(form.weightPounds, form.weightOunces);
    const weightTenths = weight.ok ? weight.value : null;

    const input: FirearmInput = {
      storageLocationId: form.storageLocationId === "" ? null : Number(form.storageLocationId),
      make: form.make.trim(),
      model: form.model.trim(),
      nickname: blankToNull(form.nickname),
      caliber: form.caliber.trim(),
      cartridge: blankToNull(form.cartridge),
      firearmTypeId: Number(form.firearmTypeId),
      actionTypeId:
        form.actionTypeId === "" || !rules.actionTypeApplies ? null : Number(form.actionTypeId),
      // A disposed record is never mounted (006 FR-014).
      mountedOn: disposed ? null : (form.mountedOn?.record ?? null),
      serialNumber: form.noSerialAttested ? null : form.serialNumber.trim(),
      noSerialAttested: form.noSerialAttested,
      notes: blankToNull(form.notes),
      accessories: blankToNull(form.accessories),
      barrelLengthHundredths: rules.barrelLengthApplies
        ? measure(parseInches, form.barrelLength)
        : null,
      overallLengthHundredths: measure(parseInches, form.overallLength),
      weightTenthsOz: weightTenths,
      capacity: form.capacity === "" || !rules.capacityApplies ? null : Number(form.capacity),
      finish: blankToNull(form.finish),
      condition: form.condition === "" ? null : form.condition,
      estimatedValue: dollars(form.estimatedValue),
      valueUpdatedOn: isoDate(form.valueUpdatedOn),
      verifiedOn: isoDate(form.verifiedOn),
      acquisitionType: form.acquisitionType || null,
      acquisitionSource: blankToNull(form.acquisitionSource),
      acquisitionDate: isoDate(form.acquisitionDate),
      acquisitionPrice: dollars(form.acquisitionPrice),
      status: initialValues?.status ?? "active",
      dispositionType: disposed ? (form.dispositionType as DispositionType) : null,
      dispositionRecipient: disposed ? form.dispositionRecipient.trim() : null,
      dispositionDate: disposed ? isoDate(form.dispositionDate) : null,
      dispositionPrice: disposed ? dollars(form.dispositionPrice) : null,
      insurancePolicyId: initialValues?.insurancePolicyId ?? null,
      scheduledCoverageAmount: initialValues?.scheduledCoverageAmount ?? null,
      origin: form.origin === "" ? null : form.origin,
      yearOfManufacture: form.yearOfManufacture === "" ? null : Number(form.yearOfManufacture),
      // What the origin hides is not sent, as it isn't compared (014 FR-005).
      countryOfManufacture:
        form.origin === "imported" ? blankToNull(form.countryOfManufacture) : null,
      importerName: importMarked(form.origin) ? blankToNull(form.importerName) : null,
      originalMake: importMarked(form.origin) ? blankToNull(form.originalMake) : null,
      originalModel: importMarked(form.origin) ? blankToNull(form.originalModel) : null,
      originalSerialNumber: importMarked(form.origin)
        ? blankToNull(form.originalSerialNumber)
        : null,
      // Details never outlive their classification (005 FR-009).
      registrationClassId:
        form.registrationClassId === "" ? null : Number(form.registrationClassId),
      registrationForm: form.registrationClassId === "" ? null : blankToNull(form.registrationForm),
      registrationApproved:
        form.registrationClassId === "" ? null : isoDate(form.registrationApproved),
      registeredTo: form.registrationClassId === "" ? null : blankToNull(form.registeredTo),
    };

    return submitInput(input);
  }

  /** A save rejected on a physical detail opens that group, so the error is
   * never hidden. The backend names the scaled fields (`SERVER_FIELD`). */
  function revealPhysicalGroupFor(error: CommandFailure) {
    const fieldErrors = error.fieldErrors;
    if (!fieldErrors) return;
    if (PHYSICAL_GROUP_FIELDS.some((field) => fieldErrors[SERVER_FIELD[field] ?? field])) {
      flushSync(() => setPhysicalGroupOpen(true));
    }
  }

  /** A save rejected on a field inside the Registration group opens it. */
  function revealRegistrationGroupFor(error: CommandFailure) {
    const fieldErrors = error.fieldErrors;
    if (!fieldErrors) return;
    if (REGISTRATION_GROUP_FIELDS.some((field) => fieldErrors[SERVER_FIELD[field] ?? field])) {
      flushSync(() => setRegistrationGroupOpen(true));
    }
  }

  /** A save rejected on a field inside the origin group opens it, so the
   * error is never hidden. An identity clash on the serial number points at
   * Year of manufacture (002 contracts/ui-identification.md §4): when no year is
   * recorded, open the group and bring the year into view. */
  function revealOriginGroupFor(error: CommandFailure) {
    const fieldErrors = error.fieldErrors;
    if (!fieldErrors) return;
    const clashNeedsYear = fieldErrors.serialNumber !== undefined && form.yearOfManufacture === "";
    if (!clashNeedsYear && !ORIGIN_GROUP_FIELDS.some((field) => fieldErrors[field])) return;
    flushSync(() => setOriginGroupOpen(true));
    if (clashNeedsYear) {
      const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
      formRef.current
        ?.querySelector('[data-field="yearOfManufacture"]')
        ?.scrollIntoView?.({ block: "nearest", behavior: reduceMotion ? "auto" : "smooth" });
    }
  }

  /** A save the backend refused on a field moves focus to the first such field
   * in the form's order, as a field the form's own check refused does. The
   * groups it sits in are open by now. An identity clash with no year points
   * at Year of manufacture, the place to act, so that takes the focus. */
  function focusRefusedField(error: CommandFailure) {
    const fieldErrors = error.fieldErrors;
    const refused = firstRefusedField(FIELD_ORDER, fieldErrors, SERVER_FIELD);
    if (!refused) return;
    const clashNeedsYear = refused === "serialNumber" && form.yearOfManufacture === "";
    focusFormField(formRef.current, clashNeedsYear ? "yearOfManufacture" : refused);
  }

  /** 002 FR-009, contracts/ui-identification.md
   * §4: an `ORIGINAL_MARKS_MATCH` opens a confirm-to-save dialog instead of
   * the usual error banner; every other failure behaves as before. */
  async function submitInput(input: FirearmInput, confirmedWarnings?: boolean): Promise<boolean> {
    setSubmitting(true);
    setServerError(null);
    try {
      await onSubmit(
        input,
        confirmedWarnings,
        disposed ? [] : mountChangesInput(latestForm.current.mounted, savedMounted),
      );
      return true;
    } catch (error) {
      if (error instanceof CommandFailure) {
        if (error.code === "ORIGINAL_MARKS_MATCH" && !confirmedWarnings) {
          setPendingWarning({ input, message: error.message });
        } else {
          flushSync(() => setServerError(error));
          revealOriginGroupFor(error);
          revealPhysicalGroupFor(error);
          revealRegistrationGroupFor(error);
          focusRefusedField(error);
        }
        return false;
      }
      throw error;
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <>
      <form ref={formRef} className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
        <div className="hd-dialog__body">
          {serverError && !serverError.fieldErrors && (
            <p className="hd-banner hd-banner--error hd-form-banner" role="alert">
              {serverError.message}
            </p>
          )}

          <section className="hd-form-section" aria-labelledby="ff-identification">
            <h3 className="hd-form-section__title" id="ff-identification">
              Identification
            </h3>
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
                  placeholder="e.g. Smith & Wesson"
                  autoFocus={!initialValues}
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
                  placeholder="e.g. Model 29"
                />
              </div>
            </div>

            <div data-field="nickname">
              <TextField
                label="Nickname"
                value={form.nickname}
                onChange={(e) => update("nickname", e.target.value)}
                error={errorFor("nickname")}
                change={changeFor("nickname")}
                fieldClassName="hd-field--half"
                hint="Optional. Tells apart firearms with the same make and model; each active firearm needs its own."
                placeholder="e.g. Range gun"
              />
            </div>

            <div data-field="firearmTypeId">
              <ChoiceCards
                label="Type"
                required
                value={form.firearmTypeId}
                onChange={(value) => {
                  changeType(value);
                  touch("firearmTypeId")();
                }}
                error={errorFor("firearmTypeId")}
                change={changeFor("firearmTypeId")}
                minCardWidth={140}
                options={firearmTypes.types.map((type) => ({
                  value: String(type.id),
                  label: type.name,
                  art: <TypeDrawing typeKey={type.genericThumbnailKey} crop />,
                }))}
                hint={
                  typeNote || (firearmTypes.failed && !errorFor("firearmTypeId"))
                    ? typeNote || TYPE_LIST_FAILED
                    : undefined
                }
              />
              <span className="hd-sr-only" role="status" aria-live="polite">
                {typeNote ? typeAnnouncement : ""}
              </span>
            </div>

            {/* 004 contracts/ui-entry.md §4: chosen from the fixed list only, and
                only from the actions the type allows. */}
            {rules.actionTypeApplies && (
              <div data-field="actionTypeId">
                <Select
                  key={form.firearmTypeId}
                  label="Action"
                  fieldClassName="hd-field--third"
                  value={form.actionTypeId === "" ? NOT_RECORDED : form.actionTypeId}
                  onValueChange={(value) => {
                    setActionNote("");
                    update("actionTypeId", value === NOT_RECORDED ? "" : value);
                  }}
                  options={[
                    { value: NOT_RECORDED, label: "Unspecified" },
                    ...actionsForType(actionTypes, form.firearmTypeId).map((action) => ({
                      value: String(action.id),
                      label: action.name,
                    })),
                  ]}
                  error={errorFor("actionTypeId")}
                  change={changeFor("actionTypeId")}
                  hint={actionNote || (actionTypes.failed ? ACTION_LIST_FAILED : undefined)}
                />
                <span className="hd-sr-only" role="status" aria-live="polite">
                  {actionNote}
                </span>
              </div>
            )}

            {/* 006 contracts/ui-accessories.md §4: after
                Type and Action. */}
            {!disposed && (
              <div data-field="mountedOn">
                <MountChooser
                  value={form.mountedOn}
                  onChange={(label) => update("mountedOn", label)}
                  record={initialValues ? { kind: "firearm", id: initialValues.id } : null}
                  hint="Only if this firearm is mounted on another firearm or an accessory, such as a suppressor on a rifle."
                  error={errorFor("mountedOn")}
                  change={changeFor("mountedOn")}
                  saved={pristine.mountedOn}
                  exclude={new Set(form.mounted.adds.map((add) => recordKey(add.label.record)))}
                />
              </div>
            )}
            {/* 029 FR-004: a mounted firearm is where its host is. */}
            <div data-field="storageLocationId">
              <LocationSelect
                value={mountedLocation !== undefined ? mountedLocation : formLocation}
                onChange={(id) => update("storageLocationId", id == null ? "" : String(id))}
                disabled={form.mountedOn != null && !disposed}
                hint={
                  form.mountedOn != null && !disposed
                    ? `It is wherever ${recordNameText(form.mountedOn)} is. Unmount it to choose another location.`
                    : "Where this firearm is kept."
                }
                error={errorFor("storageLocationId")}
                change={changeFor("storageLocationId")}
              />
            </div>
            {initialValues && !disposed && (
              <MountedEditor
                record={{ kind: "firearm", id: initialValues.id }}
                saved={savedMounted}
                changes={form.mounted}
                onChange={(mounted) => update("mounted", mounted)}
                mountedOn={form.mountedOn}
                addId="ff-mounted-add"
                error={errorFor("mounted")}
              />
            )}

            {/* 004 contracts/ui-entry.md §3: the
                cartridge, then the caliber it fills in, to its right. */}
            <div className="hd-form-grid hd-form-grid--2">
              <div data-field="cartridge">
                <EntryField
                  field="cartridge"
                  label={cartridgeLabel(typeName)}
                  value={form.cartridge}
                  onValueChange={(text) => editEntry("cartridge", text)}
                  onPick={(value) => pickEntry("cartridge", value)}
                  onLeave={() => leaveEntry("cartridge")}
                  note={entryNotes.cartridge}
                  error={errorFor("cartridge")}
                  change={changeFor("cartridge")}
                  hint={
                    isSuppressor
                      ? SUPPRESSOR_CARTRIDGE_HINT
                      : "Optional. The exact round it's chambered for, e.g. 9x19mm Parabellum."
                  }
                  placeholder={
                    isSuppressor ? "e.g. .300 Winchester Magnum" : "e.g. 9x19mm Parabellum"
                  }
                />
              </div>
              <div data-field="caliber" className="hd-form-stack">
                <EntryField
                  field="caliber"
                  id="ff-caliber"
                  label="Caliber"
                  required
                  value={form.caliber}
                  onValueChange={(text) => editEntry("caliber", text)}
                  onPick={(value) => pickEntry("caliber", value)}
                  onLeave={() => leaveEntry("caliber")}
                  note={entryNotes.caliber}
                  error={errorFor("caliber")}
                  change={changeFor("caliber")}
                  hint={caliberHintText}
                  placeholder={isSuppressor ? "e.g. .30" : "e.g. 9mm"}
                  trailing={
                    caliberGuessed && (
                      // 004 FR-005: marked as a guess in words, not by color alone.
                      <span className="hd-guess-tag" aria-describedby="ff-caliber-hint">
                        Guess
                      </span>
                    )
                  }
                />
                {form.caliberSuggestion && (
                  <p className="hd-caliber-suggestion">
                    <span>The cartridge suggests “{form.caliberSuggestion}”.</span>
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => applyCaliber({ type: "suggestionUsed" })}
                    >
                      Use {form.caliberSuggestion}
                    </Button>
                  </p>
                )}
              </div>
            </div>

            <div data-field="serialNumber" className="hd-form-stack">
              <TextField
                label="Serial number"
                required={!form.noSerialAttested}
                className="hd-serial"
                fieldClassName="hd-field--half"
                value={form.noSerialAttested ? "" : form.serialNumber}
                onChange={(e) => update("serialNumber", e.target.value)}
                onBlur={touch("serialNumber")}
                error={errorFor("serialNumber")}
                change={changeFor("serialNumber")}
                disabled={form.noSerialAttested}
                placeholder={form.noSerialAttested ? "None" : undefined}
                spellCheck={false}
              />
              <Checkbox
                label="This firearm has no serial number"
                hint="Only for firearms not required to have one: made before October 22, 1968, or homemade."
                checked={form.noSerialAttested}
                change={changeFor("noSerialAttested")}
                onCheckedChange={(checked) => {
                  update("noSerialAttested", checked);
                  touch("serialNumber")();
                }}
              />
            </div>

            <Disclosure
              title="Origin and year of manufacture"
              summary={originGroupOpen ? undefined : originGroupSummary(form)}
              open={originGroupOpen}
              onOpenChange={setOriginGroupOpen}
              changed={groupChanged(ORIGIN_GROUP_FIELDS)}
            >
              <div data-field="yearOfManufacture">
                <TextField
                  label="Year of manufacture"
                  inputMode="numeric"
                  autoComplete="off"
                  value={form.yearOfManufacture}
                  onChange={(e) =>
                    update("yearOfManufacture", e.target.value.replace(/\D/g, "").slice(0, 4))
                  }
                  onBlur={touch("yearOfManufacture")}
                  error={errorFor("yearOfManufacture")}
                  change={changeFor("yearOfManufacture")}
                  fieldClassName="hd-field--quarter"
                  hint="A single year, e.g. 1943. Put anything uncertain in Notes."
                  placeholder="e.g. 1943"
                />
              </div>
              <div className="hd-form-grid hd-form-grid--origin">
                <div data-field="origin" className="hd-form-stack">
                  <ChoiceCards
                    label="Origin"
                    value={form.origin}
                    onChange={handleOriginChange}
                    change={changeFor("origin")}
                    minCardWidth={150}
                    options={ORIGIN_OPTIONS}
                  />
                  <Button
                    ref={originGuideButtonRef}
                    className="hd-origin-guide__trigger"
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={() => setGuidePart("origin")}
                  >
                    How do I record this?
                  </Button>
                  {form.origin === "domestic" && (
                    <p className="hd-field__hint">
                      Made in the U.S. but stamped with an importer's name? Choose Re-imported.
                    </p>
                  )}
                </div>

                {form.origin === "imported" && (
                  <>
                    <div data-field="countryOfManufacture">
                      <TextField
                        label="Country of manufacture"
                        value={form.countryOfManufacture}
                        onChange={(e) => update("countryOfManufacture", e.target.value)}
                        onBlur={touch("countryOfManufacture")}
                        error={errorFor("countryOfManufacture")}
                        change={changeFor("countryOfManufacture")}
                      />
                    </div>
                    <div data-field="importerName">
                      <TextField
                        label="Importer"
                        value={form.importerName}
                        onChange={(e) => update("importerName", e.target.value)}
                        onBlur={touch("importerName")}
                        error={errorFor("importerName")}
                        change={changeFor("importerName")}
                      />
                    </div>
                  </>
                )}
                {form.origin === "reimported" && (
                  <>
                    <p className="hd-field hd-static-line" data-field="countryOfManufactureDisplay">
                      Country of manufacture: United States
                    </p>
                    <div data-field="importerName">
                      <TextField
                        label="Importer"
                        value={form.importerName}
                        onChange={(e) => update("importerName", e.target.value)}
                        onBlur={touch("importerName")}
                        error={errorFor("importerName")}
                        change={changeFor("importerName")}
                      />
                    </div>
                  </>
                )}
              </div>

              {importMarked(form.origin) && (
                <div className="hd-form-subgroup">
                  <fieldset className="hd-form-section hd-form-fieldset">
                    <legend className="hd-form-subgroup__title">Original maker's marks</legend>
                    <p className="hd-field__hint">
                      Only if the original maker's marks differ from the make, model and serial
                      number above, or you want both.
                    </p>
                    <div className="hd-form-grid hd-form-grid--3">
                      <div data-field="originalMake">
                        <TextField
                          label="Original maker"
                          value={form.originalMake}
                          onChange={(e) => update("originalMake", e.target.value)}
                          onBlur={touch("originalMake")}
                          error={errorFor("originalMake")}
                          change={changeFor("originalMake")}
                        />
                      </div>
                      <div data-field="originalModel">
                        <TextField
                          label="Original model"
                          value={form.originalModel}
                          onChange={(e) => update("originalModel", e.target.value)}
                          onBlur={touch("originalModel")}
                          error={errorFor("originalModel")}
                          change={changeFor("originalModel")}
                        />
                      </div>
                      <div data-field="originalSerialNumber">
                        <TextField
                          label="Original serial number"
                          value={form.originalSerialNumber}
                          onChange={(e) => update("originalSerialNumber", e.target.value)}
                          onBlur={touch("originalSerialNumber")}
                          error={errorFor("originalSerialNumber")}
                          change={changeFor("originalSerialNumber")}
                        />
                      </div>
                    </div>
                  </fieldset>
                </div>
              )}
            </Disclosure>
          </section>

          <section className="hd-form-section hd-form-section--folded">
            <Disclosure
              title="Registration"
              headingLevel={3}
              summary={
                registrationGroupOpen
                  ? undefined
                  : registrationGroupSummary(
                      form,
                      registrationClasses.classes.find(
                        (item) => String(item.id) === form.registrationClassId,
                      )?.name,
                    )
              }
              open={registrationGroupOpen}
              onOpenChange={setRegistrationGroupOpen}
              changed={groupChanged(REGISTRATION_GROUP_FIELDS)}
            >
              {/* 005 FR-014: a record of what the owner enters; nothing here
                  decides what is regulated. */}
              <p className="hd-form-note" role="note">
                HoploDex records what you enter here. It doesn't decide what is regulated or needs
                registering, and the law changes.
              </p>
              <Button
                ref={registrationGuideButtonRef}
                className="hd-origin-guide__trigger"
                type="button"
                variant="ghost"
                size="sm"
                onClick={() => setGuidePart("registration")}
              >
                How to record registrations
              </Button>
              <div data-field="registrationClassId" ref={registrationClassRef}>
                <Select
                  label="Registered as"
                  fieldClassName="hd-field--third"
                  value={form.registrationClassId === "" ? NOT_RECORDED : form.registrationClassId}
                  onValueChange={changeRegistrationClass}
                  options={[
                    { value: NOT_RECORDED, label: "Unspecified" },
                    ...registrationClasses.classes
                      .filter(
                        (item) => item.offered || item.id === initialValues?.registrationClassId,
                      )
                      .map((item) => ({ value: String(item.id), label: item.name })),
                  ]}
                  error={errorFor("registrationClassId")}
                  change={changeFor("registrationClassId")}
                  hint={registrationClasses.failed ? REGISTRATION_LIST_FAILED : undefined}
                />
              </div>
              {form.registrationClassId !== "" && (
                <div className="hd-form-grid hd-form-grid--registration">
                  <div data-field="registrationForm">
                    <EntryField
                      field="registrationForm"
                      label="Form"
                      value={form.registrationForm}
                      onValueChange={(text) => editEntry("registrationForm", text)}
                      onPick={(value) => pickEntry("registrationForm", value)}
                      onLeave={() => leaveEntry("registrationForm")}
                      note={entryNotes.registrationForm}
                      error={errorFor("registrationForm")}
                      change={changeFor("registrationForm")}
                      placeholder="e.g. Form 4"
                    />
                  </div>
                  <div data-field="registrationApproved">
                    <DateField
                      label="Approved"
                      value={form.registrationApproved}
                      max={todayIso()}
                      onValueChange={(text) => update("registrationApproved", text)}
                      onBlur={touch("registrationApproved")}
                      error={errorFor("registrationApproved")}
                      change={changeFor("registrationApproved")}
                      hint="The date on the approved form (the tax stamp date)."
                    />
                  </div>
                  <div data-field="registeredTo" className="hd-form-span-3">
                    <EntryField
                      field="registeredTo"
                      label="Registered to"
                      value={form.registeredTo}
                      onValueChange={(text) => editEntry("registeredTo", text)}
                      onPick={(value) => pickEntry("registeredTo", value)}
                      onLeave={() => leaveEntry("registeredTo")}
                      note={entryNotes.registeredTo}
                      error={errorFor("registeredTo")}
                      change={changeFor("registeredTo")}
                      hint="A person, trust or company, as named on the form."
                      placeholder="e.g. Smith Family Trust"
                    />
                  </div>
                </div>
              )}
            </Disclosure>
          </section>

          <section className="hd-form-section hd-form-section--folded">
            <Disclosure
              title="Physical details"
              headingLevel={3}
              summary={physicalGroupOpen ? undefined : physicalGroupSummary(form, rules)}
              open={physicalGroupOpen}
              onOpenChange={setPhysicalGroupOpen}
              changed={groupChanged(PHYSICAL_GROUP_FIELDS)}
            >
              <div className="hd-form-grid hd-form-grid--2">
                <div className="hd-form-pair">
                  {rules.barrelLengthApplies && (
                    <div data-field="barrelLength">
                      <DecimalField
                        label="Barrel length (in)"
                        value={form.barrelLength}
                        onValueChange={(text) => update("barrelLength", text)}
                        onBlur={touch("barrelLength")}
                        error={errorFor("barrelLength")}
                        change={changeFor("barrelLength")}
                        placeholder="e.g. 4.25"
                      />
                    </div>
                  )}
                  <div data-field="overallLength">
                    <DecimalField
                      label="Overall length (in)"
                      value={form.overallLength}
                      onValueChange={(text) => update("overallLength", text)}
                      onBlur={touch("overallLength")}
                      error={errorFor("overallLength")}
                      change={changeFor("overallLength")}
                      placeholder="e.g. 7.4"
                    />
                  </div>
                  <p className="hd-form-pair__hint">Saved to the nearest 0.01 in.</p>
                </div>
                <div className="hd-form-pair">
                  <div data-field="weightPounds">
                    <DecimalField
                      label="Weight (lb)"
                      value={form.weightPounds}
                      onValueChange={(text) => update("weightPounds", text)}
                      onBlur={touch("weightPounds")}
                      error={errorFor("weightPounds")}
                      change={changeFor("weightPounds")}
                      placeholder="e.g. 6.5"
                    />
                  </div>
                  <div data-field="weightOunces">
                    <DecimalField
                      label="Weight (oz)"
                      value={form.weightOunces}
                      onValueChange={(text) => update("weightOunces", text)}
                      onBlur={touch("weightOunces")}
                      error={errorFor("weightOunces")}
                      placeholder="e.g. 8"
                    />
                  </div>
                  <p className="hd-form-pair__hint">
                    Fill in either or both. Saved to the nearest 0.1 oz.
                  </p>
                </div>
              </div>
              <div className="hd-form-grid hd-form-grid--4">
                {rules.capacityApplies && (
                  <div data-field="capacity">
                    <TextField
                      label="Capacity"
                      inputMode="numeric"
                      autoComplete="off"
                      value={form.capacity}
                      onChange={(e) => update("capacity", e.target.value.replace(/\D/g, ""))}
                      onBlur={touch("capacity")}
                      error={errorFor("capacity")}
                      change={changeFor("capacity")}
                      hint="Rounds in the magazine, cylinder or tube."
                    />
                  </div>
                )}
                <div className="hd-form-span-2" data-field="finish">
                  <TextField
                    label="Finish"
                    value={form.finish}
                    onChange={(e) => update("finish", e.target.value)}
                    error={errorFor("finish")}
                    change={changeFor("finish")}
                    placeholder="e.g. Blued, Cerakote"
                    hint="Searchable."
                  />
                </div>
                <Select
                  label="Condition"
                  value={form.condition || NOT_RECORDED}
                  onValueChange={(value) =>
                    update("condition", value === NOT_RECORDED ? "" : (value as Condition))
                  }
                  options={[{ value: NOT_RECORDED, label: "Not recorded" }, ...CONDITION_OPTIONS]}
                  change={changeFor("condition")}
                />
              </div>
            </Disclosure>
          </section>

          <section className="hd-form-section" aria-labelledby="ff-value">
            <h3 className="hd-form-section__title" id="ff-value">
              Value and verification
            </h3>
            {/* 023 FR-004, FR-009 (023 contracts/ui-review-dates.md §3). */}
            <div className="hd-form-grid hd-form-grid--4 hd-form-grid--level">
              <div data-field="estimatedValue">
                <MoneyField
                  label="Estimated replacement value"
                  value={form.estimatedValue}
                  onValueChange={updateAmount}
                  onBlur={touch("estimatedValue")}
                  error={errorFor("estimatedValue")}
                  change={changeFor("estimatedValue")}
                  hint="What it would cost to replace today. Used to check insurance coverage."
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

          <section className="hd-form-section" aria-labelledby="ff-acquisition">
            <h3 className="hd-form-section__title" id="ff-acquisition">
              Acquisition
            </h3>
            <div className="hd-form-grid hd-form-grid--4">
              <Select
                label="How acquired"
                value={form.acquisitionType || NOT_RECORDED}
                onValueChange={(value) =>
                  update(
                    "acquisitionType",
                    value === NOT_RECORDED ? "" : (value as AcquisitionType),
                  )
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

          <section
            className="hd-form-section"
            aria-labelledby="ff-condition"
            data-highlight={highlight ?? undefined}
          >
            <h3 className="hd-form-section__title" id="ff-condition">
              Condition and accessories
            </h3>
            <div className="hd-form-grid hd-form-grid--2">
              <div data-field="notes">
                <TextArea
                  ref={notesRef}
                  label="Notes"
                  value={form.notes}
                  onChange={(e) => update("notes", e.target.value)}
                  error={errorFor("notes")}
                  change={changeFor("notes")}
                  limit={MAX_LONG_TEXT_CHARS}
                  hint="Condition, markings, repairs — anything worth recording. All of it is searchable."
                  rows={4}
                />
              </div>
              <div data-field="accessories">
                <TextArea
                  ref={accessoriesRef}
                  label="Accessories"
                  value={form.accessories}
                  onChange={(e) => update("accessories", e.target.value)}
                  error={errorFor("accessories")}
                  change={changeFor("accessories")}
                  limit={MAX_LONG_TEXT_CHARS}
                  hint="e.g. two magazines, original box, holster."
                  rows={4}
                />
              </div>
            </div>
          </section>

          {disposed && (
            <section className="hd-form-section" aria-labelledby="ff-disposition">
              <h3 className="hd-form-section__title" id="ff-disposition">
                Disposition
              </h3>
              <div className="hd-form-grid hd-form-grid--4">
                <div data-field="dispositionType">
                  <Select
                    label="What happened"
                    required
                    value={form.dispositionType || undefined}
                    onValueChange={(value) => update("dispositionType", value as DispositionType)}
                    options={DISPOSITION_TYPE_OPTIONS}
                    error={errorFor("dispositionType")}
                    change={changeFor("dispositionType")}
                  />
                </div>
                <div data-field="dispositionRecipient" className="hd-form-span-3">
                  <TextField
                    label="Transferred to"
                    required
                    value={form.dispositionRecipient}
                    onChange={(e) => update("dispositionRecipient", e.target.value)}
                    onBlur={touch("dispositionRecipient")}
                    error={errorFor("dispositionRecipient")}
                    change={changeFor("dispositionRecipient")}
                  />
                </div>
                <div data-field="dispositionDate">
                  <DateField
                    label="Date"
                    required
                    value={form.dispositionDate}
                    max={todayIso()}
                    onValueChange={(text) => update("dispositionDate", text)}
                    onBlur={touch("dispositionDate")}
                    error={errorFor("dispositionDate")}
                    change={changeFor("dispositionDate")}
                  />
                </div>
                <div data-field="dispositionPrice">
                  <MoneyField
                    label="Price received"
                    required
                    value={form.dispositionPrice}
                    onValueChange={(text) => update("dispositionPrice", text)}
                    onBlur={touch("dispositionPrice")}
                    error={errorFor("dispositionPrice")}
                    change={changeFor("dispositionPrice")}
                  />
                </div>
              </div>
            </section>
          )}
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
            {initialValues ? "Save changes" : "Add firearm"}
          </Button>
        </footer>
      </form>

      <IdentificationGuide
        open={guidePart !== null}
        onOpenChange={(open) => !open && setGuidePart(null)}
        part={guidePart ?? "origin"}
      />

      <ConfirmDialog
        open={confirmingClear}
        onOpenChange={setConfirmingClear}
        title="Discard the registration details?"
        description={discardRegistrationDescription(form)}
        confirmLabel="Discard details"
        cancelLabel="Keep them"
        onConfirm={discardRegistration}
      />

      <ConfirmDialog
        open={pendingOrigin !== null}
        onOpenChange={(open) => !open && setPendingOrigin(null)}
        title={
          pendingOrigin?.discard === "country"
            ? "Discard the country of manufacture?"
            : "Discard importer and original marks?"
        }
        description={pendingOrigin && discardedValuesDescription()}
        confirmLabel="Discard and change"
        onConfirm={confirmOriginChange}
      />

      <ConfirmDialog
        open={pendingWarning !== null}
        onOpenChange={(open) => !open && setPendingWarning(null)}
        title="Another firearm has the same original marks"
        description={pendingWarning?.message}
        confirmLabel="Save anyway"
        destructive={false}
        onConfirm={async () => {
          if (!pendingWarning) return;
          await submitInput(pendingWarning.input, true);
          setPendingWarning(null);
        }}
      />
    </>
  );
}
