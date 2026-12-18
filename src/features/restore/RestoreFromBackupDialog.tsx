import { useCallback, useEffect, useState } from "react";
import { Button, ConfirmDialog, Dialog, DialogLoading, ProgressBar } from "../../components";
import { useToast } from "../../components/toastContext";
import { formatBytes } from "../../lib/bytes";
import { formatDateTime } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import * as databasesService from "../databases/databasesService";
import type { BackupInfo, BackupList } from "../databases/types";
import { useSessionScope } from "../session/sessionScope";
import { canRestore } from "./canRestore";
import { Comparison } from "./Comparison";
import * as restoreService from "./restoreService";
import type {
  DeletedList,
  RestoreAnswers,
  RestoreComparison,
  RestoreKind,
  RestoreSourceInfo,
  RestoreSourceProgress,
  RestoreTarget,
} from "./types";
import "../firearms/forms.css";
import "./restore.css";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";

/** A record or policy still in the database, whose changes are restored from
 * its own page (031 FR-001). Without one the dialog is the Database menu's:
 * what was deleted since a backup. */
export interface RestoreSubject {
  kind: RestoreKind;
  id: number;
  name: string;
}

export interface RestoreFromBackupDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  subject?: RestoreSubject;
  /** Something was restored: the page reloads what it shows. */
  onRestored?: () => void;
}

interface OpenedBackup {
  path: string;
  info: RestoreSourceInfo;
}

const PHASES: Record<RestoreSourceProgress["phase"], string> = {
  copying: "Copying the backup to read it…",
  checking: "Checking the backup…",
  upgrading: "Bringing the copy up to date…",
};

const CLOSED_FOR_ROOM =
  "Five backups are open at most, so the one used least recently was closed. Open it again to look in it.";

const CLOSED_NOTE: Record<string, string> = {
  "screen-lock": "The screen locked, so the backups were closed. Open one again to continue.",
  sleep: "The computer went to sleep, so the backups were closed. Open one again to continue.",
  closed: "The backups were closed. Open one again to continue.",
};

/** Restores records, or one record's or policy's changes, from a backup of
 * the open database (031). The backup is opened with the passphrase it had,
 * asked for in the system's own dialog; several can be open, and each stays open
 * until this window closes. Nothing is chosen until the user chooses it. */
export function RestoreFromBackupDialog({
  open,
  onOpenChange,
  subject,
  onRestored,
}: RestoreFromBackupDialogProps) {
  const scope = useSessionScope();
  useRecordFormOpen(scope, open);
  const notify = useToast();
  const [list, setList] = useState<BackupList | null>(null);
  const [opened, setOpened] = useState<OpenedBackup[]>([]);
  const [active, setActive] = useState<OpenedBackup | null>(null);
  const [selected, setSelected] = useState("");
  const [opening, setOpening] = useState<RestoreSourceProgress | "asking" | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  const [deleted, setDeleted] = useState<DeletedList | null>(null);
  const [target, setTarget] = useState<RestoreTarget | null>(
    subject ? recordTarget(subject) : null,
  );
  const [comparison, setComparison] = useState<RestoreComparison | null>(null);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [answers, setAnswers] = useState<RestoreAnswers>({});
  const [confirming, setConfirming] = useState(false);
  const [applying, setApplying] = useState(false);
  const [done, setDone] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    databasesService.listBackups(scope).then(
      (listed) => {
        if (!current) return;
        setList(listed);
        setSelected((now) => now || (listed.backups[0]?.path ?? ""));
      },
      () => current && setList({ folder: "", available: false, backups: [] }),
    );
    return () => {
      current = false;
    };
  }, [scope]);

  // Every backup is closed with this window (031 FR-006), and by a lock or
  // sleep (031 FR-029), which the backend announces.
  useEffect(() => {
    const stop = restoreService.onRestoreSourcesClosed((reason) => {
      setOpened([]);
      setActive(null);
      setComparison(null);
      setDeleted(null);
      setNote(CLOSED_NOTE[reason] ?? CLOSED_NOTE.closed);
    });
    return () => {
      stop();
      void restoreService.closeRestoreSources(scope).catch(() => undefined);
    };
  }, [scope]);

  async function openBackup(path: string) {
    setRefusal(null);
    setNote(null);
    const existing = opened.find((backup) => backup.path === path);
    if (existing) {
      show(existing);
      return;
    }
    setOpening("asking");
    const stop = restoreService.onRestoreSourceProgress((progress) => setOpening(progress));
    try {
      const info = await restoreService.openRestoreSource(scope, path);
      const backup = { path, info };
      // Past five, the backend closed the one used least recently (031 FR-006):
      // choosing it again opens it again, and asks for its passphrase unless
      // one is saved.
      const closed = new Set(info.closedSourceIds);
      setOpened((now) => [...now.filter((o) => !closed.has(o.info.sourceId)), backup]);
      if (closed.size > 0) setNote(CLOSED_FOR_ROOM);
      show(backup);
    } catch (error) {
      if (!(error instanceof CommandFailure && error.code === "PASSPHRASE_CANCELED")) {
        setRefusal(failureText(error));
      }
    } finally {
      stop();
      setOpening(null);
    }
  }

  async function chooseOther() {
    setRefusal(null);
    try {
      const picked = await restoreService.chooseRestoreBackupFile(scope);
      if (picked) await openBackup(picked.path);
    } catch (error) {
      setRefusal(failureText(error));
    }
  }

  function show(backup: OpenedBackup) {
    setActive(backup);
    setComparison(null);
    setDeleted(null);
    setDone(null);
    if (subject) void compare(backup, recordTarget(subject));
    else void loadDeleted(backup);
  }

  async function loadDeleted(backup: OpenedBackup) {
    try {
      setDeleted(await restoreService.listRestoreDeleted(scope, backup.info.sourceId));
    } catch (error) {
      setRefusal(failureText(error));
    }
  }

  const compare = useCallback(
    async (backup: OpenedBackup, next: RestoreTarget) => {
      try {
        const result = await restoreService.compareRestore(scope, backup.info.sourceId, next);
        setTarget(next);
        setComparison(result);
        setChosen(new Set(result.differences.filter((d) => d.chosenAtFirst).map((d) => d.key)));
        setAnswers(result.nicknameTaken ? { nickname: "" } : {});
      } catch (error) {
        setRefusal(failureText(error));
      }
    },
    [scope],
  );

  async function restore(confirmed: boolean) {
    if (!active || !comparison || !target) return;
    setApplying(true);
    setRefusal(null);
    try {
      await restoreService.applyRestore(scope, {
        sourceId: active.info.sourceId,
        target,
        chosenKeys: [...chosen],
        answers,
        confirmed,
      });
      setConfirming(false);
      onRestored?.();
      if (subject) {
        // A record's own page: back to it, with what was restored in place.
        notify(`Restored ${comparison.label} from the backup.`);
        onOpenChange(false);
        return;
      }
      // The Database menu's list: back to the list, the backup still open
      // (031 FR-018).
      setDone(`Restored ${comparison.label}.`);
      setComparison(null);
      await loadDeleted(active);
    } catch (error) {
      // Taking a record off another policy or host asks first (031 FR-015).
      if (!confirmed && error instanceof CommandFailure && error.code === "CONFIRMATION_REQUIRED") {
        setConfirming(true);
        return;
      }
      setConfirming(false);
      setRefusal(failureText(error));
    } finally {
      setApplying(false);
    }
  }

  function press() {
    if (!comparison) return;
    // Restoring over what is there asks first; bringing a deleted record
    // back adds only (031 FR-015).
    if (comparison.mode === "changed") setConfirming(true);
    else void restore(false);
  }

  const title = subject ? `Restore ${subject.name} from a backup` : "Restore records from a backup";
  const chooser = !active;
  return (
    <>
      <Dialog
        open={open}
        onOpenChange={onOpenChange}
        title={title}
        size="lg"
        tall
        dismissible={!applying && opening === null}
      >
        <div className="hd-restore">
          {note && <p className="hd-banner">{note}</p>}
          {refusal && (
            <p className="hd-banner hd-banner--error" role="alert">
              {refusal}
            </p>
          )}
          {done && (
            <p className="hd-banner" role="status">
              {done}
            </p>
          )}
          {chooser ? (
            <BackupChooser
              list={list}
              opened={opened}
              selected={selected}
              onSelect={setSelected}
              busy={opening}
              onOpen={() => void openBackup(selected)}
              onChooseOther={() => void chooseOther()}
            />
          ) : (
            <>
              <div className="hd-restore-compare__head">
                <p>
                  Backup from{" "}
                  {active.info.madeAt ? formatDateTime(active.info.madeAt) : "an unknown time"}
                  {active.info.upgraded && " (read through an updated copy)"}
                </p>
                <Button size="sm" onClick={() => setActive(null)}>
                  Choose another backup
                </Button>
              </div>
              {!subject && deleted && !comparison && (
                <DeletedRecords deleted={deleted} onOpen={(next) => void compare(active, next)} />
              )}
              {comparison && (
                <>
                  {!subject && (
                    <Button size="sm" variant="ghost" onClick={() => setComparison(null)}>
                      Back to the list
                    </Button>
                  )}
                  <Comparison
                    scope={scope}
                    sourceId={active.info.sourceId}
                    comparison={comparison}
                    chosen={chosen}
                    onChosenChange={setChosen}
                    answers={answers}
                    onAnswersChange={setAnswers}
                  />
                  <div className="hd-dialog__footer">
                    <Button
                      variant="primary"
                      pending={applying}
                      disabled={!canRestore(comparison, chosen, answers)}
                      onClick={press}
                    >
                      Restore
                    </Button>
                  </div>
                </>
              )}
            </>
          )}
        </div>
      </Dialog>
      {comparison && (
        <ConfirmDialog
          open={confirming}
          onOpenChange={setConfirming}
          title={`Restore ${comparison.label} from this backup?`}
          description={`This replaces what ${comparison.label} has now with what the backup holds, for the ${chosen.size} ${chosen.size === 1 ? "choice" : "choices"} you ticked. Nothing else changes.`}
          confirmLabel="Restore"
          onConfirm={() => restore(true)}
        />
      )}
    </>
  );
}

function recordTarget(subject: RestoreSubject): RestoreTarget {
  return { kind: subject.kind, recordId: subject.id };
}

function failureText(error: unknown): string {
  if (error instanceof CommandFailure) return error.message;
  return "That couldn’t be done. Nothing has been changed.";
}

function BackupChooser({
  list,
  opened,
  selected,
  onSelect,
  busy,
  onOpen,
  onChooseOther,
}: {
  list: BackupList | null;
  opened: OpenedBackup[];
  selected: string;
  onSelect: (path: string) => void;
  busy: RestoreSourceProgress | "asking" | null;
  onOpen: () => void;
  onChooseOther: () => void;
}) {
  const backups: BackupInfo[] = list?.backups ?? [];
  return (
    <form
      className="hd-restore-chooser"
      onSubmit={(event) => {
        event.preventDefault();
        if (selected && busy === null) onOpen();
      }}
    >
      <DialogLoading when={list === null} />
      {list === null && <p>Looking for backups…</p>}
      {list !== null && backups.length === 0 && (
        <p className="hd-banner">There are no backups of this database in its backup folder.</p>
      )}
      {backups.length > 0 && (
        <fieldset className="hd-restore-backups">
          <legend>Backups, newest first</legend>
          {backups.map((backup) => (
            <label key={backup.path}>
              <input
                type="radio"
                name="restore-backup"
                checked={selected === backup.path}
                onChange={() => onSelect(backup.path)}
              />
              {formatDateTime(backup.madeAt)} — {formatBytes(backup.sizeBytes)}
              {opened.some((o) => o.path === backup.path) && " (open)"}
            </label>
          ))}
        </fieldset>
      )}
      {busy !== null && (
        <div role="status">
          <p>{busy === "asking" ? "Opening the backup…" : PHASES[busy.phase]}</p>
          {busy !== "asking" && busy.total > 0 && (
            <ProgressBar
              value={{ processed: busy.processed, total: busy.total }}
              label="Progress"
            />
          )}
        </div>
      )}
      <div className="hd-dialog__footer">
        <Button onClick={onChooseOther} disabled={busy !== null}>
          Choose another backup file…
        </Button>
        <Button type="submit" variant="primary" disabled={!selected} pending={busy !== null}>
          Open
        </Button>
      </div>
    </form>
  );
}

function DeletedRecords({
  deleted,
  onOpen,
}: {
  deleted: DeletedList;
  onOpen: (target: RestoreTarget) => void;
}) {
  const none = deleted.firearms.length + deleted.accessories.length + deleted.policies.length === 0;
  if (none) return <p className="hd-banner">Nothing was deleted since this backup.</p>;
  return (
    <div className="hd-restore-deleted">
      <Group
        title="Firearms"
        items={deleted.firearms.map((item) => ({
          id: item.backupId,
          label: item.label,
          detail: `${item.photoCount} photos, ${item.documentCount} documents`,
        }))}
        onOpen={(id) => onOpen({ kind: "firearm", backupId: id })}
      />
      <Group
        title="Accessories"
        items={deleted.accessories.map((item) => ({
          id: item.backupId,
          label: item.label,
          detail: `${item.photoCount} photos, ${item.documentCount} documents`,
        }))}
        onOpen={(id) => onOpen({ kind: "accessory", backupId: id })}
      />
      <Group
        title="Insurance policies"
        items={deleted.policies.map((item) => ({
          id: item.backupId,
          label: item.label,
          detail: `${item.startDate} to ${item.endDate}`,
        }))}
        onOpen={(id) => onOpen({ kind: "policy", backupId: id })}
      />
    </div>
  );
}

function Group({
  title,
  items,
  onOpen,
}: {
  title: string;
  items: { id: number; label: string; detail: string }[];
  onOpen: (id: number) => void;
}) {
  if (items.length === 0) return null;
  return (
    <section aria-label={title}>
      <h3>{title} deleted since this backup</h3>
      <ul className="hd-restore-list">
        {items.map((item) => (
          <li key={item.id}>
            <span>
              {item.label} <span className="hd-hint">({item.detail})</span>
            </span>
            <Button size="sm" onClick={() => onOpen(item.id)}>
              Restore…
            </Button>
          </li>
        ))}
      </ul>
    </section>
  );
}
