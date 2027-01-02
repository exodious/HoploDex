import { useState } from "react";
import { Button, ConfirmDialog, Dialog } from "../../components";
import { formatDateTime } from "../../lib/dates";
import { FORM_VERSION as ACCESSORY_FORM } from "../accessories/AccessoryForm";
import { FORM_VERSION as BULK_EDIT_FORM } from "../bulkEdit/draft";
import { FORM_VERSION as COVERAGE_FORM } from "../insurance/CoverageDialog";
import { FORM_VERSION as POLICY_FORM } from "../insurance/InsurancePolicyForm";
import { FORM_VERSION as DISPOSE_FORM } from "../firearms/DisposeDialog";
import { FORM_VERSION as LOCATION_FORM } from "../locations/LocationFormDialog";
import { FORM_VERSION as FIREARM_FORM } from "../firearms/FirearmForm";
import { FORM_VERSION as RESTORE_FORM } from "../firearms/RestoreDialog";
import type { PendingSummary } from "../databases/types";

/** The version of each form's drafts this frontend can open (003 research.md
 * §16). */
const FORM_VERSIONS: Record<string, number> = {
  "firearm/add": FIREARM_FORM,
  "firearm/edit": FIREARM_FORM,
  "firearm/dispose": DISPOSE_FORM,
  "firearm/restore": RESTORE_FORM,
  "firearm/coverage": COVERAGE_FORM,
  // An accessory is disposed, restored and scheduled in the firearm's dialogs.
  "accessory/add": ACCESSORY_FORM,
  "accessory/edit": ACCESSORY_FORM,
  "accessory/dispose": DISPOSE_FORM,
  "accessory/restore": RESTORE_FORM,
  "accessory/coverage": COVERAGE_FORM,
  "policy/add": POLICY_FORM,
  "policy/edit": POLICY_FORM,
  "location/add": LOCATION_FORM,
  "location/edit": LOCATION_FORM,
  "bulkEdit/edit": BULK_EDIT_FORM,
};

/** Whether the kept changes can be opened again: their record still exists,
 * and their form is one this version of HoploDex knows. */
function canResume(pending: PendingSummary): boolean {
  return (
    pending.resumable && FORM_VERSIONS[`${pending.kind}/${pending.mode}`] === pending.formVersion
  );
}

/** Where changes a form this build doesn't know came from (008 contracts/ui.md
 * §1): the version that kept them when one is recorded and differs from this
 * build's, the same version number when only the build differs, or neither
 * known. */
function keptBy(pending: PendingSummary): string {
  const { savedByVersion, appVersion } = pending;
  if (savedByVersion === null) {
    return "They were kept by another version of HoploDex. Open the database with that version to resume them, or discard them here.";
  }
  if (savedByVersion === appVersion) {
    return `They were kept by a different build of HoploDex ${appVersion}. Open the database with that build to resume them, or discard them here.`;
  }
  return `They were kept by HoploDex ${savedByVersion}. Open the database with that version to resume them, or discard them here.`;
}

export interface PendingChangesDialogProps {
  pending: PendingSummary;
  /** The changes were resumed and their form is opening beneath the dialog,
   * which stays up until it has (008 contracts/ui.md §1 "Resuming"). */
  opening?: boolean;
  /** The form couldn't be opened: the changes are still kept, and Resume
   * editing is offered again. */
  failed?: boolean;
  /** It failed because none of a bulk edit's records is in the collection. */
  noneLeft?: boolean;
  /** Resolves once the backend has handed the changes back; the form then
   * opens, and the dialog goes when it reports so. */
  onResume: () => Promise<void>;
  onDiscard: () => Promise<void>;
  /** A normal close of the database; the changes stay kept for the next
   * open. */
  onClose: () => Promise<void>;
}

/** Unsaved changes kept at a lock, offered before the collection can be
 * used (003 FR-039, contracts/ui-databases.md §13). It can't be dismissed: the
 * changes are resumed or discarded, and discarding asks first, or the
 * database is closed with the changes kept (008 contracts/ui.md §1). */
export function PendingChangesDialog({
  pending,
  opening = false,
  failed = false,
  noneLeft = false,
  onResume,
  onDiscard,
  onClose,
}: PendingChangesDialogProps) {
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [closing, setClosing] = useState(false);
  const resumable = canResume(pending);
  const resuming = busy || opening;

  async function close() {
    setClosing(true);
    setProblem(null);
    try {
      await onClose();
    } catch {
      setProblem("The database couldn't be closed. Try again.");
    } finally {
      setClosing(false);
    }
  }

  async function resume() {
    setBusy(true);
    setProblem(null);
    try {
      await onResume();
    } catch {
      setProblem("The changes couldn't be opened. Try again, or discard them.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <Dialog
        open={!confirming}
        onOpenChange={() => {}}
        dismissible={false}
        title={`Unsaved changes to ${pending.label}`}
        footer={
          <>
            <Button variant="danger" disabled={resuming} onClick={() => setConfirming(true)}>
              Discard changes
            </Button>
            {/* Available while Opening… too, and the default when there is no
              Resume editing to be (Discard never is). */}
            <Button
              variant="secondary"
              autoFocus={!resumable}
              pending={closing}
              onClick={() => void close()}
            >
              Close the database
            </Button>
            {resumable && (
              <Button variant="primary" autoFocus pending={resuming} onClick={() => void resume()}>
                {resuming ? "Opening…" : "Resume editing"}
              </Button>
            )}
          </>
        }
      >
        <p role="status" aria-live="polite">
          The database locked on {formatDateTime(pending.savedAt)} while you were editing{" "}
          {pending.label}. Your changes were kept.
          {!pending.resumable && (
            <> {pending.label} no longer exists, so these changes can only be discarded.</>
          )}
          {pending.resumable && !resumable && <> {keptBy(pending)}</>}
        </p>
        {failed && !opening && (
          <p className="hd-field__error" role="alert">
            {noneLeft
              ? `The form for ${pending.label} couldn't be opened: none of those records are in the collection anymore. Your changes are still kept. Close the database, or discard them.`
              : `The form for ${pending.label} couldn't be opened. Your changes are still kept. Try again, close the database, or discard them.`}
          </p>
        )}
        {problem && (
          <p className="hd-field__error" role="alert">
            {problem}
          </p>
        )}
      </Dialog>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={`Discard the changes to ${pending.label}?`}
        description="They are removed from the database. This can't be undone."
        confirmLabel="Discard changes"
        onConfirm={onDiscard}
      />
    </>
  );
}
