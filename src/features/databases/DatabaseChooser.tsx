import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Button } from "../../components";
import { CommandFailure, listen } from "../../services/tauriClient";
import { BrandMark } from "../app/BrandMark";
import { ThemeToggle } from "../app/ThemeToggle";
import { useSession } from "../session/sessionStore";
import { useIdleActivity, withIdlePaused } from "../session/useIdleActivity";
import { CreateDatabaseDialog } from "./CreateDatabaseDialog";
import * as databasesService from "./databasesService";
import { backupProblemOf } from "./backupProblem";
import type { BackupProblem } from "./backupProblem";
import type { ChosenPath } from "../import-export/types";
import { databaseNameOf } from "./paths";
import { RecentDatabaseRow } from "./RecentDatabaseRow";
import { CatalogPlate } from "./plate/CatalogPlate";
import { RestoreBackupDialog } from "./RestoreBackupDialog";
import { MoveHereDialog } from "../linked-copies/MoveHereDialog";
import { moveLinkedCopyHere } from "../linked-copies/linkedCopiesService";
import type { ChooserRow, OpenElsewhere } from "./RecentDatabaseRow";
import type {
  ChooserNotice,
  ChooserState,
  OperationKind,
  UpgradeFailedDetails,
  UpgradeNeededDetails,
} from "./types";
import { UpgradeFolderDialog, UpgradeProgressDialog, UpgradeQuestion } from "./UpgradeDialogs";
import { BACKUP_OUT_OF_REACH_REASON } from "./outOfReach";
import { FlatpakReachNote } from "./FlatpakReachNote";
import { setTroubleshootingLog } from "../app/troubleshootingLog";
import "../app/AppShell.css";
import "./databases.css";

/** Sent when the screen locks, the computer goes to sleep or wakes (003
 * FR-007), or an upgrade question goes unanswered for the idle time (009
 * FR-010). The backend has already dropped any database waiting for its
 * upgrade (and, at a lock or sleep, taken any passphrase dialog down); the
 * chooser closes the question. */
const CLEAR_PASSPHRASE_FIELDS = "system:clear-passphrase-fields";

const WELCOME =
  "HoploDex keeps your collection in an encrypted database file that only your passphrase opens.";

/** What a failed open says, in the selected row (003 contracts/ui-databases.md
 * §1 "Open failures"). `DATABASE_NOT_FOUND` and `DATABASE_OPEN_ELSEWHERE`
 * are shown by the row itself. A sentence names a database in quotes. */
function openFailureText(databaseName: string, error: unknown): string {
  const name = `“${databaseName}”`;
  if (!(error instanceof CommandFailure)) return `HoploDex couldn't open ${name}.`;
  switch (error.code) {
    case "PASSPHRASE_INCORRECT":
      if (savedPassphraseFailed(error))
        return `The saved passphrase no longer opens ${name}. Choose Open… to enter its passphrase; the saved copy will be updated.`;
      return `That passphrase didn't open ${name}. Either the passphrase is wrong, or the file isn't a HoploDex database or is damaged.`;
    case "DATABASE_IN_USE":
      return `${name} is open in another copy of HoploDex, on this computer or another one. Close it there first.`;
    case "DATABASE_NEWER_VERSION":
      return `${name} was last used by a newer version of HoploDex, which upgraded it. Update HoploDex to open it. The file has not been changed. A backup saved before that upgrade opens in this version: look for one whose name ends in “before” and a version number, in ${newerVersionFolder(error)}.`;
    case "UPGRADE_FAILED": {
      const { backupPath } = (error.details ?? {}) as Partial<UpgradeFailedDetails>;
      return `HoploDex couldn't upgrade ${name}. It is as it was before, and hasn't been opened. The backup saved before the upgrade is ${backupPath ?? "not known"}.`;
    }
    case "DATABASE_DAMAGED":
      return `${name} is damaged and can't be opened.`;
    case "DISK_FULL": {
      const full = `The disk is full, so HoploDex couldn't open ${name}. Free some space on the drive that holds it, then try again. The file has not been changed.`;
      // A full disk during the upgrade names the backup made before it (009
      // FR-015); one while opening has no backup to name.
      const { backupPath } = (error.details ?? {}) as Partial<UpgradeFailedDetails>;
      return typeof backupPath === "string" && backupPath
        ? `${full} The upgrade didn't happen; the backup made before it is at ${backupPath}.`
        : full;
    }
    case "DATABASE_UNREADABLE":
      return `HoploDex can't read ${name}: it doesn't have permission to open the file, or the drive or network holding it isn't available. The file has not been changed.`;
    default:
      return error.message;
  }
}

/** Where `DATABASE_NEWER_VERSION` says to look for the backup made before the
 * newer version's upgrade (009 FR-018, contracts/ui.md §8). */
function newerVersionFolder(error: CommandFailure): string {
  const folder = error.details?.backupFolder;
  return typeof folder === "string" && folder
    ? folder
    : "the “HoploDex backups” folder next to the database, or the backup location you chose for it";
}

const BACKUP_FAILURE: Record<Extract<ChooserNotice, { kind: "backupFailed" }>["reason"], string> = {
  locationUnavailable: "the backup location is not available",
  insufficientSpace:
    "there isn't enough free space on the drive that holds the backups. Free some space on it, or change the backup location",
  interrupted: "the backup was interrupted",
  io: "the backup was interrupted",
  databaseUnreachable: "its file could not be reached",
  outOfReach: BACKUP_OUT_OF_REACH_REASON,
};

/** The passphrase saved on this computer didn't open the database (003 US5-5). */
function savedPassphraseFailed(error: unknown): boolean {
  return (
    error instanceof CommandFailure &&
    error.code === "PASSPHRASE_INCORRECT" &&
    error.details?.savedPassphraseFailed === true
  );
}

/** Whether a failed open offers restoring from a backup: the database is
 * damaged, or the passphrase didn't open it (at page 1 the two look the
 * same), and this computer knows of backups of it (003 FR-028, US3-6). */
function offersRestore(error: unknown): boolean {
  return (
    error instanceof CommandFailure &&
    (error.code === "DATABASE_DAMAGED" || error.code === "PASSPHRASE_INCORRECT") &&
    error.details?.backupsAvailable === true
  );
}

/** What a sleep stopped, as the notice names it (003 FR-037). */
const STOPPED_OPERATION: Record<OperationKind, string> = {
  backup: "a backup",
  passphraseChange: "the passphrase change",
  restore: "a restore",
  import: "an import",
  export: "an export",
  deleteBackups: "the deletion of its backups",
  moveBackups: "the move of its backups",
  upgrade: "an upgrade",
  makeLinkedCopy: "the making of a linked copy",
  // Never in a notice: with nothing open, the move's own error says it.
  moveLinkedCopy: "the move of a linked copy",
  checkImport: "the check of an import",
  // Never in a notice: a stopped rebuild just runs at the next close (#417).
  rebuild: "a rewrite of the file",
};

/** "<n> are still in <folder>, and HoploDex no longer manages them there." */
function stillIn(count: number, folder: string) {
  const one = count === 1;
  return `${count} ${one ? "is" : "are"} still in ${folder}, and HoploDex no longer manages ${one ? "it" : "them"} there.`;
}

function stoppedText(notice: Extract<ChooserNotice, { kind: "operationStopped" }>, name: string) {
  // A screen lock stops a check too, so no cause is named (032 FR-016).
  if (notice.operation === "checkImport") {
    return `The check of an import was stopped. Nothing was imported, and ${name} is unchanged.`;
  }
  // Nor for these: any lock stops them (003 FR-037).
  if (notice.operation === "makeLinkedCopy") {
    return `Making the linked copy was stopped. No copy was made, and ${name} is unchanged.`;
  }
  if (notice.operation === "passphraseChange" && notice.byLock) {
    return `The passphrase change was stopped. ${name} still opens with its current passphrase.`;
  }
  if (notice.operation === "restore" && notice.byLock) {
    return `The restore was stopped. Nothing was restored, and ${name} is unchanged.`;
  }
  if (notice.operation === "deleteBackups") {
    return `The computer went to sleep while the backups of ${name} were being deleted, so it was stopped. ${notice.deletedCount ?? 0} were deleted; the rest are still there. You can delete them in its Database settings.`;
  }
  if (notice.operation === "moveBackups") {
    return `The computer went to sleep while the backups of ${name} were being moved, so it was stopped. ${stillIn(notice.leftBehindCount ?? 0, notice.folder ?? "the old backup location")} The new backup location is kept.`;
  }
  const stopped = `The computer went to sleep while ${STOPPED_OPERATION[notice.operation]} was running, so it was stopped.`;
  if (notice.operation === "import") {
    const count = notice.importedCount ?? 0;
    const undecided = notice.undecidedCount ?? 0;
    const unmounted = notice.unmountedCount ?? 0;
    const imported = `${count} ${count === 1 ? "row was" : "rows were"} imported before it stopped`;
    const mounts =
      unmounted > 0
        ? ` ${unmounted} mounted-on ${unmounted === 1 ? "cell couldn't be applied, so that row was" : "cells couldn't be applied, so those rows were"} imported unmounted; import the file again to see why.`
        : "";
    // Issue #249: a stopped resolution's undecided rows are decided by importing again.
    return undecided > 0
      ? `${stopped} ${imported}, and ${undecided} matching ${undecided === 1 ? "row wasn't" : "rows weren't"} decided. Import the file again to decide them; rows already imported will be found as matches.${mounts}`
      : `${stopped} ${imported}. You can import the file again; rows already imported will be found as matches.${mounts}`;
  }
  return `${stopped} ${name} is as it was before it started.`;
}

/** 013 FR-021: what the log is designed to leave out, and no wider a claim. */
const TROUBLESHOOTING_LOG_NOTICE =
  "While HoploDex is before version 1.0, it keeps a troubleshooting log on this computer, up to 4 MiB and for up to 14 days. It is designed to leave out your records, file names, passphrases and how many items you have. Nothing is sent anywhere, and you can read it before you share it. You can turn it off in About.";

/** 043 FR-013: locking is now a setting of this computer, not of each database. */
const LOCK_MOVED_NOTICE =
  "Locking is now a setting of this computer, not of each database. It locks after 10 minutes without use, at sleep, and when the screen locks where this computer reports it, for every database you open here. Locking choices stored in your databases are no longer used. To change this, open a database and choose Database settings.";

/** A notice's sentence (003 contracts/ui-databases.md §1 "Notices"), or `null`
 * for one with nothing to say, such as an ordinary close. */
function noticeText(notice: ChooserNotice): string | null {
  if (notice.kind === "troubleshootingLog") return TROUBLESHOOTING_LOG_NOTICE;
  if (notice.kind === "lockMoved") return LOCK_MOVED_NOTICE;
  const name = `“${databaseNameOf(notice.databasePath)}”`;
  switch (notice.kind) {
    case "closed":
      if (!["lockedByUser", "idle", "sleep", "screenLocked"].includes(notice.reason)) return null;
      return notice.reason === "idle" && notice.idleMinutes
        ? `HoploDex locked ${name} after ${notice.idleMinutes} ${notice.idleMinutes === 1 ? "minute" : "minutes"} without use.`
        : `HoploDex locked ${name}.`;
    case "changesNotSent":
      return `${name} was closed, but some changes were not sent to the exchange folder. They are kept.`;
    case "takenOver":
      return `${name} was taken over on another computer, so HoploDex stopped saving to it here and closed it.`;
    case "rebuildFailed":
      return `${name} was closed, but deleted items couldn't be cleared from its file${notice.diskNearlyFull ? " because the disk is nearly full" : ""}. HoploDex will try again at the next close.`;
    case "backupFailed":
      return `${name} was not backed up: ${BACKUP_FAILURE[notice.reason]}. Its changes will be backed up at the next close.`;
    case "pendingChangesLost":
      return `Unsaved changes could not be kept when ${name} locked.`;
    case "operationStopped":
      return stoppedText(notice, name);
    case "backupsLeftBehind":
      return `The backups of ${name} were not all moved. ${stillIn(notice.count, notice.folder)}`;
  }
}

/** A notice as the chooser lists it. */
interface ShownNotice {
  id: number;
  text: string;
  name: string;
  /** The database it is about; empty for one that is about none. Databases of one name in
   * different folders are told apart by it. */
  path: string;
  changeLocation: boolean;
  /** 013 FR-020: the notice about the log offers to turn it off. */
  turnOffLog: boolean;
}

/** Whether two listed notices say the same of the same database. */
function sameNotice(a: ShownNotice, b: ShownNotice): boolean {
  return a.text === b.text && a.path === b.path;
}

/** The notices worth a line, each sentence once per database, numbered from `firstId`. */
function shownNotices(notices: ChooserNotice[], firstId: number): ShownNotice[] {
  return notices
    .flatMap((notice, index) => {
      const text = noticeText(notice);
      // A backup location that let it down can be changed once the database
      // is open again.
      const changeLocation =
        notice.kind === "backupFailed" &&
        (notice.reason === "locationUnavailable" ||
          notice.reason === "insufficientSpace" ||
          notice.reason === "outOfReach");
      const turnOffLog = notice.kind === "troubleshootingLog";
      const name =
        turnOffLog || notice.kind === "lockMoved" ? "" : databaseNameOf(notice.databasePath);
      const path = "databasePath" in notice ? notice.databasePath : "";
      return text ? [{ id: firstId + index, text, name, path, changeLocation, turnOffLog }] : [];
    })
    .filter((notice, index, all) => all.findIndex((n) => sameNotice(n, notice)) === index);
}

/** Why the last open of a row failed. */
type Failure =
  | { path: string; kind: "message"; message: string; restore: boolean }
  | { path: string; kind: "notFound" }
  | { path: string; kind: "elsewhere"; elsewhere: OpenElsewhere }
  /** A linked copy that belongs to another computer (042 FR-014). */
  | { path: string; kind: "linkedElsewhere" };

/** A database that waits to be upgraded, from `UPGRADE_NEEDED`, while the row
 * is busy (009 contracts/ui.md §1-§3). */
interface Upgrade {
  row: ChooserRow;
  awaitingId: number;
  version: string;
  /** The backup location, unless the user chose another folder. */
  backupFolder: string;
  /** `question`: asked, nothing written. `running`: the backup is made, then
   * the upgrade. `folder`: the backup couldn't be saved, so another folder is
   * offered. */
  stage: "question" | "running" | "folder";
  /** The folder chosen for this one backup, once there is one. */
  chosenFolder?: ChosenPath;
  problem?: BackupProblem;
}

export interface DatabaseChooserProps {
  /** The database just closed, selected in place of the backend's choice
   * (003 FR-033). */
  selectPath?: string | null;
}

/** The full-window screen shown whenever no database is open (003 FR-020,
 * FR-021): the known databases, the selected one's passphrase, and the ways
 * to create or find another. It never shows anything from a collection. */
export function DatabaseChooser({ selectPath = null }: DatabaseChooserProps) {
  const session = useSession();
  const [state, setState] = useState<ChooserState | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  /** Files found with "Open another database file…", not yet in the list. */
  const [picked, setPicked] = useState<ChooserRow[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [notices, setNotices] = useState<ShownNotice[]>([]);
  /** Numbers the notices, including those that come later. */
  const noticeCount = useRef(0);
  const [restoring, setRestoring] = useState<ChooserRow | null>(null);
  const [moving, setMoving] = useState<ChooserRow | null>(null);
  const [creating, setCreating] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  /** Rows whose saved passphrase no longer opens them, which ask for it. */
  const [savedFailed, setSavedFailed] = useState<ReadonlySet<string>>(new Set());
  /** The database waiting for its upgrade, if one is (009 FR-010). */
  const [upgrade, setUpgrade] = useState<Upgrade | null>(null);

  useEffect(() => {
    let current = true;
    databasesService.getChooserState().then(
      (loaded) => {
        if (!current) return;
        setState(loaded);
        const wanted = selectPath ?? loaded.selectedPath;
        setSelected(loaded.recent.some((r) => r.path === wanted) ? wanted : loaded.selectedPath);
        setNotices(shownNotices(loaded.notices, noticeCount.current));
        noticeCount.current += loaded.notices.length;
      },
      () => current && setLoadError("HoploDex couldn't read its list of databases."),
    );
    return () => {
      current = false;
    };
  }, [selectPath]);

  /** Reads the list again, adding any notices that came to those listed, each
   * sentence once per database. */
  const reload = useCallback(() => {
    databasesService.getChooserState().then(
      (loaded) => {
        setState(loaded);
        const added = shownNotices(loaded.notices, noticeCount.current);
        noticeCount.current += loaded.notices.length;
        setNotices((current) => [
          ...current.filter((old) => !added.some((notice) => sameNotice(notice, old))),
          ...added,
        ]);
      },
      () => {},
    );
  }, []);

  // Notices that come once the chooser shows, such as what a sleep stopped
  // (003 FR-037).
  useEffect(() => databasesService.onChooserNotices(reload), [reload]);

  const rows = useMemo<ChooserRow[]>(() => {
    const known: ChooserRow[] = (state?.recent ?? []).map(
      ({
        path,
        name,
        available,
        unavailableReason,
        passphraseSaved,
        passphraseTerm,
        lastOpenedAt,
        backups,
        changedSinceLeftAt,
      }) => ({
        path,
        name,
        available,
        unavailableReason,
        passphraseSaved,
        passphraseTerm,
        details: { lastOpenedAt, backups, changedSinceLeftAt },
      }),
    );
    return [...picked.filter((row) => !known.some((k) => k.path === row.path)), ...known];
  }, [picked, state]);

  function select(path: string) {
    setSelected(path);
    setFailure(null);
  }

  /** Shows why an open, or an upgrade, failed in the row. */
  function showFailure(row: ChooserRow, error: unknown) {
    // Locked as it opened: the passphrase has been saved since the list was
    // read (003 FR-018).
    if (error instanceof CommandFailure && error.code === "DATABASE_CLOSED") {
      setSavedFailed((current) => new Set([...current].filter((path) => path !== row.path)));
      reload();
    }
    if (savedPassphraseFailed(error)) {
      setSavedFailed((current) => new Set(current).add(row.path));
    }
    if (error instanceof CommandFailure && error.code === "DATABASE_NOT_FOUND") {
      markUnavailable(row.path);
      setFailure({ path: row.path, kind: "notFound" });
    } else if (error instanceof CommandFailure && error.code === "DATABASE_LINKED_ELSEWHERE") {
      setFailure({ path: row.path, kind: "linkedElsewhere" });
    } else if (error instanceof CommandFailure && error.code === "DATABASE_OPEN_ELSEWHERE") {
      const details = error.details ?? {};
      setFailure({
        path: row.path,
        kind: "elsewhere",
        elsewhere: {
          machineName: String(details.machineName ?? "another computer"),
          since: String(details.since ?? ""),
        },
      });
    } else {
      setFailure({
        path: row.path,
        kind: "message",
        message: openFailureText(row.name, error),
        restore: offersRestore(error),
      });
    }
  }

  /** Opens `row` with the saved passphrase, or with one the native dialog
   * asks for. Canceling that dialog leaves the row as it was. */
  async function openRow(
    row: ChooserRow,
    options: { useSaved?: boolean; remember?: boolean; takingOver?: boolean } = {},
  ) {
    const before = failure;
    setOpening(row.path);
    setFailure(null);
    setAnnouncement(`Opening “${row.name}”…`);
    // The row stays busy while an upgrade is asked about (009 FR-010).
    let waitingForUpgrade = false;
    try {
      // On success the session replaces this screen with the collection.
      if (options.takingOver) await session.openDatabase(row.path, { takeOver: true });
      else if (options.useSaved) await session.openDatabase(row.path, { useSavedPassphrase: true });
      else if (options.remember) await session.openDatabase(row.path, { rememberPassphrase: true });
      else await session.openDatabase(row.path);
    } catch (error) {
      if (error instanceof CommandFailure && error.code === "PASSPHRASE_CANCELED") {
        setFailure(before);
      } else if (error instanceof CommandFailure && error.code === "UPGRADE_NEEDED") {
        const { awaitingId, version, backupFolder } =
          error.details as unknown as UpgradeNeededDetails;
        waitingForUpgrade = true;
        setUpgrade({ row, awaitingId, version, backupFolder, stage: "question" });
      } else {
        showFailure(row, error);
      }
    } finally {
      if (!waitingForUpgrade) setOpening(null);
      setAnnouncement("");
    }
  }

  /** Gives up on the waiting database: the backend drops it, with nothing
   * written, and the chooser is as before, with no message (009 FR-010). */
  function cancelUpgrade() {
    if (!upgrade) return;
    void stopUpgrade(upgrade.awaitingId);
    setUpgrade(null);
    setOpening(null);
  }

  /** Tells the backend to drop the waiting database, or stop its backup. If
   * it has already gone, there is nothing to do. */
  async function stopUpgrade(awaitingId: number) {
    try {
      await databasesService.cancelUpgrade(awaitingId);
    } catch {
      // Gone already, or past the point it can stop.
    }
  }

  /** Backs up, then upgrades, the waiting database, in the backup location or
   * in `folder`, chosen for this one backup (009 FR-011, FR-012). */
  async function startUpgrade(folder?: ChosenPath) {
    if (!upgrade) return;
    const { row, awaitingId } = upgrade;
    // The progress dialog listens before the request goes out, so the first
    // progress isn't missed.
    flushSync(() =>
      setUpgrade(
        (current) =>
          current && { ...current, stage: "running", chosenFolder: folder, problem: undefined },
      ),
    );
    try {
      // On success the session replaces this screen with the collection.
      if (folder) await session.upgradeDatabase(awaitingId, folder.token);
      else await session.upgradeDatabase(awaitingId);
    } catch (error) {
      const tried = folder?.path ?? upgrade.backupFolder;
      const problem = backupProblemOf(error, tried);
      if (problem) {
        // The database still waits.
        setUpgrade((current) => current && { ...current, stage: "folder", problem });
        return;
      }
      setUpgrade(null);
      setOpening(null);
      // A backup stopped by Cancel says nothing (009 contracts/ui.md §2), nor
      // does a question dismissed just before this answer (009 FR-010).
      const quiet = ["OPERATION_STOPPED", "DATABASE_CLOSED"];
      if (error instanceof CommandFailure && quiet.includes(error.code)) {
        // A lock after the upgrade answers this way, with the passphrase saved
        // by then (003 FR-018).
        reload();
      } else {
        showFailure(row, error);
      }
      return;
    }
    setUpgrade(null);
    setOpening(null);
  }

  // A sleep, a screen lock or the idle time drops the waiting database, so its
  // question closes as Cancel (009 contracts/ui.md §1). Input keeps it.
  const waitingId = upgrade && upgrade.stage !== "running" ? upgrade.awaitingId : null;
  useIdleActivity(waitingId !== null);
  useEffect(() => {
    if (waitingId === null) return;
    return listen<unknown>(CLEAR_PASSPHRASE_FIELDS, () => {
      void stopUpgrade(waitingId);
      setUpgrade(null);
      setOpening(null);
    });
  }, [waitingId]);

  function markUnavailable(path: string) {
    setState(
      (current) =>
        current && {
          ...current,
          recent: current.recent.map((r) => (r.path === path ? { ...r, available: false } : r)),
        },
    );
    setPicked((current) => current.map((r) => (r.path === path ? { ...r, available: false } : r)));
  }

  function inRecentList(path: string): boolean {
    return state?.recent.some((r) => r.path === path) ?? false;
  }

  async function removeRow(row: ChooserRow) {
    if (inRecentList(row.path)) await databasesService.removeRecentDatabase(row.path);
    setState(
      (current) =>
        current && { ...current, recent: current.recent.filter((r) => r.path !== row.path) },
    );
    setPicked((current) => current.filter((r) => r.path !== row.path));
    if (selected === row.path) setSelected(null);
    setFailure(null);
  }

  async function locateRow(row: ChooserRow) {
    const chosen = await chooseFile();
    if (chosen === null) return;
    setFailure(null);
    if (inRecentList(row.path)) {
      let located: Awaited<ReturnType<typeof databasesService.locateDatabase>>;
      try {
        located = await databasesService.locateDatabase(row.path, chosen);
      } catch (error) {
        // A file out of this copy's reach (a Flatpak) is refused with the
        // message that says how to fix it; the row stays as it was (011 T098,
        // 011 US1-8).
        const message =
          error instanceof CommandFailure ? error.message : `HoploDex couldn't use that file.`;
        setFailure({ path: row.path, kind: "message", message, restore: false });
        setAnnouncement(message);
        return;
      }
      setState(
        (current) =>
          current && {
            ...current,
            recent: current.recent
              .filter((r) => r.path === row.path || r.path !== located.path)
              .map((r) => (r.path === row.path ? located : r)),
          },
      );
      // The path the backend recorded, which may not be the one picked.
      select(located.path);
    } else {
      setPicked((current) =>
        current.map((r) =>
          r.path === row.path
            ? {
                path: chosen,
                name: databaseNameOf(chosen),
                available: true,
                passphraseSaved: false,
              }
            : r,
        ),
      );
      select(chosen);
    }
  }

  // The backend opens the chooser and keeps its answer: it takes a path off
  // the recent list from the page only when it's that answer.
  async function chooseFile(): Promise<string | null> {
    let picked: ChosenPath | null;
    try {
      picked = await withIdlePaused(() => databasesService.chooseDatabaseFile());
    } catch (error) {
      setAnnouncement(
        error instanceof CommandFailure ? error.message : "The file couldn't be chosen.",
      );
      return null;
    }
    return picked?.path ?? null;
  }

  async function openAnotherFile() {
    const chosen = await chooseFile();
    if (chosen === null) return;
    if (!rows.some((row) => row.path === chosen)) {
      setPicked((current) => [
        { path: chosen, name: databaseNameOf(chosen), available: true, passphraseSaved: false },
        ...current,
      ]);
    }
    select(chosen);
  }

  const firstRun = state !== null && rows.length === 0;
  const actionClass = firstRun ? "hd-chooser__action--large" : undefined;

  return (
    <div className="hd-chooser">
      <header className="hd-topbar">
        <div className="hd-topbar__inner">
          <div className="hd-brand hd-brand--static">
            <BrandMark />
            <span className="hd-brand__name">HoploDex</span>
          </div>
          <div className="hd-topbar__tools">
            <Button variant="ghost" size="sm" onClick={session.showAbout}>
              About HoploDex
            </Button>
            <ThemeToggle />
          </div>
        </div>
      </header>

      <div className="hd-chooser__stage">
        <div className="hd-chooser__stage-inner">
          <main className="hd-chooser__main">
            {loadError && (
              <p className="hd-banner hd-banner--error" role="alert">
                {loadError}
              </p>
            )}
            <div className="hd-chooser__notices" aria-live="polite">
              {notices.map((notice) => (
                <div key={notice.id} className="hd-banner hd-db-note hd-chooser__notice">
                  <p>{notice.text}</p>
                  {notice.changeLocation && (
                    <Button
                      size="sm"
                      onClick={() => {
                        session.requestSettings();
                        setNotices((current) =>
                          current.map((n) =>
                            n.id === notice.id
                              ? {
                                  ...n,
                                  text: `Its backup settings will open when you open “${n.name}”.`,
                                  changeLocation: false,
                                }
                              : n,
                          ),
                        );
                      }}
                    >
                      Change backup location…
                    </Button>
                  )}
                  {notice.turnOffLog && (
                    <Button
                      size="sm"
                      onClick={() => {
                        void setTroubleshootingLog("off").then(() =>
                          setNotices((current) =>
                            current.map((n) =>
                              n.id === notice.id
                                ? {
                                    ...n,
                                    text: "The troubleshooting log is off, and its files are deleted.",
                                    turnOffLog: false,
                                  }
                                : n,
                            ),
                          ),
                        );
                      }}
                    >
                      Turn off
                    </Button>
                  )}
                  <Button
                    variant="ghost"
                    size="sm"
                    icon="close"
                    aria-label="Dismiss"
                    onClick={() =>
                      setNotices((current) => current.filter((n) => n.id !== notice.id))
                    }
                  />
                </div>
              ))}
            </div>
            {state && (
              <>
                <h1 className="hd-chooser__title">
                  {firstRun ? "Welcome to HoploDex" : "Open a database"}
                </h1>
                {firstRun ? (
                  <p className="hd-chooser__welcome">{WELCOME}</p>
                ) : (
                  <ul className="hd-chooser__list" aria-label="Recent databases">
                    {rows.map((row) => {
                      const failed = failure?.path === row.path ? failure : null;
                      return (
                        <RecentDatabaseRow
                          key={row.path}
                          entry={row}
                          selected={row.path === selected}
                          disabled={opening !== null && opening !== row.path}
                          opening={opening === row.path}
                          error={failed?.kind === "message" ? failed.message : undefined}
                          unavailableNote={
                            failed?.kind === "notFound"
                              ? `“${row.name}” is no longer at this location.`
                              : // A refused Locate (011 T098).
                                !row.available && failed?.kind === "message"
                                ? failed.message
                                : undefined
                          }
                          elsewhere={failed?.kind === "elsewhere" ? failed.elsewhere : undefined}
                          linkedElsewhere={failed?.kind === "linkedElsewhere"}
                          onMoveHere={() => setMoving(row)}
                          savedFailed={savedFailed.has(row.path)}
                          keyringAvailable={state.keyringAvailable}
                          onSelect={() => select(row.path)}
                          onOpen={(useSaved, remember) => void openRow(row, { useSaved, remember })}
                          onRemove={() => void removeRow(row)}
                          onLocate={() => void locateRow(row)}
                          onGoBack={() => setFailure(null)}
                          onTakeOver={() => void openRow(row, { takingOver: true })}
                          onRestore={
                            failed?.kind === "message" && failed.restore
                              ? () => setRestoring(row)
                              : undefined
                          }
                        />
                      );
                    })}
                  </ul>
                )}
                <div
                  className={
                    firstRun
                      ? "hd-chooser__actions hd-chooser__actions--large"
                      : "hd-chooser__actions"
                  }
                >
                  <Button
                    variant={firstRun ? "primary" : "secondary"}
                    icon="plus"
                    className={actionClass}
                    disabled={opening !== null}
                    onClick={() => setCreating(true)}
                  >
                    Create a new database…
                  </Button>
                  <Button
                    variant="secondary"
                    icon="folder"
                    className={actionClass}
                    disabled={opening !== null}
                    onClick={() => void openAnotherFile()}
                  >
                    Open another database file…
                  </Button>
                </div>
                <FlatpakReachNote flatpak={state.flatpak} />
                <CreateDatabaseDialog
                  open={creating}
                  onOpenChange={setCreating}
                  suggested={state.suggested}
                  flatpak={state.flatpak}
                  onCreate={session.createDatabase}
                />
                {moving && (
                  <MoveHereDialog
                    open
                    name={moving.name}
                    onOpenChange={(open) => !open && setMoving(null)}
                    onMove={async () => {
                      // The passphrase is asked in the native window; the open that
                      // follows asks again (042 Clarification 11).
                      try {
                        await moveLinkedCopyHere(moving.path);
                      } catch (error) {
                        if (!(
                          error instanceof CommandFailure && error.code === "PASSPHRASE_CANCELED"
                        ))
                          setFailure({
                            path: moving.path,
                            kind: "message",
                            message: openFailureText(moving.name, error),
                            restore: false,
                          });
                        return;
                      }
                      setFailure(null);
                      void openRow(moving);
                    }}
                  />
                )}
                {restoring && (
                  <RestoreBackupDialog
                    open
                    onOpenChange={(open) => !open && setRestoring(null)}
                    name={restoring.name}
                    databasePath={restoring.path}
                    onLocked={(error) => showFailure(restoring, error)}
                  />
                )}
                {upgrade && (
                  <>
                    <UpgradeQuestion
                      open={upgrade.stage === "question"}
                      name={upgrade.row.name}
                      version={upgrade.version}
                      backupFolder={upgrade.backupFolder}
                      onUpgrade={() => void startUpgrade()}
                      onCancel={cancelUpgrade}
                    />
                    {upgrade.stage === "running" && (
                      <UpgradeProgressDialog
                        name={upgrade.row.name}
                        onCancel={() => void stopUpgrade(upgrade.awaitingId)}
                      />
                    )}
                    {upgrade.stage === "folder" && upgrade.problem && (
                      <UpgradeFolderDialog
                        problem={upgrade.problem}
                        name={upgrade.row.name}
                        awaitingId={upgrade.awaitingId}
                        flatpak={state.flatpak}
                        onChoose={(folder) => void startUpgrade(folder)}
                        onCancel={cancelUpgrade}
                      />
                    )}
                  </>
                )}
              </>
            )}
          </main>
          <CatalogPlate className="hd-chooser__plate" />
        </div>
      </div>

      <p className="hd-sr-only" role="status" aria-live="polite">
        {announcement}
      </p>
    </div>
  );
}
