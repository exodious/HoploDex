import type { SessionScope } from "../session/sessionScope";
import type { RestoreSourceInfo } from "../restore/types";
import type {
  ApplyImportInput,
  ChosenPath,
  DatabaseImportResult,
  ImportCheck,
  ImportChoice,
  ImportKind,
  ImportList,
} from "./types";

// Typed wrappers for importing records from another HoploDex database (032
// contracts/tauri-commands.md). Closing sources is 031's `closeRestoreSources`,
// and progress its `onRestoreSourceProgress`. No passphrase passes through
// here: the backend tries the saved one and otherwise asks in the native dialog.

/** The OS's chooser for a database file, which Rust opens and keeps the
 * answer of for `openImportSource`; null when the user cancels. */
export function chooseImportDatabaseFile(scope: SessionScope): Promise<ChosenPath | null> {
  return scope.invoke<ChosenPath | null>("choose_import_database_file");
}

/** Opens a database from this computer's recent list, or the file just
 * chosen, as a source; it stays open until `closeRestoreSources` or a lock. */
export function openImportSource(
  scope: SessionScope,
  databasePath: string,
): Promise<RestoreSourceInfo> {
  return scope.invoke<RestoreSourceInfo>("open_import_source", { databasePath });
}

/** `limit` is required: the backend applies no default or cap of its own. */
export function listImportRecords(
  scope: SessionScope,
  sourceId: number,
  query: string,
  kind: ImportKind,
  hideHere: boolean,
  limit: number,
): Promise<ImportList> {
  return scope.invoke<ImportList>("list_import_records", {
    sourceId,
    query,
    kind,
    hideHere,
    limit,
  });
}

export function checkImport(
  scope: SessionScope,
  sourceId: number,
  choices: ImportChoice[],
): Promise<ImportCheck> {
  return scope.invoke<ImportCheck>("check_import", { sourceId, choices });
}

export function applyImport(
  scope: SessionScope,
  args: ApplyImportInput,
): Promise<DatabaseImportResult> {
  return scope.invoke<DatabaseImportResult>("apply_import", { ...args });
}
