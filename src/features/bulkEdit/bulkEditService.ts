// Typed wrappers over `invoke` for the bulk edit (035 contracts/tauri-commands.md).

import type { SessionScope } from "../session/sessionScope";
import type { BulkChange, BulkEditCounts, BulkEditInput, BulkEditOutput } from "./types";

/** 035 FR-008: what the edit would do, written nowhere. */
export function previewBulkEdit(
  scope: SessionScope,
  input: BulkEditInput,
): Promise<BulkEditCounts> {
  return scope.invoke<BulkEditCounts>("preview_bulk_edit", { input });
}

/** 035 FR-009: the edit, all or none of it. */
export function applyBulkEdit(scope: SessionScope, input: BulkEditInput): Promise<BulkEditOutput> {
  return scope.invoke<BulkEditOutput>("apply_bulk_edit", { input });
}

/** 035 FR-010's Undo: the previous values `applyBulkEdit` returned. */
export function restoreBulkEdit(
  scope: SessionScope,
  changes: BulkChange[],
): Promise<{ restoredCount: number }> {
  return scope.invoke<{ restoredCount: number }>("restore_bulk_edit", { input: { changes } });
}
