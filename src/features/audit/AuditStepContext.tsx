// What the record page under an audit bar tells the run (036 research.md §3):
// its own Mark verified and its revert count in the run as the bar's do. Only
// `AuditPage` provides it, so a page opened any other way never touches a run
// (036 spec.md Edge Cases).

import { createContext, useContext } from "react";
import type { RecordRef } from "../mounts/types";
import type { VerifiedChange } from "../review/types";

export interface AuditStep {
  /** How many times the bar's Undo has put dates back, which ends the page's revert. */
  undos: number;
  noteMarked: (record: RecordRef, changes: VerifiedChange[], verifiedOn: string) => void;
  noteUndone: (record: RecordRef, changes: VerifiedChange[]) => void;
}

export const AuditStepContext = createContext<AuditStep | null>(null);

/** The audit step the page is shown as, or null on any other page. */
export function useAuditStep(): AuditStep | null {
  return useContext(AuditStepContext);
}
