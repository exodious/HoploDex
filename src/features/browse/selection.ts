// The list pages' row selection (023 FR-007, research.md §7): a set of record
// keys for one page, general so later bulk actions use it as Mark verified
// does. It lives in the page's state, so leaving the page clears it.

import { useCallback, useEffect, useMemo, useState } from "react";
import type { RecordRef } from "../mounts/types";

/** A record's key in a selection. */
export function selectionKey(record: RecordRef): string {
  return `${record.kind}:${record.id}`;
}

export interface Selection {
  selected: ReadonlySet<string>;
  isSelected: (record: RecordRef) => boolean;
  toggle: (record: RecordRef, on: boolean) => void;
  /** Every record the list holds, drawn or not (023 US3-6). */
  selectAll: () => void;
  clear: () => void;
}

/** `listed` is every record the list holds. A record it stops holding (a
 * search or filter change) leaves the selection (023 FR-007). */
export function useSelection(listed: readonly RecordRef[]): Selection {
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set());
  const listedKeys = useMemo(() => new Set(listed.map(selectionKey)), [listed]);

  useEffect(() => {
    setSelected((prev) => {
      const kept = [...prev].filter((key) => listedKeys.has(key));
      return kept.length === prev.size ? prev : new Set(kept);
    });
  }, [listedKeys]);

  const toggle = useCallback((record: RecordRef, on: boolean) => {
    setSelected((prev) => {
      const key = selectionKey(record);
      if (prev.has(key) === on) return prev;
      const next = new Set(prev);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });
  }, []);
  const selectAll = useCallback(() => setSelected(new Set(listedKeys)), [listedKeys]);
  const clear = useCallback(() => setSelected(new Set()), []);
  const isSelected = useCallback(
    (record: RecordRef) => selected.has(selectionKey(record)),
    [selected],
  );
  return { selected, isSelected, toggle, selectAll, clear };
}

/** The records a selection holds, in the list's order. */
export function selectedRecords(
  listed: readonly RecordRef[],
  selected: ReadonlySet<string>,
): RecordRef[] {
  return listed.filter((record) => selected.has(selectionKey(record)));
}
