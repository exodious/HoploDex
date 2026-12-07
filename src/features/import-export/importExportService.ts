import { invoke } from "../../services/tauriClient";
import type { SessionScope } from "../session/sessionScope";
import type {
  ChosenPath,
  ExportCollectionInput,
  ExportDatabaseInput,
  ExportDatabaseResult,
  ExportResult,
  ExportScope,
  GetExportScopeInput,
  ImportCollectionInput,
  ImportResult,
  ImportTemplateResult,
  ResolveImportConflictsInput,
  ResolveResult,
  SaveImportTemplateInput,
} from "./types";

export function getExportScope(
  scope: SessionScope,
  input: GetExportScopeInput,
): Promise<ExportScope> {
  return scope.invoke<ExportScope>("get_export_scope", { input });
}

/** Asks the user for the spreadsheets to import in the OS's chooser, which the
 * backend opens and answers: the page gets a token for each file, never a
 * path it could name itself. Empty when the user cancels. */
export function chooseImportFiles(scope: SessionScope): Promise<ChosenPath[]> {
  return scope.invoke<ChosenPath[]>("choose_import_files");
}

/** Asks the user for the folder to export to, as `chooseImportFiles` does;
 * null when the user cancels. */
export function chooseExportFolder(scope: SessionScope): Promise<ChosenPath | null> {
  return scope.invoke<ChosenPath | null>("choose_export_folder");
}

export function exportCollection(
  scope: SessionScope,
  input: ExportCollectionInput,
): Promise<ExportResult> {
  return scope.invoke<ExportResult>("export_collection", { input });
}

/** Asks the user for the folder a new database goes in, as `chooseExportFolder`
 * does (037 FR-003); null when the user cancels. */
export function chooseExportDatabaseFolder(scope: SessionScope): Promise<ChosenPath | null> {
  return scope.invoke<ChosenPath | null>("choose_export_database_folder");
}

/** Exports the scope to a new database; the passphrase is chosen in the native
 * dialog this opens, never in the page (037 FR-004). Rejects with
 * `PASSPHRASE_CANCELED` when the user cancels it. */
export function exportToNewDatabase(
  scope: SessionScope,
  input: ExportDatabaseInput,
): Promise<ExportDatabaseResult> {
  return scope.invoke<ExportDatabaseResult>("export_to_new_database", { input });
}

/** Saves a blank import spreadsheet in the folder `chooseExportFolder`
 * picked (015 FR-001). */
export function saveImportTemplate(
  scope: SessionScope,
  input: SaveImportTemplateInput,
): Promise<ImportTemplateResult> {
  return scope.invoke<ImportTemplateResult>("save_import_template", { input });
}

export function importCollection(
  scope: SessionScope,
  input: ImportCollectionInput,
): Promise<ImportResult> {
  return scope.invoke<ImportResult>("import_collection", { input });
}

/** Stops the running import if it is still reading its files; the pending
 * `importCollection` then fails with `OPERATION_STOPPED`. Unscoped: it acts on
 * the running operation, and does nothing once rows are being saved
 * (008 contracts/tauri-commands.md `cancel_import`). */
export function cancelImport(): Promise<null> {
  return invoke<null>("cancel_import");
}

export function resolveImportConflicts(
  scope: SessionScope,
  input: ResolveImportConflictsInput,
): Promise<ResolveResult> {
  return scope.invoke<ResolveResult>("resolve_import_conflicts", { input });
}
