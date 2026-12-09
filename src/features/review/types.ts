// Mirrors src-tauri/core/src/commands/review.rs and
// src-tauri/core/src/services/review_dates.rs (023 contracts/tauri-commands.md),
// camelCase over IPC.

import type { RecordRef } from "../mounts/types";

/** 023 FR-013: how old a value or a verification may get, in months. */
export interface ReviewPeriods {
  valueMonths: number;
  verificationMonths: number;
}

/** A record's verification date before Mark verified changed it. */
export interface VerifiedChange {
  record: RecordRef;
  previous: string | null;
}

export interface MarkVerifiedOutput {
  verifiedOn: string;
  changes: VerifiedChange[];
  /** The active records chosen, after removing repeats. */
  markedCount: number;
  /** Records marked because they are mounted below one chosen (023 FR-008). */
  mountedCount: number;
  /** Chosen records left out because they are disposed. */
  disposedLeftOut: number;
}
