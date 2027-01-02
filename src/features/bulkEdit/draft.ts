// What a lock keeps of a bulk edit (#496), beside the field values the dialog
// holds: the records it was chosen for, by id.

import type { SessionScope } from "../session/sessionScope";
import { resumedValues } from "../session/usePendingDraft";
import type { DraftTarget } from "../session/usePendingDraft";
import type { RecordRef } from "../mounts/types";

/** The version of the bulk edit's kept drafts (003 research.md §16). Raise it
 * when its values change shape, so older drafts are only discarded. */
export const FORM_VERSION = 1;

export const BULK_EDIT_DRAFT: DraftTarget = {
  formVersion: FORM_VERSION,
  kind: "bulkEdit",
  mode: "edit",
  targetId: null,
};

/** The records of `scope`'s resumed bulk edit, if that is what is resumed. The
 * ids come from the database, so anything but a number is left out. */
export function resumedRecords(scope: SessionScope): RecordRef[] | null {
  if (scope.resumed?.draft.kind !== "bulkEdit") return null;
  const kept = resumedValues(scope, BULK_EDIT_DRAFT, {
    firearmIds: [] as unknown[],
    accessoryIds: [] as unknown[],
  });
  const refs = (kind: RecordRef["kind"], ids: unknown[]): RecordRef[] =>
    Array.isArray(ids)
      ? ids.filter((id): id is number => typeof id === "number").map((id) => ({ kind, id }))
      : [];
  return [...refs("firearm", kept.firearmIds), ...refs("accessory", kept.accessoryIds)];
}
