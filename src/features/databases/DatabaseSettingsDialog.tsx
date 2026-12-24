import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import { withIdlePaused } from "../session/useIdleActivity";
import {
  Button,
  ChangedMark,
  Checkbox,
  ConfirmDialog,
  Dialog,
  NumberField,
  ProgressBar,
  savedText,
  SegmentedControl,
  Select,
  UNREADABLE,
  useCloseGuard,
  useToast,
  DialogLoading,
} from "../../components";
import type { FieldChange } from "../../components";
import { firstRefusedField, focusFormField } from "../../lib/formFocus";
import { CommandFailure } from "../../services/tauriClient";
import { useSessionScope } from "../session/sessionScope";
import { chooseDocumentOpening, useDocumentOpening } from "../media/documentOpening";
import type { DocumentOpening } from "../media/types";
import * as databasesService from "./databasesService";
import { folderOf, joinPath } from "./paths";
import { DatabaseGuideLink } from "./DatabaseGuide";
import { PhotoStorageChoices } from "./PhotoStorageChoices";
import { PHOTO_DETAILS, PHOTO_SIZES } from "./photoStorageOptions";
import { ExistingBackupsDialog } from "./ExistingBackupsDialog";
import { minutesLabel, PASSPHRASE_PERIODS, unavailableNote } from "./settings";
import { formatDateTime } from "../../lib/dates";
import { hasRunOut } from "./types";
import type {
  BackupLocationInput,
  BackupSettingsInput,
  BackupSettingsSaved,
  CollectionSettings,
  CountProgress,
  DatabaseStatus,
  ExistingBackupsChoice,
  ExistingBackupsOutcome,
  OldLocationBackups,
  PassphraseTerm,
} from "./types";
import { FlatpakReachNote } from "./FlatpakReachNote";
import "../firearms/forms.css";
import "./databases.css";

/** The idle durations offered, in minutes (003 FR-034). */
const IDLE_MINUTES = [1, 2, 5, 10, 15, 30];

/** How many backups may be kept: 1 to the backend's `MAX_KEEP_COUNT`
 * (src-tauri/core/src/models/database.rs), which stays the authority. */
const MIN_KEEP_COUNT = 1;
const MAX_KEEP_COUNT = 100;

/** What backups are and aren't (003 FR-029), said wherever they are set up. */
const BACKUP_STATEMENTS = [
  "Each backup is a complete copy of the collection.",
  "A backup opens only with the passphrase you had when it was made.",
  "Firearms you delete stay in earlier backups until those backups are removed.",
  "Backups on the same disk as the database don't protect against losing that disk.",
];

export interface DatabaseSettingsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  status: DatabaseStatus;
  /** The settings were saved. */
  onSaved: (settings: CollectionSettings) => void;
  /** "Restore from a backup…" was chosen. */
  onRestore: () => void;
  /** The passphrase was saved on this computer or forgotten, or a lock choice
   * was saved: the status is to be read again. */
  onPassphraseSavedChange: () => void;
}

/** The open database's settings (003 contracts/ui-databases.md §7): its
 * backups, where they go and how many are kept (003 FR-024, FR-026), what they
 * are (003 FR-029), restoring from one, and deleting them all, and whether
 * this computer remembers its passphrase (003 FR-017), which all apply with
 * Save, like every other form, and which Cancel discards. Save waits until
 * something differs from what is saved (#34). When this computer locks (003
 * FR-034, FR-038) is saved as soon as it is chosen, and Cancel leaves it saved
 * (043 FR-010), as is how long a saved passphrase may be used (044 FR-002). */
export function DatabaseSettingsDialog({
  open,
  onOpenChange,
  status,
  onSaved,
  onRestore,
  onPassphraseSavedChange,
}: DatabaseSettingsDialogProps) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Database settings"
      description={
        <>
          The database file is <span className="hd-privacy-note__path">{status.path}</span>
        </>
      }
      bare
    >
      {/* Mounted only while open, so every opening starts from what is saved. */}
      <SettingsForm
        status={status}
        onSaved={(settings, keepOpen) => {
          onSaved(settings);
          if (!keepOpen) onOpenChange(false);
        }}
        onCancel={() => onOpenChange(false)}
        onRestore={onRestore}
        onPassphraseSavedChange={onPassphraseSavedChange}
      />
    </Dialog>
  );
}

type Errors = Partial<Record<"keepCount" | "location", string>>;

/** The order the fields are read in, for the first one refused to take the focus. */
const FIELD_ORDER = ["keepCount", "location"] as const satisfies readonly (keyof Errors)[];

/** Why a move left backups at the old location (003 FR-026). */
type LeftBehind = NonNullable<Extract<ExistingBackupsOutcome, { action: "move" }>["leftBehind"]>;

/** The warning shown when a move left backups behind
 * (003 contracts/ui-databases.md §7 "Afterwards"). */
function leftBehindText(moved: number, left: LeftBehind, newFolder: string): string {
  const because = {
    nameTaken: `because a backup with the same name is already in ${newFolder}`,
    locationUnavailable: `because ${newFolder} became unavailable`,
    insufficientSpace: "because there wasn't enough space there",
    io: "because of an error",
  }[left.reason];
  const one = left.count === 1;
  return `${moved} ${moved === 1 ? "backup was" : "backups were"} moved. ${left.count} ${one ? "is" : "are"} still in ${left.folder} ${because}. HoploDex no longer manages ${one ? "it" : "them"} there.`;
}

/** What this computer is to do with the passphrase on Save (#34): remember it (asking for it
 * then), forget the saved one, or nothing. */
type PassphraseChoice = "remember" | "forget" | null;

/** Where the location shown came from: what is saved, or a change not yet
 * saved. */
interface ShownLocation {
  input: BackupLocationInput;
  path: string;
  available: boolean;
  unavailableReason?: "outOfReach";
  /** The default folder is shown because the saved one isn't set up on this
   * computer yet. */
  chosenElsewhere?: boolean;
}

function SettingsForm({
  status,
  onSaved,
  onCancel,
  onRestore,
  onPassphraseSavedChange,
}: {
  status: DatabaseStatus;
  /** `keepOpen` when the result stays in the dialog. */
  onSaved: (settings: CollectionSettings, keepOpen?: boolean) => void;
  onCancel: () => void;
  onRestore: () => void;
  onPassphraseSavedChange: () => void;
}) {
  const scope = useSessionScope();
  const saved = status.settings.backups;
  const defaultFolder = joinPath(folderOf(status.path), "HoploDex backups");
  // A folder not set up on this computer stays saved as it is: saving sends "current".
  const savedLocation = (): ShownLocation => ({
    input:
      saved.location.kind === "default" && !saved.location.chosenElsewhere
        ? { kind: "default" }
        : { kind: "current" },
    path: saved.location.path,
    available: saved.location.available,
    unavailableReason: saved.location.unavailableReason,
    chosenElsewhere: saved.location.chosenElsewhere,
  });
  const toast = useToast();
  const [enabled, setEnabled] = useState(saved.enabled);
  const [keepCount, setKeepCount] = useState(String(saved.keepCount));
  const [location, setLocation] = useState<ShownLocation>(savedLocation);
  // This computer's lock settings (043): saved as chosen, not with Save.
  const [lock, setLock] = useState(status.settings.lock);
  const [lockPending, setLockPending] = useState(false);
  // 044: this computer's period for saved passphrases, saved as chosen, and where this
  // database's stands in it. Read again whenever the status is, as after a passphrase change.
  const [period, setPeriod] = useState({
    days: status.passphrasePeriodDays ?? null,
    term: status.passphraseTerm ?? null,
  });
  const [periodPending, setPeriodPending] = useState(false);
  useEffect(() => {
    setPeriod({
      days: status.passphrasePeriodDays ?? null,
      term: status.passphraseTerm ?? null,
    });
  }, [status.passphrasePeriodDays, status.passphraseTerm]);
  // 023 FR-013: how old a value or a verification may get.
  const [review, setReview] = useState(status.settings.review);
  // 040 FR-007: how added photos are stored, unanswered until chosen.
  const [photos, setPhotos] = useState(status.settings.photos);
  // This computer's keyring is staged like the rest: nothing touches it until Save. The saved
  // state is kept here, so it reads right as soon as Save has changed it.
  const [passphraseSaved, setPassphraseSaved] = useState(status.passphraseSaved);
  const [passphraseChoice, setPassphraseChoice] = useState<PassphraseChoice>(null);
  const [note, setNote] = useState<string | null>(null);
  const [errors, setErrors] = useState<Errors>({});
  const [serverError, setServerError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const formRef = useRef<HTMLFormElement>(null);
  // The field that was refused, to focus once Save is through and the form is
  // enabled again (a disabled field can't take focus).
  const [refused, setRefused] = useState<keyof Errors | null>(null);

  useEffect(() => {
    if (saving || !refused) return;
    focusFormField(formRef.current, refused);
    setRefused(null);
  }, [saving, refused]);
  // A changed location with backups at the old one (003 FR-026, US3-4a), or an
  // old one that can't be reached (003 US3-4b): nothing is saved until answered.
  const [question, setQuestion] = useState<OldLocationBackups | null>(null);
  const [unreachable, setUnreachable] = useState<string | null>(null);
  const continuing = useRef(false);
  const [leftBehind, setLeftBehind] = useState<string | null>(null);

  async function chooseFolder() {
    let chosen;
    try {
      // The backend opens the chooser and keeps its answer: the page sends only its token.
      chosen = await withIdlePaused(() => databasesService.chooseBackupFolder(scope));
    } catch (e) {
      setErrors((current) => ({
        ...current,
        location: e instanceof CommandFailure ? e.message : "The folder couldn't be chosen.",
      }));
      return;
    }
    if (!chosen) return;
    setLocation({
      input: { kind: "chosen", token: chosen.token },
      path: chosen.path,
      available: true,
    });
    setErrors((current) => ({ ...current, location: undefined }));
  }

  function useDefault() {
    setLocation({ input: { kind: "default" }, path: defaultFolder, available: true });
    setErrors((current) => ({ ...current, location: undefined }));
  }

  function backupInput(existingBackups?: ExistingBackupsChoice): BackupSettingsInput {
    return {
      enabled,
      keepCount: enabled ? Number(keepCount.trim()) : saved.keepCount,
      location: enabled ? location.input : savedLocation().input,
      ...(existingBackups ? { existingBackups } : {}),
    };
  }

  /** Saves a lock choice for this computer at once (043 FR-010). The control stays at the old
   * value, busy, until the backend has answered, and stays there if it refused. */
  async function chooseLock(next: CollectionSettings["lock"]) {
    setLockPending(true);
    try {
      setLock((await databasesService.updateLockSettings(scope, next)).lock);
      onPassphraseSavedChange();
    } catch (e) {
      toast(e instanceof CommandFailure ? e.message : "The setting couldn't be saved.", "error");
    } finally {
      setLockPending(false);
    }
  }

  /** Saves the passphrase period for this computer at once (044 FR-002), as a lock choice. */
  async function choosePeriod(days: number | null) {
    setPeriodPending(true);
    try {
      const next = await databasesService.updatePassphrasePeriod(scope, days);
      setPeriod({
        days: next.passphrasePeriodDays ?? null,
        term: next.passphraseTerm ?? null,
      });
      onPassphraseSavedChange();
    } catch (e) {
      toast(e instanceof CommandFailure ? e.message : "The setting couldn't be saved.", "error");
    } finally {
      setPeriodPending(false);
    }
  }

  function showSaveError(e: unknown) {
    if (e instanceof CommandFailure && e.fieldErrors) {
      setErrors(e.fieldErrors);
      // As every form does (the constitution's UI consistency): the first
      // field the backend refused takes the focus.
      setRefused(firstRefusedField(FIELD_ORDER, e.fieldErrors) ?? null);
    } else
      setServerError(e instanceof CommandFailure ? e.message : "The settings couldn't be saved.");
  }

  /** The backup settings are through: the review and photo settings follow, then what
   * happened to the old location's backups is said (003 contracts/ui-databases.md
   * §7 "Afterwards"). */
  async function finish(backupsSaved: BackupSettingsSaved, oldFolder?: string) {
    let settings = backupsSaved.settings;
    if (changes.valueMonths || changes.verificationMonths) {
      settings = await databasesService.updateReviewSettings(scope, review);
    }
    if (changes.photoSize || changes.photoDetails) {
      settings = await databasesService.updatePhotoSettings(scope, photos);
    }
    const outcome = backupsSaved.existingBackups;
    if (outcome?.action === "move" && outcome.leftBehind) {
      // The location is saved, so the result stays here.
      setLeftBehind(leftBehindText(outcome.movedCount, outcome.leftBehind, location.path));
      if (location.input.kind === "chosen")
        setLocation({ ...location, input: { kind: "current" } });
      onSaved(settings, true);
      return;
    }
    if (outcome?.action === "move") toast(`The backups were moved to ${location.path}.`);
    else if (outcome?.action === "delete" && oldFolder)
      toast(`The backups at ${oldFolder} were deleted.`);
    onSaved(settings);
  }

  /** Saves the backup, review and photo settings, backup settings first: the others wait until those
   * are through, which may take a question and a move first. Nothing is sent when they are what
   * is saved, as when only the passphrase was staged. */
  async function save(existingBackups?: ExistingBackupsChoice) {
    setServerError(null);
    setLeftBehind(null);
    setSaving(true);
    try {
      if (!settingsDirty) {
        onSaved(status.settings);
        return;
      }
      await finish(
        await databasesService.updateBackupSettings(scope, backupInput(existingBackups)),
      );
    } catch (e) {
      const details = e instanceof CommandFailure ? (e.details ?? {}) : {};
      if (e instanceof CommandFailure && e.code === "BACKUPS_AT_OLD_LOCATION")
        setQuestion(details as unknown as OldLocationBackups);
      else if (e instanceof CommandFailure && e.code === "OLD_BACKUP_LOCATION_UNAVAILABLE")
        setUnreachable(String(details.folder));
      else showSaveError(e);
    } finally {
      setSaving(false);
    }
  }

  /** The passphrase half of Save is through (#34). Whatever the settings do next, this is done,
   * so it is said and shown as it now is. */
  function passphraseDone(remembered: boolean) {
    setPassphraseSaved(remembered);
    setPassphraseChoice(null);
    setNote(
      remembered
        ? "The passphrase is now remembered on this computer."
        : "The saved passphrase was forgotten.",
    );
    onPassphraseSavedChange();
  }

  /** Forgets the saved passphrase, then saves the rest. When the keyring refuses, nothing else
   * is saved either, and the choice stays staged. */
  async function forgetThenSave() {
    setServerError(null);
    setNote(null);
    setSaving(true);
    try {
      await databasesService.forgetSavedPassphrase(scope);
    } catch (e) {
      setServerError(
        e instanceof CommandFailure && e.code === "KEYRING_UNAVAILABLE"
          ? "The saved passphrase couldn't be forgotten: this computer's keyring isn't available. Nothing was saved."
          : "The saved passphrase couldn't be forgotten. Nothing was saved.",
      );
      setSaving(false);
      return;
    }
    passphraseDone(false);
    await save();
  }

  /** Remembers the passphrase, then saves the rest (#34). The native dialog says what that gives
   * away and asks for the passphrase, which the backend checks and saves and the page never sees
   * (amended 2026-11-04). Canceling it saves nothing; a refusal saves nothing either. */
  async function rememberThenSave() {
    setServerError(null);
    setNote(null);
    setSaving(true);
    try {
      await databasesService.savePassphrase(scope);
    } catch (e) {
      setSaving(false);
      if (e instanceof CommandFailure && e.code === "PASSPHRASE_CANCELED") return;
      setServerError(
        e instanceof CommandFailure && e.code === "KEYRING_UNAVAILABLE"
          ? `${KEYRING_UNAVAILABLE} Nothing was saved.`
          : "The passphrase couldn't be saved. Nothing was saved.",
      );
      return;
    }
    passphraseDone(true);
    await save();
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!dirty) return;
    const count = Number(keepCount.trim());
    if (enabled && (!Number.isInteger(count) || keepCount.trim() === "")) {
      setErrors({ keepCount: "Enter a whole number of backups." });
      setRefused("keepCount");
      return;
    }
    setErrors({});
    // Remembering asks for the passphrase now, not while it was being ticked, so it is held no
    // longer than the save needs. Canceling that prompt saves nothing.
    if (passphraseChoice === "remember") void rememberThenSave();
    else if (passphraseChoice === "forget") void forgetThenSave();
    else void save();
  }

  /** Nothing is saved: the location goes back to the saved one, and the
   * other fields keep their input. */
  function keepSavedLocation() {
    setQuestion(null);
    setLocation(savedLocation());
  }

  const isDefault = location.input.kind === "default" || !!location.chosenElsewhere;
  const savedInput = savedLocation().input;
  // Which settings differ from what is saved (#34; 014 FR-001, FR-002): Save
  // waits for one, and each shows its marker and revert. The count is
  // compared as the number it saves, so "05" is 5.
  const keepTrimmed = keepCount.trim();
  const changes = {
    enabled: enabled !== saved.enabled,
    keepCount:
      enabled &&
      (/^\d+$/.test(keepTrimmed) ? String(Number(keepTrimmed)) : UNREADABLE) !==
        String(saved.keepCount),
    // A folder picked again where the saved one is changes nothing.
    location:
      enabled &&
      location.input.kind !== savedInput.kind &&
      !(savedInput.kind === "current" && location.path === saved.location.path),
    valueMonths: review.valueMonths !== status.settings.review.valueMonths,
    verificationMonths: review.verificationMonths !== status.settings.review.verificationMonths,
    photoSize: photos.size !== status.settings.photos.size,
    photoDetails: photos.details !== status.settings.photos.details,
  };
  const settingsDirty = Object.values(changes).some(Boolean);
  const dirty = settingsDirty || passphraseChoice !== null;
  const backupsOff = !enabled;
  const requestClose = useCloseGuard(dirty, onCancel);
  const checked = (on: boolean) => (on ? "Checked" : "Not checked");
  const changeFor = (
    field: keyof typeof changes,
    savedValue: string,
    revert: () => void,
  ): FieldChange | undefined =>
    changes[field] ? { saved: savedText(savedValue), onRevert: revert } : undefined;
  const savedReview = status.settings.review;
  const reviewChanges = {
    valueMonths: changeFor("valueMonths", periodLabel(savedReview.valueMonths), () =>
      setReview((current) => ({ ...current, valueMonths: savedReview.valueMonths })),
    ),
    verificationMonths: changeFor(
      "verificationMonths",
      periodLabel(savedReview.verificationMonths),
      () =>
        setReview((current) => ({
          ...current,
          verificationMonths: savedReview.verificationMonths,
        })),
    ),
  };
  const savedPhotos = status.settings.photos;
  const savedLabel = (options: { value: string; label: string }[], value: string | null) =>
    options.find((option) => option.value === value)?.label ?? "Not chosen yet";
  const photoChanges = {
    size: changeFor("photoSize", savedLabel(PHOTO_SIZES, savedPhotos.size), () =>
      setPhotos((current) => ({ ...current, size: savedPhotos.size })),
    ),
    details: changeFor("photoDetails", savedLabel(PHOTO_DETAILS, savedPhotos.details), () =>
      setPhotos((current) => ({ ...current, details: savedPhotos.details })),
    ),
  };
  const locationChange = changeFor("location", saved.location.path, () => {
    setLocation(savedLocation());
    setErrors((current) => ({ ...current, location: undefined }));
  });

  return (
    <>
      <form ref={formRef} className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
        <div className="hd-dialog__body hd-form-section">
          {serverError && (
            <p className="hd-banner hd-banner--error" role="alert">
              {serverError}
            </p>
          )}
          <fieldset className="hd-form-section hd-form-fieldset">
            <legend className="hd-form-subgroup__title">Backups</legend>
            <Checkbox
              label="Make automatic backups"
              checked={enabled}
              disabled={saving}
              onCheckedChange={setEnabled}
              change={changeFor("enabled", checked(saved.enabled), () => {
                setEnabled(saved.enabled);
                // 014 FR-012: turned back off, what it enables goes back too.
                if (!saved.enabled) {
                  setKeepCount(String(saved.keepCount));
                  setLocation(savedLocation());
                  setErrors({});
                }
              })}
              hint="When a changed database locks or HoploDex quits, at most once a day."
            />
            <div data-field="keepCount">
              <NumberField
                label="Keep the latest"
                value={keepCount}
                min={MIN_KEEP_COUNT}
                max={MAX_KEEP_COUNT}
                disabled={saving || backupsOff}
                onValueChange={(text) => {
                  setKeepCount(text);
                  setErrors((current) => ({ ...current, keepCount: undefined }));
                }}
                error={errors.keepCount}
                change={changeFor("keepCount", String(saved.keepCount), () => {
                  setKeepCount(String(saved.keepCount));
                  setErrors((current) => ({ ...current, keepCount: undefined }));
                })}
                fieldClassName="hd-field--third"
                suffix="backups"
              />
            </div>
            <div className="hd-field" data-field="location" data-disabled={backupsOff || undefined}>
              <span className="hd-field__label-row">
                <span className="hd-field__label" id="backup-location-label">
                  Location
                </span>
                {locationChange && (
                  <ChangedMark
                    label="Location"
                    change={locationChange}
                    id="backup-location-changed"
                    focusTarget={() =>
                      formRef.current?.querySelector<HTMLElement>(
                        '[data-field="location"] .hd-settings-location__actions button',
                      ) ?? null
                    }
                  />
                )}
              </span>
              <p className="hd-settings-location" aria-labelledby="backup-location-label">
                <span className="hd-privacy-note__path">{location.path}</span>{" "}
                {isDefault && (
                  <span className="hd-settings-location__note">(next to the database)</span>
                )}
                {!location.available && (
                  <span className="hd-settings-location__warning">{unavailableNote(location)}</span>
                )}
              </p>
              {location.chosenElsewhere && (
                <p className="hd-field__hint">
                  The backup folder saved with this database isn&apos;t set up on this computer yet.
                  Backups go to the default folder until you choose it again.
                </p>
              )}
              {location.unavailableReason !== "outOfReach" && (
                <FlatpakReachNote flatpak={status.flatpak} />
              )}
              <div className="hd-settings-location__actions">
                <Button
                  size="sm"
                  disabled={saving || backupsOff}
                  onClick={() => void chooseFolder()}
                >
                  Change…
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={saving || backupsOff || isDefault}
                  onClick={useDefault}
                >
                  Use the default
                </Button>
              </div>
              {errors.location && (
                <p className="hd-field__error" role="alert">
                  {errors.location}
                </p>
              )}
            </div>
            <ul className="hd-settings-statements">
              {BACKUP_STATEMENTS.map((statement) => (
                <li key={statement}>{statement}</li>
              ))}
              <li>
                Old backups are deleted securely, as far as this computer allows (see{" "}
                <DatabaseGuideLink />
                ).
              </li>
            </ul>
            <BackupActions name={status.name} disabled={saving} onRestore={onRestore} />
          </fieldset>
          <ReviewsSection
            review={review}
            disabled={saving}
            onChange={setReview}
            changes={reviewChanges}
          />
          <fieldset className="hd-form-section hd-form-fieldset">
            <legend className="hd-form-subgroup__title">Photos</legend>
            <PhotoStorageChoices
              value={photos}
              onChange={setPhotos}
              disabled={saving}
              changes={photoChanges}
              markUnchosen
            />
            <p className="hd-field__hint">
              {savedPhotos.size && savedPhotos.details
                ? "Applies to photos added from now on. Photos already stored aren’t changed."
                : "Choose here, or HoploDex asks when you add the next photo."}
            </p>
          </fieldset>
          <DocumentsSection />
          <LockingSection
            status={status}
            lock={lock}
            pending={lockPending}
            disabled={saving}
            onChoose={(next) => void chooseLock(next)}
            periodDays={period.days}
            term={period.term}
            periodPending={periodPending}
            onChoosePeriod={(days) => void choosePeriod(days)}
          />
          <ThisComputer
            status={status}
            passphraseSaved={passphraseSaved}
            term={period.term}
            choice={passphraseChoice}
            disabled={saving}
            onChoose={setPassphraseChoice}
          />
          {note && (
            <p className="hd-banner" role="status">
              {note}
            </p>
          )}
          {leftBehind && (
            <p className="hd-banner" role="status">
              {leftBehind}
            </p>
          )}
        </div>
        <footer className="hd-dialog__footer">
          <Button variant="secondary" onClick={requestClose} disabled={saving}>
            Cancel
          </Button>
          <Button
            type="submit"
            variant="primary"
            pending={saving}
            unavailable={dirty ? undefined : "No changes to save"}
          >
            Save
          </Button>
        </footer>
      </form>
      <ExistingBackupsDialog
        question={question}
        newFolder={location.path}
        name={status.name}
        send={(choice) => databasesService.updateBackupSettings(scope, backupInput(choice))}
        onCancel={keepSavedLocation}
        onDone={(backupsSaved) => {
          const oldFolder = question?.folder;
          setQuestion(null);
          setSaving(true);
          finish(backupsSaved, oldFolder)
            .catch(showSaveError)
            .finally(() => setSaving(false));
        }}
      />
      <ConfirmDialog
        open={unreachable !== null}
        onOpenChange={(open) => {
          if (open) return;
          setUnreachable(null);
          if (!continuing.current) keepSavedLocation();
          continuing.current = false;
        }}
        title="The old backup location isn't available"
        description={`${unreachable ?? ""} can't be reached from this computer, so any backups there can't be moved or deleted from here. If you continue, they stay there, and HoploDex no longer manages them.`}
        confirmLabel="Continue"
        destructive={false}
        onConfirm={() => {
          continuing.current = true;
          return save("leave");
        }}
      />
    </>
  );
}

/** What a document's name does (007 FR-012; 007 contracts/ui-document-preview.md §5). It is this
 * computer's setting, not the database's: it is saved as soon as it is chosen, through the store
 * the document lists read, and the dialog's Save and Cancel leave it alone. Choosing "Open in
 * another app" asks natively first, so the control stays at the old value, busy, until that is
 * answered, and stays there if it was declined. */
function DocumentsSection() {
  const notify = useToast();
  const opening = useDocumentOpening();
  const [pending, setPending] = useState(false);

  async function choose(value: DocumentOpening) {
    if (value === opening) return;
    setPending(true);
    try {
      await chooseDocumentOpening(value);
    } catch (e) {
      notify(e instanceof CommandFailure ? e.message : "The setting couldn't be saved.", "error");
    } finally {
      setPending(false);
    }
  }

  return (
    <fieldset className="hd-form-section hd-form-fieldset">
      <legend className="hd-form-subgroup__title">Documents</legend>
      <SegmentedControl<DocumentOpening>
        label="Open documents"
        value={opening}
        busy={pending}
        onChange={(value) => void choose(value)}
        options={[
          { value: "preview", label: "Preview in HoploDex" },
          { value: "external", label: "Open in another app" },
        ]}
      />
      <p className="hd-field__hint">
        Applies to every database on this computer. Saved for this computer as soon as you choose.
      </p>
    </fieldset>
  );
}

/** The periods a database offers (023 FR-013), in months. */
const REVIEW_MONTHS = [3, 6, 12, 24, 36, 60];

/** "1 year", "6 months": a period as the settings name it. */
function periodLabel(months: number): string {
  if (months % 12 === 0) return `${months / 12} ${months === 12 ? "year" : "years"}`;
  return `${months} months`;
}

/** How old a value or a verification may get before the Filter menu and the
 * Insurance page count it as out of date (023 FR-013; 023
 * contracts/ui-review-dates.md §7). Collection data, saved with Save. */
function ReviewsSection({
  review,
  disabled,
  onChange,
  changes,
}: {
  review: CollectionSettings["review"];
  disabled: boolean;
  onChange: (review: CollectionSettings["review"]) => void;
  changes: Partial<Record<keyof CollectionSettings["review"], FieldChange>>;
}) {
  const options = REVIEW_MONTHS.map((months) => ({
    value: String(months),
    label: periodLabel(months),
  }));
  return (
    <fieldset className="hd-form-section hd-form-fieldset">
      <legend className="hd-form-subgroup__title">Reviews</legend>
      <div className="hd-form-grid hd-form-grid--2 hd-form-grid--level hd-settings-reviews">
        <Select
          label="Value out of date after"
          value={String(review.valueMonths)}
          disabled={disabled}
          onValueChange={(value) => onChange({ ...review, valueMonths: Number(value) })}
          change={changes.valueMonths}
          options={options}
        />
        <Select
          label="Check due after"
          value={String(review.verificationMonths)}
          disabled={disabled}
          onValueChange={(value) => onChange({ ...review, verificationMonths: Number(value) })}
          change={changes.verificationMonths}
          options={options}
          hint="Used by the Filter menu and the Insurance page."
        />
      </div>
    </fieldset>
  );
}

/** When this computer locks (003 FR-034, FR-036, FR-038; 043 FR-009, FR-010). It is this
 * computer's setting, not the database's: it is saved as soon as it is chosen, and the dialog's
 * Save and Cancel leave it alone. The control stays at the old value, busy, until the backend
 * has answered. */
function LockingSection({
  status,
  lock,
  pending,
  disabled,
  onChoose,
  periodDays,
  term,
  periodPending,
  onChoosePeriod,
}: {
  status: DatabaseStatus;
  lock: CollectionSettings["lock"];
  pending: boolean;
  disabled: boolean;
  onChoose: (lock: CollectionSettings["lock"]) => void;
  /** 044 FR-001: `null` is Never. */
  periodDays: number | null;
  term: PassphraseTerm | null;
  periodPending: boolean;
  onChoosePeriod: (days: number | null) => void;
}) {
  return (
    <fieldset className="hd-form-section hd-form-fieldset">
      <legend className="hd-form-subgroup__title">Locking</legend>
      <Select
        label="After"
        value={String(lock.idleMinutes)}
        disabled={disabled || pending}
        onValueChange={(value) => onChoose({ ...lock, idleMinutes: Number(value) })}
        options={IDLE_MINUTES.map((minutes) => ({
          value: String(minutes),
          label: minutesLabel(minutes),
        }))}
        fieldClassName="hd-field--third"
      />
      <Checkbox
        label="Lock when the computer's screen locks"
        checked={status.screenLockSupported && lock.onScreenLock}
        disabled={disabled || pending || !status.screenLockSupported}
        onCheckedChange={(onScreenLock) => onChoose({ ...lock, onScreenLock })}
        hint={
          status.screenLockSupported
            ? undefined
            : "Not available: this computer doesn't tell applications when the screen locks."
        }
      />
      <Select
        label="Ask for a saved passphrase again after"
        value={periodDays === null ? "never" : String(periodDays)}
        disabled={disabled || periodPending}
        onValueChange={(value) => onChoosePeriod(value === "never" ? null : Number(value))}
        options={[
          ...PASSPHRASE_PERIODS.map(({ days, label }) => ({ value: String(days), label })),
          { value: "never", label: "Never" },
        ]}
        hint="Counted from when you last typed the passphrase to open the database, or from when you turn this on."
        fieldClassName="hd-field--third"
      />
      <p className="hd-field__hint">
        Applies to every database on this computer. Saved for this computer as soon as you choose.
      </p>
      <ul className="hd-settings-statements">
        <li>
          Locking closes the database: its data is cleared from memory, opened document copies are
          deleted, a backup is made if one is due, and it&apos;s released for other computers.
        </li>
        <li>It also locks when the computer goes to sleep, whatever is chosen here.</li>
        {status.passphraseSaved && (
          <li>
            {hasRunOut(term)
              ? "The passphrase is saved on this computer, but it will be asked for the next time this database is opened."
              : "Because the passphrase is saved on this computer, anyone using this computer account can reopen the database after it locks."}
            {term &&
              !hasRunOut(term) &&
              ` HoploDex asks for the passphrase again from ${formatDateTime(term.until)}.`}
          </li>
        )}
      </ul>
    </fieldset>
  );
}

/** Restoring from a backup, and deleting them all (003 FR-028, FR-029). */
function BackupActions({
  name,
  disabled,
  onRestore,
}: {
  name: string;
  disabled: boolean;
  onRestore: () => void;
}) {
  const scope = useSessionScope();
  const [count, setCount] = useState<number | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [progress, setProgress] = useState<CountProgress | null>(null);
  const [result, setResult] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    databasesService.listBackups(scope).then(
      (listed) => current && setCount(listed.backups.length),
      () => current && setCount(0),
    );
    return () => {
      current = false;
    };
  }, [scope]);

  useEffect(
    () => (confirming ? databasesService.onBackupsDeleteProgress(setProgress) : undefined),
    [confirming],
  );

  async function deleteAll() {
    try {
      const deleted = await databasesService.deleteAllBackups(scope, true);
      setCount(deleted.failedPaths.length);
      setResult(
        deleted.failedPaths.length === 0
          ? `${deleted.deletedCount} ${deleted.deletedCount === 1 ? "backup was" : "backups were"} deleted.`
          : `${deleted.deletedCount} deleted. These couldn't be deleted: ${deleted.failedPaths.join(", ")}`,
      );
    } catch (e) {
      setResult(e instanceof CommandFailure ? e.message : "The backups couldn't be deleted.");
    } finally {
      setProgress(null);
    }
  }

  return (
    <div className="hd-settings-actions">
      <div className="hd-settings-actions__buttons">
        <Button size="sm" disabled={disabled} onClick={onRestore}>
          Restore from a backup…
        </Button>
        <Button
          size="sm"
          variant="danger"
          disabled={disabled || !count}
          onClick={() => {
            setResult(null);
            setConfirming(true);
          }}
        >
          Delete all backups…
        </Button>
      </div>
      <DialogLoading when={count === null} />
      {count === 0 && !result && <p className="hd-field__hint">There are no backups yet.</p>}
      {result && (
        <p className="hd-field__hint" role="status">
          {result}
        </p>
      )}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={`Delete all ${count ?? 0} backups of “${name}”?`}
        description="They are deleted securely where this computer supports it. This can't be undone."
        confirmLabel="Delete all backups"
        onConfirm={deleteAll}
      >
        {progress && <ProgressBar value={progress} label="Deleting backups" unit="backups" />}
      </ConfirmDialog>
    </div>
  );
}

/** Said wherever passphrases can't be saved (003 FR-019). */
const KEYRING_UNAVAILABLE = "Not available: this computer has no keyring service.";

/** Whether this computer remembers the passphrase (003 FR-017, FR-018, FR-019;
 * 003 contracts/ui-databases.md §7). Like the rest of the form it only stages the
 * choice: ticking Remember asks for nothing until Save, and Save then asks
 * for the passphrase with the 003 FR-017 confirmation; unticking forgets the
 * saved one on Save. Cancel throws the choice away (#34). */
function ThisComputer({
  status,
  passphraseSaved,
  term,
  choice,
  disabled,
  onChoose,
}: {
  status: DatabaseStatus;
  /** Whether the passphrase is saved now, which Save may change. */
  passphraseSaved: boolean;
  /** Where the saved one stands in the chosen period (044 FR-009). */
  term: PassphraseTerm | null;
  choice: PassphraseChoice;
  disabled: boolean;
  onChoose: (choice: PassphraseChoice) => void;
}) {
  const remembered = choice ? choice === "remember" : passphraseSaved;
  let state: string;
  if (choice === "remember")
    state = "When you click Save, you'll be asked for the passphrase to remember it.";
  else if (choice === "forget")
    state =
      "The saved passphrase will be forgotten when you click Save. The database will then ask for its passphrase each time it opens.";
  else if (passphraseSaved && hasRunOut(term))
    state =
      "The passphrase is remembered on this computer, but it will be asked for the next time this database is opened.";
  else if (passphraseSaved)
    state = `The passphrase is remembered on this computer: the database opens without asking for it${
      term ? ` until ${formatDateTime(term.until)}` : ""
    }.`;
  else state = "Not remembered: the database asks for its passphrase each time it opens.";

  return (
    <fieldset className="hd-form-section hd-form-fieldset">
      <legend className="hd-form-subgroup__title">This computer</legend>
      {passphraseSaved || status.keyringAvailable ? (
        <Checkbox
          label="Remember the passphrase on this computer"
          checked={remembered}
          disabled={disabled}
          onCheckedChange={(next) =>
            onChoose(next === passphraseSaved ? null : next ? "remember" : "forget")
          }
          // Reverting drops the staged choice and asks for nothing (014 Edge Cases).
          change={
            choice
              ? {
                  saved: passphraseSaved ? "Checked" : "Not checked",
                  onRevert: () => onChoose(null),
                }
              : undefined
          }
          hint={state}
        />
      ) : (
        <p className="hd-field__hint">{KEYRING_UNAVAILABLE}</p>
      )}
    </fieldset>
  );
}
