// Mirrors src-tauri/core/src/commands/import_export.rs's wire shapes (camelCase)
// and the command inputs in src-tauri/src/commands/import_export.rs, 001 US5.

import type { ListFirearmsInput } from "../browse/types";
import type { MountedEntry, RecordRef } from "../mounts/types";

export type SpreadsheetFormat = "csv" | "xlsx";

/** A file or folder the user picked in the chooser the backend opened: the
 * token a command takes it by (the backend keeps the path itself), and the
 * path to show. */
export interface ChosenPath {
  token: string;
  path: string;
}

export interface ExportCollectionInput {
  format: SpreadsheetFormat;
  /** `choose_export_folder`'s token for the folder. */
  folderToken: string;
  scope: "all" | "filtered";
  filter?: ListFirearmsInput;
}

/** `export_to_new_database`'s input (037 contracts/tauri-commands.md). */
export interface ExportDatabaseInput {
  /** The new database's name, which is also its file's. */
  name: string;
  /** `choose_export_database_folder`'s token for the folder. */
  folderToken: string;
  scope: "all" | "filtered";
  filter?: ListFirearmsInput;
}

/** What `export_to_new_database` wrote and where (037 FR-012). */
export interface ExportDatabaseResult {
  path: string;
  name: string;
  firearms: number;
  accessories: number;
  policies: number;
  storageLocations: number;
  photos: number;
  documents: number;
  /** Each item that arrived unmounted, with why (037 FR-009). */
  unmounted: string[];
}

/** `save_import_template`'s input (015 contracts/tauri-commands.md). */
export interface SaveImportTemplateInput {
  format: SpreadsheetFormat;
  /** `choose_export_folder`'s token for the folder. */
  folderToken: string;
}

/** What `save_import_template` wrote: the workbook, or the firearm and
 * accessory CSV files, under the names it used (015 FR-007). */
export interface ImportTemplateResult {
  spreadsheetPath: string;
  /** Null for a workbook, which holds every sheet. */
  accessorySpreadsheetPath: string | null;
  /** Null for a workbook (016 FR-001). */
  policySpreadsheetPath: string | null;
  /** Null for a workbook (029 FR-012). */
  storageLocationSpreadsheetPath: string | null;
}

/** `get_export_scope`'s input (006 FR-020). */
export interface GetExportScopeInput {
  scope: "all" | "filtered";
  filter?: ListFirearmsInput;
}

/** What an export of a scope writes, and what it must disclose (005 FR-020,
 * 006 FR-021). */
export interface ExportScope {
  firearmCount: number;
  accessoryCount: number;
  /** 016 FR-005: the policies the scope exports, which the note names. */
  policyCount: number;
  /** 005 FR-020: a firearm in the scope has a classification. */
  includesRegistration: boolean;
  /** 006 FR-021: the scope holds an accessory. */
  includesAccessories: boolean;
  /** 029 FR-013: the scope holds a storage location, with its name and notes. */
  includesStorageLocations: boolean;
}

export interface ExportResult {
  spreadsheetPath: string;
  /** The second CSV file; null for a workbook, and when no accessory is
   * exported. */
  accessorySpreadsheetPath: string | null;
  /** The policy CSV file (016 FR-001); null for a workbook, and when no policy
   * is exported. */
  policySpreadsheetPath: string | null;
  /** The storage locations CSV file (029 FR-012); null for a workbook, and
   * when no location is exported. */
  storageLocationSpreadsheetPath: string | null;
  photosFolderPath: string;
  exportedFirearmCount: number;
  exportedAccessoryCount: number;
  exportedPolicyCount: number;
  exportedStorageLocationCount: number;
  /** Firearm and accessory photos together. */
  exportedPhotoCount: number;
  documentsFolderPath: string;
  /** Firearm, accessory and policy documents together (025 FR-008). */
  exportedDocumentCount: number;
}

export interface ImportCollectionInput {
  /** One file to three: the firearm, accessory and policy tables (006 FR-022,
   * 016 FR-007), as `choose_import_files`' tokens for them. */
  fileTokens: string[];
}

/** The payload of `import_collection:progress`: the bytes of the files read
 * while they are `reading`, then the rows saved while `importing`. */
export interface ImportProgress {
  phase: "reading" | "importing";
  /** The base name of the file being read; empty while `importing`. */
  file: string;
  processed: number;
  total: number;
}

/** Which table a report entry's row is in; `row` is its number in that table's
 * sheet, as a spreadsheet tool shows it, the header's row counted (issue #360). */
export type ImportTable = "firearms" | "accessories" | "policies" | "storagelocations";

export interface RowError {
  table: ImportTable;
  row: number;
  message: string;
}

export interface ImportConflict {
  conflictId: string;
  table: ImportTable;
  row: number;
  /** The firearm or accessory the row matched; null for a policy row. */
  existingRecord: RecordRef | null;
  /** False where 001 FR-032 would block a duplicate record (001 FR-026); always
   * true for an accessory, and always false for a policy (016 FR-010). */
  duplicateAllowed: boolean;
  /** A policy row's own name, insurer and policy number (016 FR-013); null for
   * a firearm or accessory row, whose `make` and `model` name it. */
  policy: { name: string; insuranceCompany: string; policyNumber: string } | null;
  make: string;
  model: string;
  serialNumber: string | null;
  /** An accessory's kind; null for a firearm. */
  kindName: string | null;
  /** Issue #56: everything mounted on the record when the row would dispose
   * of it while it is active, so replacing it can ask which go with it.
   * Empty otherwise. */
  mounted: MountedEntry[];
}

/** 004 FR-025: a blank caliber worked out from
 * the row's cartridge. */
export interface DerivedCaliber {
  table: ImportTable;
  row: number;
  /** As recorded (after snapping). */
  cartridge: string;
  /** As recorded. */
  caliber: string;
  source: "catalog" | "guess";
}

/** 004 FR-026, SC-007: a value changed to the spelling already in use. */
export interface SnappedValue {
  table: ImportTable;
  row: number;
  field:
    | "make"
    | "model"
    | "cartridge"
    | "caliber"
    | "registrationForm"
    | "registeredTo"
    | "acquisitionSource";
  /** As in the sheet, trimmed. */
  sheetValue: string;
  recordedValue: string;
}

export interface ImportResult {
  sessionId: string;
  /** Every table's rows. */
  importedCount: number;
  /** The accessory rows among `importedCount`. */
  importedAccessoryCount: number;
  /** The policy rows among `importedCount` (016 FR-013). */
  importedPolicyCount: number;
  /** 029 FR-012: the storage locations the import made. */
  importedStorageLocationCount: number;
  updatedCount: number;
  skippedCount: number;
  rowErrors: RowError[];
  conflicts: ImportConflict[];
  /** 002 FR-009: rows whose original marks match another active firearm's,
   * imported anyway (002 US4-6); and 006 FR-023: mounts that couldn't be
   * made. */
  warnings: RowError[];
  /** Rows imported or awaiting a decision, never failed ones. */
  derivedCalibers: DerivedCaliber[];
  /** Rows imported or awaiting a decision, never failed ones. */
  snappedValues: SnappedValue[];
  /** 018 FR-009, FR-011: each workbook sheet that is no table, in file order. */
  skippedSheets: SkippedSheet[];
}

/** A workbook's sheet the import skipped, and why (018 FR-011). */
export interface SkippedSheet {
  file: string;
  sheet: string;
  message: string;
}

export type ConflictAction = "skip" | "overwrite" | "duplicate";

export interface ConflictResolution {
  conflictId: string;
  action: ConflictAction;
  /** For an `overwrite` that disposes of the record: the records of its
   * `mounted` list to dispose of with it, with the row's type, recipient and
   * date and no price. The rest are kept (issue #56). */
  withMounted?: RecordRef[];
}

export interface ResolveImportConflictsInput {
  importSessionId: string;
  resolutions: ConflictResolution[];
  applyToRemaining?: ConflictAction;
}

export interface ResolveResult {
  resolvedCount: number;
  /** Conflicts the chosen action couldn't be applied to; still open. */
  unresolved: RowError[];
  /** As `ImportResult.warnings`, for rows saved by an `overwrite` or
   * `duplicate` resolution. */
  warnings: RowError[];
  /** 038 FR-010: earlier warnings that no longer hold, to drop. */
  replacedWarnings: RowError[];
}

// ── Importing records from another HoploDex database (032 data-model.md and
// 032 contracts/tauri-commands.md) ──────────────────────────────────────────

export type ImportKind = "firearm" | "accessory" | "policy";

/** One record of the other database, as `list_import_records` returns it.
 * `backupId` is a row number valid only for that source. */
export interface ImportRow {
  backupId: number;
  kind: ImportKind;
  label: string;
  serialNumber: string | null;
  photoCount: number;
  documentCount: number;
  /** `here`: matched to a record here; `blocked`: can't be imported at all. */
  status: "new" | "here" | "blocked";
  /** Set only for `blocked`. */
  blockedReason: string | null;
  /** For `here`: the record it matches, with "(disposed)" when it is. */
  matchedLabel: string | null;
  matchedBy: "identifier" | "serial" | "name" | null;
  /** Meaningful for `here` rows. */
  addAsNew: "allowed" | "forbidden";
  addAsNewReason: string | null;
  /** The policy a record is scheduled on in the source, with whether it is here
   * already and whether it has ended. */
  policyLabel: string | null;
  /** Accessories mounted on a firearm in the source. */
  items: ImportRow[];
}

export interface ImportList {
  /** Ignore the query. */
  counts: { firearms: number; accessories: number; policies: number };
  /** Rows matching the query and `hideHere`. */
  total: number;
  /** The first `limit`, by label. */
  rows: ImportRow[];
}

export interface ImportChoice {
  kind: ImportKind;
  backupId: number;
  /** `new` only for a `new` row; `replace` and `addAsNew` only for a `here` row. */
  how: "new" | "replace" | "addAsNew";
}

/** One policy a chosen record is scheduled on that matches none here and has
 * not ended (031's `InsuranceQuestion`, plus what the step shows). The
 * contract leaves the field names open: this is the page's assumption. */
export interface ImportPolicyQuestion {
  /** The policy's row in the source: what `answers.insurance` is keyed by. */
  policyBackupId: number;
  policyName: string;
  startDate: string;
  endDate: string;
  /** The chosen records it would cover. */
  records: string[];
  canCopyPolicy: boolean;
  /** Why "also copy" is unavailable. */
  reason: string | null;
}

export interface ImportRefusal {
  record: string;
  reason: string;
}

export interface ImportCheck {
  policyQuestions: ImportPolicyQuestion[];
  /** Labels of the records Replace existing would change. */
  replaces: string[];
  /** Items that will arrive unmounted, and why. */
  unmounted: string[];
  /** Any refusal means the batch is not applied. */
  refusals: ImportRefusal[];
  notes: string[];
}

export type ImportPolicyAnswer = "withoutPolicy" | "alsoCopyPolicy";

export interface ApplyImportInput {
  sourceId: number;
  choices: ImportChoice[];
  answers: { insurance: Record<number, ImportPolicyAnswer> };
  confirmed: boolean;
}

interface ImportCounts {
  firearms: number;
  accessories: number;
  policies: number;
}

/** `apply_import`'s answer (named apart from the spreadsheet import's
 * `ImportResult`). */
export interface DatabaseImportResult {
  created: ImportCounts;
  replaced: ImportCounts;
  photos: number;
  documents: number;
  mounts: number;
  notes: string[];
}
