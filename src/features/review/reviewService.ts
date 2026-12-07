// Typed wrappers over `invoke` for Still current, Mark verified and its Undo
// (023 contracts/tauri-commands.md).

import type { RecordRef } from "../mounts/types";
import type { SessionScope } from "../session/sessionScope";
import type { MarkVerifiedOutput, VerifiedChange } from "./types";

/** 023 FR-003: the record's value date becomes today. */
export function confirmValue(
  scope: SessionScope,
  record: RecordRef,
): Promise<{ valueUpdatedOn: string }> {
  return scope.invoke<{ valueUpdatedOn: string }>("confirm_value", { input: { record } });
}

/** 023 FR-006 to FR-008: today for each active record and what is mounted on it. */
export function markVerified(
  scope: SessionScope,
  records: RecordRef[],
): Promise<MarkVerifiedOutput> {
  return scope.invoke<MarkVerifiedOutput>("mark_verified", { input: { records } });
}

/** 023 FR-007's Undo: the dates `markVerified` returned. */
export function restoreVerified(
  scope: SessionScope,
  changes: VerifiedChange[],
): Promise<{ restoredCount: number }> {
  return scope.invoke<{ restoredCount: number }>("restore_verified", { input: { changes } });
}

/** 036 FR-013: Still current's revert, the value date it replaced (or none). */
export function restoreValueDate(
  scope: SessionScope,
  record: RecordRef,
  previous: string | null,
): Promise<{ valueUpdatedOn: string | null }> {
  return scope.invoke<{ valueUpdatedOn: string | null }>("restore_value_date", {
    input: { record, previous },
  });
}
