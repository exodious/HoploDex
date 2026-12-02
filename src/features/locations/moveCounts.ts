import type { RecordRef } from "../mounts/types";

/** What the store knows of a record, for working out what a move would do. */
export interface MoveSubject {
  disposed: boolean;
  /** What it is mounted on directly. */
  host: RecordRef | null;
}

export interface MoveCounts {
  /** Chosen records that would move. */
  moving: number;
  /** Chosen records left out because they are disposed. */
  disposedLeftOut: number;
  /** Chosen records left out because they are mounted on something not moving. */
  mountedLeftOut: number;
}

const key = (record: RecordRef) => `${record.kind}:${record.id}`;

/** 029 FR-005, as `move_to_storage_location` does it: a disposed record is left
 * out, a record that isn't mounted moves, and a mounted one moves only when
 * something above it on its mount chain moves. */
export function countMove(
  chosen: readonly RecordRef[],
  subject: (record: RecordRef) => MoveSubject | undefined,
): MoveCounts {
  const counts: MoveCounts = { moving: 0, disposedLeftOut: 0, mountedLeftOut: 0 };
  const picked = new Set(chosen.map(key));
  for (const record of chosen) {
    const own = subject(record);
    if (own?.disposed) {
      counts.disposedLeftOut += 1;
      continue;
    }
    // Up the chain to the record that is mounted on nothing; the chain is
    // bounded by the mount depth limit, and `seen` guards a loop.
    let top = record;
    const seen = new Set([key(record)]);
    for (let host = own?.host; host; host = subject(top)?.host) {
      if (seen.has(key(host))) break;
      seen.add(key(host));
      top = host;
    }
    if (top === record || picked.has(key(top))) counts.moving += 1;
    else counts.mountedLeftOut += 1;
  }
  return counts;
}
