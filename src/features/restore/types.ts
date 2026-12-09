/** Mirrors src-tauri/core/src/models/restore.rs (specs/031-restore-records/contracts/tauri-commands.md). */

export type RestoreKind = "firearm" | "accessory" | "policy";

/** A record or policy a restore is for: by its id now, or, for one that is only
 * in the backup, by its id in that backup. Exactly one is given. */
export type RestoreTarget =
  { kind: RestoreKind; recordId: number } | { kind: RestoreKind; backupId: number };

export interface RestoreSourceInfo {
  sourceId: number;
  /** `backup`: a backup of the open database (031); `other`: any other
   * HoploDex database (032). */
  origin: "backup" | "other";
  /** The file name without its extension. */
  name: string;
  /** `YYYY-MM-DDTHH:MM:SS`, when known. */
  madeAt: string | null;
  sizeBytes: number;
  /** Read through a temporary upgraded copy. */
  upgraded: boolean;
  /** The backup used least recently, closed to make room for this one (five
   * are open at most): its source id means nothing from now on. */
  closedSourceIds: number[];
}

export interface RestoreSourceProgress {
  phase: "copying" | "checking" | "upgrading";
  processed: number;
  total: number;
}

export interface Difference {
  key: string;
  section:
    | "field"
    | "photo"
    | "document"
    | "mainPhoto"
    | "mount"
    | "coverage"
    | "mountedItem"
    | "policyRecord";
  label: string;
  now: string;
  backup: string;
  chosenAtFirst: boolean;
  backupId: number | null;
  sizeBytes: number | null;
}

export interface Line {
  label: string;
  value: string;
}

export interface InsuranceQuestion {
  policyName: string;
  canRestorePolicy: boolean;
  reason: string | null;
}

export interface RestoreComparison {
  kind: RestoreKind;
  mode: "changed" | "deleted";
  heldInBackup: boolean;
  label: string;
  differences: Difference[];
  staying: Line[];
  insuranceQuestion: InsuranceQuestion | null;
  notes: string[];
  fields: Line[];
  nicknameTaken: boolean;
  refusal: string | null;
}

export type InsuranceAnswer = "withoutPolicy" | "alsoRestorePolicy";

export interface RestoreAnswers {
  insurance?: InsuranceAnswer;
  nickname?: string;
}

export interface RestoreResult {
  recordId: number;
  kind: RestoreKind;
  restored: Record<string, number>;
}

export interface DeletedItem {
  backupId: number;
  label: string;
  photoCount: number;
  documentCount: number;
}

export interface DeletedPolicy {
  backupId: number;
  label: string;
  startDate: string;
  endDate: string;
}

export interface DeletedList {
  firearms: DeletedItem[];
  accessories: DeletedItem[];
  policies: DeletedPolicy[];
}
