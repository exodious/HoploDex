import { useEffect, useMemo, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
  Button,
  Checkbox,
  DateField,
  DecimalField,
  Dialog,
  Select,
  TextField,
  useCloseGuard,
} from "../../components";
import { parseDateInput, todayIso } from "../../lib/dates";
import { parseInches } from "../../lib/measure";
import { MAX_SHORT_TEXT_CHARS } from "../../lib/textLimits";
import { CommandFailure } from "../../services/tauriClient";
import {
  useAccessoryKinds,
  useCollection,
  useActionTypes,
  useFirearmTypes,
} from "../app/collectionStore";
import {
  caliberGuessed,
  caliberHint,
  caliberReducer,
  initialCaliberState,
} from "../firearms/caliberDerivation";
import type { CaliberAction, CaliberState } from "../firearms/caliberDerivation";
import { CaliberSuggestion, GuessTag } from "../firearms/CaliberMarks";
import { EntryField } from "../firearms/EntryField";
import { controlCharacterError, entryTextError, snapNote } from "../firearms/entryText";
import { settleEntry } from "../firearms/firearmsService";
import {
  ACQUISITION_TYPE_OPTIONS,
  CONDITION_OPTIONS,
  actionsForType,
  firearmTypeOption,
} from "../firearms/types";
import type { EntryFieldName } from "../firearms/types";
import type { RecordRef } from "../mounts/types";
import { useSessionScope } from "../session/sessionScope";
import { resumedValues, useDirtyForm, useResumedDraftTaken } from "../session/usePendingDraft";
import "../firearms/forms.css";
import { applyBulkEdit, previewBulkEdit } from "./bulkEditService";
import { BULK_EDIT_DRAFT } from "./draft";
import type { BulkEditCounts, BulkEditOutput, FieldChange, FieldKey } from "./types";
import {
  FIELD_LABELS,
  FIELD_ORDER,
  chosenText,
  countLine,
  dialogTitle,
  fieldApplies,
  plural,
  records,
} from "./words";
import "./bulkEdit.css";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";

/** Chosen in a list to clear the field. */
const NOT_RECORDED = "none";

/** The fields whose value is an entry with suggestions and snapping. */
const ENTRY_FIELDS: Partial<Record<FieldKey, EntryFieldName>> = {
  make: "make",
  model: "model",
  cartridge: "cartridge",
  caliber: "caliber",
  acquisitionSource: "acquisitionSource",
};

/** Make, Model and Type, and a firearm's Caliber, can't be cleared (035 FR-004). */
const REQUIRED: FieldKey[] = ["make", "model", "firearmTypeId", "accessoryKindId"];

/** Lists that can clear the field ("Not recorded"), so a value has to be chosen
 * before Apply: checking the row alone never clears it (035 FR-004, US1-6). */
const CHOOSE: FieldKey[] = ["actionTypeId", "condition", "acquisitionType"];

type Values = Record<FieldKey, string>;

const EMPTY: Values = {
  make: "",
  model: "",
  firearmTypeId: "",
  actionTypeId: "",
  accessoryKindId: "",
  caliber: "",
  cartridge: "",
  barrelLengthHundredths: "",
  capacity: "",
  finish: "",
  condition: "",
  acquisitionType: "",
  acquisitionSource: "",
  acquisitionDate: "",
};

export interface BulkEditDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The selected records, with disposed ones included (the backend leaves them out). */
  chosen: readonly RecordRef[];
  /** Runs when the edit has been applied; the dialog closes after it settles. */
  onApplied: (output: BulkEditOutput, fields: FieldKey[]) => Promise<void>;
  /** Where focus goes once it closes, when the opening button is gone (#315). */
  returnFocusTo?: () => HTMLElement | null | undefined;
}

/** "Edit…" from the selection bar (035 FR-001 to FR-010): each field is checked
 * to change, and a line under them counts what the edit would do. */
export function BulkEditDialog({
  open,
  onOpenChange,
  chosen,
  onApplied,
  returnFocusTo,
}: BulkEditDialogProps) {
  const firearms = chosen.filter((r) => r.kind === "firearm").length;
  const accessories = chosen.length - firearms;
  const [busy, setBusy] = useState(false);
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={dialogTitle(firearms, accessories)}
      description="Check each field to change, then choose its new value. Unchecked fields stay as they are. You can undo this right after."
      bare
      size="lg"
      returnFocusTo={returnFocusTo}
      dismissible={!busy}
    >
      <EditForm
        chosen={chosen}
        onApplied={onApplied}
        onCancel={() => onOpenChange(false)}
        busy={busy}
        setBusy={setBusy}
      />
    </Dialog>
  );
}

function EditForm({
  chosen,
  onApplied,
  onCancel,
  busy,
  setBusy,
}: Pick<BulkEditDialogProps, "chosen" | "onApplied"> & {
  onCancel: () => void;
  busy: boolean;
  setBusy: (busy: boolean) => void;
}) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const collection = useCollection();
  const types = useFirearmTypes();
  const actionTypes = useActionTypes();
  const kinds = useAccessoryKinds();
  const hasFirearms = chosen.some((r) => r.kind === "firearm");
  const hasAccessories = chosen.some((r) => r.kind === "accessory");
  const offered = FIELD_ORDER.filter(
    (field) =>
      (hasFirearms && fieldApplies(field, "firearm")) ||
      (hasAccessories && fieldApplies(field, "accessory")),
  );

  // What a lock kept (#496), or how the dialog opens.
  const [opening] = useState(() => {
    const kept = resumedValues(scope, BULK_EDIT_DRAFT, {
      ticked: [] as string[],
      values: EMPTY,
      caliberMode: "",
      caliberSource: "",
      caliberSuggestion: "",
    });
    // It comes from the database: only known fields, and only text, are taken.
    const values = { ...EMPTY };
    for (const field of FIELD_ORDER) {
      const value: unknown = (kept.values as Partial<Values> | null)?.[field];
      if (typeof value === "string") values[field] = value;
    }
    const ticked = offered.filter(
      (field) => Array.isArray(kept.ticked) && kept.ticked.includes(field),
    );
    const caliber: CaliberState = {
      ...initialCaliberState(values.caliber || undefined),
      ...(kept.caliberMode === "derived" && { mode: "derived" }),
      source: (kept.caliberSource || null) as CaliberState["source"],
      suggestion: kept.caliberSuggestion || null,
    };
    return { ticked, values, caliber };
  });
  const [ticked, setTicked] = useState<ReadonlySet<FieldKey>>(() => new Set(opening.ticked));
  const [values, setValues] = useState<Values>(opening.values);
  const [applied, setApplied] = useState(false);
  const [touched, setTouched] = useState<ReadonlySet<FieldKey>>(new Set());
  const [notes, setNotes] = useState<Partial<Record<FieldKey, string>>>({});
  const [caliber, setCaliber] = useState<CaliberState>(opening.caliber);
  const caliberNow = useRef(caliber);
  const [counts, setCounts] = useState<BulkEditCounts | null>(null);
  const [counting, setCounting] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const latest = useRef(values);

  // Whether Caliber follows the Cartridge: not for a Suppressor, whose caliber
  // is its bore (005 FR-002), so not when every selected firearm is one or the
  // type being set is one (035 FR-012).
  const recordsDerive = useMemo(() => {
    const names = chosen
      .filter((r) => r.kind === "firearm")
      .map((r) => collection.firearmsById.get(r.id)?.firearmTypeName)
      .filter((n): n is string => n !== undefined);
    if (names.length === 0 || names.length < chosen.length) return true;
    return names.some((name) => {
      const type = types.types.find((t) => t.name === name);
      return type ? type.caliberFromCartridge : true;
    });
  }, [chosen, collection.firearmsById, types.types]);
  const derivesFor = (type: string) =>
    type === "" ? recordsDerive : firearmTypeOption(types.types, Number(type)).caliberFromCartridge;
  // "" while no type is being set.
  const typeValue = ticked.has("firearmTypeId") ? values.firearmTypeId : "";
  const derives = useRef(true);
  derives.current = derivesFor(typeValue);

  function set(field: FieldKey, value: string) {
    latest.current = { ...latest.current, [field]: value };
    setValues(latest.current);
  }

  function runCaliber(action: CaliberAction) {
    const next = caliberReducer(caliberNow.current, action, derives.current);
    caliberNow.current = next;
    setCaliber(next);
    set("caliber", next.caliber);
  }

  const actionsOf = (type: string) =>
    firearmTypeOption(types.types, Number(type)).actionTypeApplies
      ? actionsForType(actionTypes, type)
      : [];

  /** The type being set is now `type`: as on the form, Caliber follows it, and
   * an action it doesn't allow is cleared (004 FR-019). */
  function changeType(type: string) {
    derives.current = derivesFor(type);
    if (!ticked.has("caliber") && caliberNow.current.mode === "derived") {
      caliberNow.current = { ...caliberNow.current, caliber: "" };
    }
    runCaliber({ type: "typeChanged" });
    const action = latest.current.actionTypeId;
    if (action === "" || action === NOT_RECORDED) return;
    if (!actionsOf(type).some((a) => String(a.id) === action)) set("actionTypeId", "");
  }

  function tick(field: FieldKey, on: boolean) {
    setTicked((prev) => {
      const next = new Set(prev);
      if (on) next.add(field);
      else next.delete(field);
      return next;
    });
    if (field === "firearmTypeId" && latest.current.firearmTypeId !== "") {
      changeType(on ? latest.current.firearmTypeId : "");
    }
  }

  function touch(field: FieldKey) {
    setTouched((prev) => (prev.has(field) ? prev : new Set(prev).add(field)));
  }

  /** The text of a field as the form settles it: snapped to the spelling the
   * collection or the catalog already has (004 FR-009), with its note. An
   * answer for text the field no longer holds is dropped. */
  async function settle(field: FieldKey, text: string): Promise<void> {
    const entry = ENTRY_FIELDS[field];
    const trimmed = text.trim();
    if (!entry) return;
    if (trimmed === "") {
      if (field === "cartridge") runCaliber({ type: "cartridgeCleared" });
      return;
    }
    try {
      const settled = await settleEntry(scope, entry, trimmed);
      if (latest.current[field].trim() !== trimmed) return;
      if (field === "cartridge") {
        runCaliber({
          type: "cartridgeSettled",
          cartridge: settled.value,
          derived: settled.derivedCaliber,
        });
      }
      if (settled.changedBy !== null) {
        setNotes((n) => ({ ...n, [field]: snapNote(settled.changedBy!, settled.value) }));
        if (field === "caliber") runCaliber({ type: "caliberTyped", caliber: settled.value });
        else set(field, settled.value);
      }
    } catch {
      // Only guidance: the backend still checks the value.
    }
  }

  function editEntry(field: FieldKey, text: string) {
    setNotes((n) => (n[field] ? { ...n, [field]: undefined } : n));
    if (field === "caliber") runCaliber({ type: "caliberTyped", caliber: text });
    else set(field, text);
  }

  function leaveEntry(field: FieldKey) {
    touch(field);
    if (field === "caliber") runCaliber({ type: "caliberLeft" });
    void settle(field, latest.current[field]);
  }

  // What is wrong with a ticked field, or nothing: the form's rules, so the
  // button waits on them (035 FR-002, FR-004). The backend stays the authority.
  function errorOf(field: FieldKey, v: Values): string | undefined {
    const value = v[field];
    const label = FIELD_LABELS[field];
    // A list that can clear has to be chosen from (035 FR-004, US1-6).
    if (CHOOSE.includes(field) && value === "") return `${label} is required.`;
    const required =
      REQUIRED.includes(field) || (field === "caliber" && hasFirearms && !hasAccessories);
    if (required && value.trim() === "") return `${label} is required.`;
    if (field === "caliber" && hasFirearms && value.trim() === "") return `${label} is required.`;
    if (ENTRY_FIELDS[field] && field !== "acquisitionSource") return entryTextError(label, value);
    if (field === "acquisitionSource") {
      const text = value.trim();
      if (Array.from(text).length > MAX_SHORT_TEXT_CHARS) {
        return `${label} can be at most ${MAX_SHORT_TEXT_CHARS} characters.`;
      }
      return controlCharacterError(label, text);
    }
    if (field === "finish" && Array.from(value.trim()).length > MAX_SHORT_TEXT_CHARS) {
      return `${label} can be at most ${MAX_SHORT_TEXT_CHARS} characters.`;
    }
    if (field === "barrelLengthHundredths") {
      const parsed = parseInches(value);
      return parsed.ok ? undefined : parsed.error;
    }
    if (field === "capacity" && value !== "" && !(Number(value) >= 1)) {
      return "Capacity must be at least 1.";
    }
    if (field === "acquisitionDate") {
      const parsed = parseDateInput(value);
      if (!parsed.ok) return parsed.error;
      if (parsed.iso && parsed.iso > todayIso()) return "The date can't be in the future.";
    }
    return undefined;
  }

  /** The changes the ticked fields make, in the order offered. */
  function changesOf(v: Values): FieldChange[] {
    const out: FieldChange[] = [];
    for (const field of offered) {
      if (!ticked.has(field)) continue;
      const text = v[field];
      let value: string | number | null;
      switch (field) {
        case "firearmTypeId":
        case "accessoryKindId":
          value = Number(text);
          break;
        case "actionTypeId":
          value = text === NOT_RECORDED ? null : Number(text);
          break;
        case "condition":
        case "acquisitionType":
          value = text === NOT_RECORDED ? null : text;
          break;
        case "barrelLengthHundredths": {
          const parsed = parseInches(text);
          value = parsed.ok ? parsed.value : null;
          break;
        }
        case "capacity":
          value = text === "" ? null : Number(text);
          break;
        case "acquisitionDate": {
          const parsed = parseDateInput(text);
          value = parsed.ok ? parsed.iso : null;
          break;
        }
        case "make":
        case "model":
          value = text.trim();
          break;
        default:
          value = text.trim() === "" ? null : text.trim();
      }
      out.push({ field, value });
    }
    return out;
  }

  const errors = useMemo(() => {
    const map: Partial<Record<FieldKey, string>> = {};
    for (const field of offered) {
      if (!ticked.has(field)) continue;
      const message = errorOf(field, values);
      if (message) map[field] = message;
    }
    return map;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ticked, values, hasFirearms, hasAccessories]);
  const valid = ticked.size > 0 && Object.keys(errors).length === 0;
  const request = useMemo(
    () => (valid ? changesOf(values) : []),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [valid, ticked, values],
  );
  const requestKey = JSON.stringify(request);

  // 035 FR-008: the counts follow the fields, once typing has paused. A
  // response for an older request is dropped.
  useEffect(() => {
    if (request.length === 0) {
      setCounts(null);
      setCounting(false);
      return;
    }
    let current = true;
    setCounting(true);
    const timer = window.setTimeout(() => {
      previewBulkEdit(scope, { records: [...chosen], fields: request })
        .then((result) => {
          if (!current) return;
          setCounts(result);
          setFailure(null);
        })
        .catch((e) => {
          if (!current) return;
          setCounts(null);
          setFailure(e instanceof CommandFailure ? e.message : "The edit couldn't be checked.");
        })
        .finally(() => {
          if (current) setCounting(false);
        });
    }, 250);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
    // `requestKey` stands for `request`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [requestKey, scope, chosen]);

  const changing = counts?.changing ?? 0;
  const canApply = valid && !counting && !busy && counts !== null && changing > 0;

  /** Applies the edit and resolves whether nothing typed is left unsaved.
   * With `counted`, the request the button named: a value that settles to
   * something else holds the edit back for another look. Without it, Save at a
   * close, switch or quit (#496), which counts for itself. */
  async function commit(counted?: string): Promise<boolean> {
    setBusy(true);
    try {
      // Settle what was typed last, so the edit carries the spelling the form would.
      for (const field of offered) {
        if (ticked.has(field) && ENTRY_FIELDS[field]) await settle(field, latest.current[field]);
      }
      const fields = changesOf(latest.current);
      const input = { records: [...chosen], fields };
      if (counted === undefined) {
        const result = await previewBulkEdit(scope, input);
        if (result.changing === 0) {
          setCounts(result);
          // Nothing to lose, unless a record refuses what was typed.
          return !result.leftOut.some((item) => item.kind === "refused");
        }
      } else if (JSON.stringify(fields) !== counted) {
        return false;
      }
      const output = await applyBulkEdit(scope, input);
      // Nothing is kept from here on, even while the list reloads.
      setApplied(true);
      await onApplied(
        output,
        fields.map((f) => f.field),
      );
      return true;
    } catch (e) {
      const why = e instanceof CommandFailure ? e.message : "The records couldn't be edited.";
      setFailure(`${why} Nothing was changed.`);
      return false;
    } finally {
      setBusy(false);
    }
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (canApply) void commit(requestKey);
  }

  // Cancel, Escape and × ask "Discard changes?", closing or quitting asks to
  // save, and a lock keeps the input (#496).
  const isDirty = ticked.size > 0 && !applied;
  const requestClose = useCloseGuard(isDirty, onCancel);
  const ids = useMemo(() => {
    const of = (kind: RecordRef["kind"]) => [
      ...new Set(chosen.filter((r) => r.kind === kind).map((r) => r.id)),
    ];
    return { firearmIds: of("firearm"), accessoryIds: of("accessory") };
  }, [chosen]);
  useDirtyForm({
    label: `${chosenText(ids.firearmIds.length, ids.accessoryIds.length)} (edit)`,
    isDirty,
    submit: () => {
      // Shows what is missing.
      setTouched(new Set(offered));
      return valid && !busy ? commit() : Promise.resolve(false);
    },
    draft: {
      ...BULK_EDIT_DRAFT,
      values: {
        ...ids,
        ticked: [...ticked],
        values,
        caliberMode: caliber.mode,
        caliberSource: caliber.source ?? "",
        caliberSuggestion: caliber.suggestion ?? "",
      },
    },
  });
  useResumedDraftTaken(BULK_EDIT_DRAFT);

  const lines = counts
    ? countLine(counts, new Set(chosen.map((r) => `${r.kind}:${r.id}`)).size)
    : [];
  const shownError = (field: FieldKey) =>
    touched.has(field) || (errors[field] && !errors[field]!.endsWith("is required."))
      ? errors[field]
      : undefined;

  function row(field: FieldKey, control: React.ReactNode) {
    return (
      <div className="hd-bulk-row" data-field={field} key={field}>
        <Checkbox
          label={`Change ${FIELD_LABELS[field].toLowerCase()}`}
          hideLabel
          checked={ticked.has(field)}
          onCheckedChange={(on) => tick(field, on)}
        />
        <div className="hd-bulk-row__control">{control}</div>
      </div>
    );
  }

  const off = (field: FieldKey) => !ticked.has(field);
  function control(field: FieldKey): React.ReactNode {
    const entry = ENTRY_FIELDS[field];
    if (entry) {
      const isCaliber = field === "caliber";
      const hidden = isCaliber && off(field);
      const input = (
        <EntryField
          id={isCaliber ? "be-caliber" : undefined}
          field={entry}
          label={FIELD_LABELS[field]}
          disabled={off(field)}
          value={hidden ? "" : values[field]}
          onValueChange={(text) => editEntry(field, text)}
          onPick={(value) => {
            editEntry(field, value);
            void settle(field, value);
          }}
          onLeave={() => leaveEntry(field)}
          note={hidden ? undefined : notes[field]}
          error={shownError(field)}
          hint={isCaliber && !hidden ? caliberHint(caliber) : undefined}
          trailing={
            isCaliber && !hidden && caliberGuessed(caliber) && <GuessTag fieldId="be-caliber" />
          }
          make={field === "model" && ticked.has("make") ? values.make : undefined}
          placeholder={ticked.has(field) ? undefined : "Unchanged"}
        />
      );
      if (!isCaliber) return input;
      return (
        <div className="hd-form-stack">
          {input}
          {!hidden && caliber.suggestion && (
            <CaliberSuggestion
              suggestion={caliber.suggestion}
              onUse={() => runCaliber({ type: "suggestionUsed" })}
            />
          )}
        </div>
      );
    }
    switch (field) {
      case "firearmTypeId":
        return (
          <Select
            label={FIELD_LABELS[field]}
            disabled={off(field)}
            value={values.firearmTypeId || undefined}
            onValueChange={(v) => {
              set("firearmTypeId", v);
              changeType(v);
              touch(field);
            }}
            options={types.types.map((t) => ({ value: String(t.id), label: t.name }))}
            placeholder={off(field) ? "Unchanged" : "Choose a type…"}
            error={shownError(field)}
          />
        );
      case "actionTypeId":
        return (
          <Select
            label={FIELD_LABELS[field]}
            disabled={off(field)}
            value={values.actionTypeId}
            onValueChange={(v) => set("actionTypeId", v)}
            options={[
              { value: NOT_RECORDED, label: "Not recorded" },
              ...actionsOf(typeValue).map((a) => ({
                value: String(a.id),
                label: a.name,
              })),
            ]}
            placeholder={off(field) ? "Unchanged" : "Choose an action…"}
            error={shownError(field)}
          />
        );
      case "accessoryKindId":
        return (
          <Select
            label={FIELD_LABELS[field]}
            disabled={off(field)}
            value={values.accessoryKindId || undefined}
            onValueChange={(v) => {
              set("accessoryKindId", v);
              touch(field);
            }}
            options={kinds.kinds
              .filter((k) => k.offered)
              .map((k) => ({ value: String(k.id), label: k.name }))}
            placeholder={off(field) ? "Unchanged" : "Choose a kind…"}
            error={shownError(field)}
          />
        );
      case "condition":
        return (
          <Select
            label={FIELD_LABELS[field]}
            disabled={off(field)}
            value={values.condition || undefined}
            onValueChange={(v) => set("condition", v)}
            options={[
              { value: NOT_RECORDED, label: "Not recorded" },
              ...CONDITION_OPTIONS.map((o) => ({ value: o.value, label: o.label })),
            ]}
            placeholder={off(field) ? "Unchanged" : "Choose a condition…"}
            error={shownError(field)}
          />
        );
      case "acquisitionType":
        return (
          <Select
            label={FIELD_LABELS[field]}
            disabled={off(field)}
            value={values.acquisitionType || undefined}
            onValueChange={(v) => set("acquisitionType", v)}
            options={[
              { value: NOT_RECORDED, label: "Not recorded" },
              ...ACQUISITION_TYPE_OPTIONS.map((o) => ({ value: o.value, label: o.label })),
            ]}
            placeholder={off(field) ? "Unchanged" : "Choose how it was acquired…"}
            error={shownError(field)}
          />
        );
      case "barrelLengthHundredths":
        return (
          <DecimalField
            label={FIELD_LABELS[field]}
            fieldClassName="hd-field--third"
            disabled={off(field)}
            value={values.barrelLengthHundredths}
            onValueChange={(text) => set("barrelLengthHundredths", text)}
            error={errors.barrelLengthHundredths}
            placeholder={off(field) ? "Unchanged" : "Inches, e.g. 4.25; blank for none"}
          />
        );
      case "capacity":
        return (
          <TextField
            label={FIELD_LABELS[field]}
            fieldClassName="hd-field--third"
            disabled={off(field)}
            inputMode="numeric"
            autoComplete="off"
            value={values.capacity}
            onChange={(e) => set("capacity", e.target.value.replace(/\D/g, ""))}
            error={errors.capacity}
            placeholder={off(field) ? "Unchanged" : "Rounds; blank for none"}
          />
        );
      case "finish":
        return (
          <TextField
            label={FIELD_LABELS[field]}
            disabled={off(field)}
            value={values.finish}
            onChange={(e) => set("finish", e.target.value)}
            error={errors.finish}
            placeholder={off(field) ? "Unchanged" : "e.g. Blued, Cerakote; blank for none"}
          />
        );
      case "acquisitionDate":
        return (
          <DateField
            label={FIELD_LABELS[field]}
            fieldClassName="hd-field--third"
            disabled={off(field)}
            value={values.acquisitionDate}
            max={todayIso()}
            onValueChange={(text) => set("acquisitionDate", text)}
            error={errors.acquisitionDate}
            placeholder={off(field) ? "Unchanged" : undefined}
          />
        );
      default:
        return null;
    }
  }

  const selected = new Set(chosen.map((r) => `${r.kind}:${r.id}`)).size;
  const applyLabel = counts
    ? `Apply to ${plural(
        changing,
        hasFirearms && !hasAccessories
          ? "firearm"
          : hasAccessories && !hasFirearms
            ? "accessory"
            : "record",
        hasFirearms && !hasAccessories
          ? "firearms"
          : hasAccessories && !hasFirearms
            ? "accessories"
            : "records",
      )}`
    : "Apply";

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {offered.map((field) => row(field, control(field)))}
      </div>
      <footer className="hd-dialog__footer">
        <div className="hd-dialog__footer-note hd-bulk-summary" role="status" aria-live="polite">
          {failure ? (
            <p className="hd-form-note hd-bulk-summary__error">{failure}</p>
          ) : counting ? (
            <p className="hd-form-note">Counting…</p>
          ) : counts ? (
            lines.map((line) => (
              <p className="hd-form-note" key={line}>
                {line}
              </p>
            ))
          ) : (
            <p className="hd-form-note">{`${records(selected)} selected. Check a field to see what changes.`}</p>
          )}
        </div>
        <Button variant="secondary" onClick={requestClose} disabled={busy}>
          Cancel
        </Button>
        <Button variant="primary" type="submit" disabled={!canApply} pending={busy}>
          {applyLabel}
        </Button>
      </footer>
    </form>
  );
}
