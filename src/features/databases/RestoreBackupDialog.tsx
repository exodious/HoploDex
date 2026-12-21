import { useContext, useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
  Button,
  ChoiceCards,
  ConfirmDialog,
  Dialog,
  ProgressBar,
  useShownOnceLoaded,
} from "../../components";
import { formatBytes } from "../../lib/bytes";
import { formatDateTime } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import { SessionScopeContext } from "../session/sessionScope";
import { useSession } from "../session/sessionStore";
import * as databasesService from "./databasesService";
import type { BackupInfo, BackupList, RestoreProgress } from "./types";
import { BACKUP_OUT_OF_REACH_REASON, outOfReachText } from "./outOfReach";
import "../firearms/forms.css";
import "./databases.css";

const PHASES: Record<RestoreProgress["phase"], string> = {
  copying: "Copying the backup…",
  checking: "Checking the backup…",
  rewriting: "Rewriting the restored copy so that deleting is fast…",
  upgrading: "Upgrading the restored copy…",
  savingCurrent: "Backing up the current database…",
  replacing: "Replacing the database…",
};

export interface RestoreBackupDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The database being restored. */
  name: string;
  /** For a database that doesn't open (003 US3-6): its path. Without it, the
   * open database is restored. */
  databasePath?: string;
  /** Opens the backup settings, offered when the backup location stops the
   * restore. */
  onChangeLocation?: () => void;
  /** With `databasePath`: the restore finished, and the database it opened
   * was locked at once. The dialog has closed. */
  onLocked?: (error: CommandFailure) => void;
}

/** Restores a database from one of its backups (003 contracts/ui-databases.md
 * §9, FR-028). The backup's own passphrase is asked for, since it keeps the
 * one it was made with. The current database is backed up first, or, when
 * it is damaged, kept beside the restored one. The open database is "the
 * database"; one restored from the chooser is named, in quotes. */
export function RestoreBackupDialog({
  open,
  onOpenChange,
  name,
  databasePath,
  onChangeLocation,
  onLocked,
}: RestoreBackupDialogProps) {
  // None from the chooser, where the database restored isn't open (`databasePath`).
  const scope = useContext(SessionScopeContext);
  const [running, setRunning] = useState(false);
  const [list, setList] = useState<BackupList | null>(null);

  // The list is read before the dialog shows, so it opens at its full size
  // rather than opening on "Looking for backups…" and then growing (#116);
  // a slow network folder opens it anyway, showing that it is still looking.
  useEffect(() => {
    let current = true;
    databasesService.listBackups(scope, databasePath).then(
      (listed) => current && setList(listed),
      () => current && setList({ folder: "", available: false, backups: [] }),
    );
    return () => {
      current = false;
    };
  }, [scope, databasePath]);
  const shown = useShownOnceLoaded(open, list !== null);

  return (
    <Dialog
      open={shown}
      onOpenChange={onOpenChange}
      title={databasePath ? `Restore “${name}” from a backup` : "Restore from a backup"}
      size="lg"
      dismissible={!running}
      bare
    >
      <RestoreForm
        list={list}
        name={name}
        databasePath={databasePath}
        onChangeLocation={onChangeLocation}
        onLocked={onLocked}
        onRunningChange={setRunning}
        onDone={() => onOpenChange(false)}
      />
    </Dialog>
  );
}

function RestoreForm({
  list,
  name,
  databasePath,
  onChangeLocation,
  onLocked,
  onRunningChange,
  onDone,
}: {
  list: BackupList | null;
  name: string;
  databasePath?: string;
  onChangeLocation?: () => void;
  onLocked?: (error: CommandFailure) => void;
  onRunningChange: (running: boolean) => void;
  onDone: () => void;
}) {
  const session = useSession();
  const scope = useContext(SessionScopeContext);
  const [selected, setSelected] = useState<string>(list?.backups[0]?.path ?? "");
  const [confirming, setConfirming] = useState(false);
  // 009 FR-019: the check before the confirmation, and what it found.
  const [checking, setChecking] = useState(false);
  const [upgradeTo, setUpgradeTo] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<RestoreProgress | null>(null);
  const [refusal, setRefusal] = useState<{ text: string; changeLocation: boolean } | null>(null);
  /** The check whose passphrase the backend keeps for the restore. */
  const checkId = useRef<number | null>(null);

  // When the list arrives after the dialog opened, the newest is chosen.
  useEffect(() => {
    if (list) setSelected((chosen) => chosen || (list.backups[0]?.path ?? ""));
  }, [list]);

  useEffect(
    () => (running ? databasesService.onRestoreProgress(setProgress) : undefined),
    [running],
  );

  const chosen: BackupInfo | undefined = list?.backups.find((b) => b.path === selected);
  const when = chosen ? formatDateTime(chosen.madeAt) : "";
  const quoted = `“${name}”`;

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!chosen || checking) return;
    setRefusal(null);
    // The backup's passphrase is asked for in the native dialog, and the
    // backup opened and read with it first, so the confirmation can say
    // whether it will be upgraded (009 contracts/ui.md §6). The backend
    // keeps that passphrase for the restore after the confirmation.
    setChecking(true);
    try {
      const check = await databasesService.checkBackup(scope, chosen.path, databasePath);
      checkId.current = check.checkId;
      setUpgradeTo(check.upgradeTo);
      setConfirming(true);
    } catch (error) {
      if (!(error instanceof CommandFailure && error.code === "PASSPHRASE_CANCELED")) {
        showFailure(error);
      }
    } finally {
      setChecking(false);
    }
  }

  async function restore() {
    const id = checkId.current;
    if (!chosen || id === null) return;
    checkId.current = null;
    setRunning(true);
    onRunningChange(true);
    setProgress(null);
    try {
      await (upgradeTo
        ? session.restoreBackup(id, databasePath, true)
        : session.restoreBackup(id, databasePath));
      onRunningChange(false);
      onDone();
    } catch (error) {
      setRunning(false);
      onRunningChange(false);
      if (databasePath && error instanceof CommandFailure && error.code === "DATABASE_CLOSED") {
        onDone();
        onLocked?.(error);
        return;
      }
      showFailure(error);
    }
  }

  function showFailure(error: unknown) {
    if (!(error instanceof CommandFailure)) {
      setRefusal({
        text: "The backup couldn't be restored. Nothing has been changed.",
        changeLocation: false,
      });
      return;
    }
    const details = error.details ?? {};
    switch (error.code) {
      case "INSUFFICIENT_SPACE":
        setRefusal({
          text: `Restoring needs ${formatBytes(Number(details.bytesNeeded))} free on ${String(details.path)}; ${formatBytes(Number(details.bytesAvailable))} is free. Nothing has been changed.`,
          changeLocation: false,
        });
        return;
      case "BACKUP_LOCATION_UNAVAILABLE": {
        // A folder out of this copy's reach is named, with the override
        // command, as the other refusals do (011 T100, 011 FR-004).
        if (details.reason === "outOfReach" && typeof details.path === "string") {
          setRefusal({
            text: `The database can't be backed up first, because the backup folder is out of reach. ${outOfReachText("folder", details.path)} Nothing has been changed.`,
            changeLocation: true,
          });
          return;
        }
        const why =
          details.reason === "insufficientSpace"
            ? "there is not enough space there"
            : details.reason === "outOfReach"
              ? BACKUP_OUT_OF_REACH_REASON
              : "the backup location is not available";
        setRefusal({
          text: `The database can't be backed up first, because ${why}. Nothing has been changed.`,
          changeLocation: true,
        });
        return;
      }
      case "RESTORE_CANCELED":
        setRefusal({
          text: "The database couldn't be backed up, so the restore was canceled. Nothing has been changed.",
          changeLocation: false,
        });
        return;
      case "DATABASE_DAMAGED":
        setRefusal({
          text: `The backup from ${when} is damaged and can't be restored. Nothing has been changed.`,
          changeLocation: false,
        });
        return;
      case "DATABASE_NEWER_VERSION":
        setRefusal({
          text: "This backup was made by a newer version of HoploDex, so this version can't restore it.",
          changeLocation: false,
        });
        return;
      case "UPGRADE_FAILED":
        setRefusal({
          text: "The backup couldn't be upgraded for this version, so nothing was restored. The database is as it was.",
          changeLocation: false,
        });
        return;
      case "OPERATION_STOPPED":
        setRefusal({
          text: "The restore was stopped. Nothing has been changed.",
          changeLocation: false,
        });
        return;
      default:
        setRefusal({ text: error.message, changeLocation: false });
    }
  }

  if (running) {
    const phase = progress?.phase ?? "copying";
    return (
      <div className="hd-dialog__body hd-form-section" aria-live="polite">
        <p>{PHASES[phase]}</p>
        <ProgressBar
          value={progress}
          label="Restore progress"
          formatAmount={formatBytes}
          caption={
            progress && progress.total === 0
              ? ""
              : // Not bytes of anything the user knows, so a share (#417).
                progress?.phase === "rewriting"
                ? `${Math.round((progress.processed / progress.total) * 100)}%`
                : undefined
          }
        />
      </div>
    );
  }

  const backups = list?.backups ?? [];
  return (
    <form className="hd-dialog__form" onSubmit={(event) => void handleSubmit(event)} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {list === null ? (
          <p className="hd-field__hint">Looking for backups…</p>
        ) : !list.available ? (
          <p className="hd-banner">
            {list.unavailableReason === "outOfReach"
              ? outOfReachText("folder", list.folder)
              : `The backup folder ${list.folder} isn't available on this computer.`}
          </p>
        ) : backups.length === 0 ? (
          <p className="hd-banner">
            There are no backups of {databasePath ? quoted : "this database"} in {list.folder}.
          </p>
        ) : (
          <ChoiceCards
            label="Choose a backup"
            value={selected}
            onChange={setSelected}
            minCardWidth={480}
            options={backups.map((backup) => ({
              value: backup.path,
              label:
                `${formatDateTime(backup.madeAt)} — ${formatBytes(backup.sizeBytes)}` +
                (backup.beforeUpgradeTo
                  ? ` — before upgrading to HoploDex ${backup.beforeUpgradeTo}`
                  : ""),
            }))}
          />
        )}
        {chosen && (
          <p className="hd-restore__statement">
            {databasePath
              ? "The damaged file will be kept next to it, renamed."
              : "Before restoring, the database is backed up as it is now, so you can undo this by restoring that backup."}{" "}
            You'll be asked for the passphrase {databasePath ? quoted : "the database"} had on{" "}
            {when}.
          </p>
        )}
        {refusal && (
          <div className="hd-banner hd-banner--error hd-restore__refusal" role="alert">
            <p>{refusal.text}</p>
            {refusal.changeLocation && onChangeLocation && (
              <Button size="sm" onClick={onChangeLocation}>
                Change backup location…
              </Button>
            )}
          </div>
        )}
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="danger" disabled={!chosen} pending={checking}>
          Restore…
        </Button>
      </footer>
      <ConfirmDialog
        open={confirming}
        onOpenChange={(open) => {
          setConfirming(open);
          // Canceled: the passphrase kept for the restore goes now.
          if (!open && checkId.current !== null) {
            void databasesService.dropBackupCheck(checkId.current);
            checkId.current = null;
          }
        }}
        title={`Replace ${quoted} with the backup from ${when}?`}
        description={
          <>
            {databasePath
              ? "The backup takes its place, and the damaged file is kept beside it."
              : "The backup takes its place, after the database is backed up as it is now."}
            {upgradeTo &&
              ` This backup was made by an earlier version of HoploDex, so it is upgraded for HoploDex ${upgradeTo} as it is restored. The backup itself stays as it is, and earlier versions can still open it.`}
          </>
        }
        confirmLabel="Restore"
        onConfirm={() => void restore()}
      />
    </form>
  );
}
