import { listen } from "../../services/tauriClient";
import type { ChosenPath } from "../import-export/types";
import type { SessionScope } from "../session/sessionScope";
import type {
  DeletedList,
  RestoreAnswers,
  RestoreComparison,
  RestoreResult,
  RestoreSourceInfo,
  RestoreSourceProgress,
  RestoreTarget,
} from "./types";

// Typed wrappers for restoring records from a backup (031
// contracts/tauri-commands.md). No passphrase passes through here: the backend
// tries the saved one and otherwise asks in the native dialog.

/** Asks the user for a backup file in the OS's chooser Rust opens, which keeps
 * the answer for `openRestoreSource`; null when the user cancels. */
export function chooseRestoreBackupFile(scope: SessionScope): Promise<ChosenPath | null> {
  return scope.invoke<ChosenPath | null>("choose_restore_backup_file");
}

/** Opens a backup (one `listBackups` listed, or the file just chosen) for
 * comparing. It stays open until `closeRestoreSources` or a lock. */
export function openRestoreSource(
  scope: SessionScope,
  backupPath: string,
): Promise<RestoreSourceInfo> {
  return scope.invoke<RestoreSourceInfo>("open_restore_source", { backupPath });
}

export function closeRestoreSources(scope: SessionScope): Promise<void> {
  return scope.invoke<void>("close_restore_sources");
}

export function listRestoreDeleted(scope: SessionScope, sourceId: number): Promise<DeletedList> {
  return scope.invoke<DeletedList>("list_restore_deleted", { sourceId });
}

export function compareRestore(
  scope: SessionScope,
  sourceId: number,
  target: RestoreTarget,
): Promise<RestoreComparison> {
  return scope.invoke<RestoreComparison>("compare_restore", { sourceId, target });
}

/** A photo's thumbnail in the backup, as raw bytes. */
export function getRestoreThumbnail(
  scope: SessionScope,
  sourceId: number,
  photoBackupId: number,
): Promise<ArrayBuffer> {
  return scope.invoke<ArrayBuffer>("get_restore_thumbnail", { sourceId, photoBackupId });
}

export function applyRestore(
  scope: SessionScope,
  args: {
    sourceId: number;
    target: RestoreTarget;
    chosenKeys: string[];
    answers: RestoreAnswers;
    confirmed: boolean;
  },
): Promise<RestoreResult> {
  return scope.invoke<RestoreResult>("apply_restore", args);
}

export function onRestoreSourceProgress(
  handler: (progress: RestoreSourceProgress) => void,
): () => void {
  return listen<RestoreSourceProgress>("restore_source:progress", handler);
}

/** The backend closed every open backup (a screen lock or sleep that left the
 * database open); `reason` is `screen-lock`, `sleep` or `closed`. */
export function onRestoreSourcesClosed(handler: (reason: string) => void): () => void {
  return listen<{ reason: string }>("restore_sources:closed", (payload) => handler(payload.reason));
}
