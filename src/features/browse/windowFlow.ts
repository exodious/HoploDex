/*
 * The geometry of a windowed list (issue #109): where each row (or row of tiles)
 * starts, which of them are near the viewport, and which stretches of a group
 * are left to a blank spacer. Pure, so it is tested without a layout engine;
 * `useRowWindow.ts` feeds it measured heights and reads the answers back.
 *
 * A *slot* is the unit the list is windowed by: a row of a table, or a row of
 * tiles. Slots are numbered across all groups, in order.
 */

export interface FlowInput {
  /** How many slots each group has. */
  slots: readonly number[];
  /** A slot's height in px, measured or estimated. For tiles it includes the
   * grid's row gap, so a run of slots adds up to the space they take. */
  heightOf: (group: number, slot: number) => number;
  /** What each group adds besides its slots: a title row, or a heading and the
   * margin before it. One value per group; a missing one counts as 0. */
  chrome: readonly number[];
  /** What comes before the first group: a table's heading row. */
  origin: number;
}

export interface Flow {
  /** Where each slot starts, in px from the top of the list, indexed by its
   * number across all groups. One longer than the slot count: the last entry
   * is the end of the list. */
  tops: Float64Array;
  /** The number of the first slot of each group. */
  starts: number[];
  /** Where each group's last slot ends. */
  ends: number[];
  /** The number of slots in all. */
  total: number;
}

export function buildFlow({ slots, heightOf, chrome, origin }: FlowInput): Flow {
  const total = slots.reduce((n, count) => n + count, 0);
  const tops = new Float64Array(total + 1);
  const starts: number[] = [];
  const ends: number[] = [];
  let y = origin;
  let index = 0;
  slots.forEach((count, group) => {
    y += chrome[group] ?? 0;
    starts.push(index);
    for (let slot = 0; slot < count; slot += 1) {
      tops[index] = y;
      index += 1;
      y += heightOf(group, slot);
    }
    ends.push(y);
  });
  tops[total] = y;
  return { tops, starts, ends, total };
}

/** The number of the first slot that ends below `y`, or the slot count when
 * `y` is past the end. */
export function slotAt(flow: Flow, y: number): number {
  let lo = 0;
  let hi = flow.total;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    // Slot `mid` ends where the next one starts (a group's chrome between two
    // groups is counted with the slot above it, which only widens the window).
    if (flow.tops[mid + 1] <= y) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** The slot that what is in view at `y` follows: the one `y` falls in, or,
 * when `y` is in a group's title, the group's first slot below it, since the
 * slot above is out of view and a change in its height moves nothing in view.
 * The last slot when `y` is past the end. */
export function slotUnder(flow: Flow, y: number): number {
  const slot = Math.min(slotAt(flow, y), flow.total - 1);
  return slot + 1 < flow.total && y >= flow.ends[groupOf(flow, slot)] ? slot + 1 : slot;
}

/** The group slot `slot` is in. */
export function groupOf(flow: Flow, slot: number): number {
  let group = flow.starts.length - 1;
  while (flow.starts[group] > slot) group -= 1;
  return group;
}

export interface SlotWindow {
  /** The first slot to mount. */
  first: number;
  /** One past the last slot to mount. */
  last: number;
}

/** The slots that meet the band from `y0` to `y1` (px from the top of the
 * list), rounded out to multiples of `step` so that scrolling a little
 * doesn't render the list again. */
export function windowFor(flow: Flow, y0: number, y1: number, step: number): SlotWindow {
  if (flow.total === 0) return { first: 0, last: 0 };
  const first = Math.floor(slotAt(flow, y0) / step) * step;
  const last = Math.min(flow.total, Math.ceil((slotAt(flow, y1) + 1) / step) * step);
  const clamped = Math.min(first, flow.total - 1);
  return { first: clamped, last: Math.max(last, clamped + 1) };
}

/** A stretch of one group's slots, to be drawn or left to a spacer. */
export interface Segment {
  from: number;
  /** One past the last slot of the stretch. */
  to: number;
  mounted: boolean;
}

/** A half-open range of a group's slots. */
export type Range = readonly [from: number, to: number];

/** The slot that holds the keyboard focus, and how many of its neighbours stay
 * drawn with it, so Tab and Shift+Tab have somewhere to go. */
export interface Pin {
  group: number;
  slot: number;
}

export const PIN_REACH = 3;

/** The parts of group `group`'s slots that are to be drawn: where the window
 * falls in it, and the pinned slot with its neighbours. */
export function rangesIn(flow: Flow, group: number, window: SlotWindow, pin: Pin | null): Range[] {
  const start = flow.starts[group];
  const out: Range[] = [[window.first - start, window.last - start]];
  if (pin?.group === group) out.push([pin.slot - PIN_REACH, pin.slot + PIN_REACH + 1]);
  return out;
}

/** A group's `count` slots as stretches in order: those inside `ranges` (clipped
 * to the group, in any order, overlapping or not) to draw, and the blank ones
 * between. */
export function segmentsOf(count: number, ranges: readonly Range[]): Segment[] {
  const drawn = ranges
    .map(([from, to]): [number, number] => [Math.max(0, from), Math.min(count, to)])
    .filter(([from, to]) => from < to)
    .sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const run of drawn) {
    const last = merged[merged.length - 1];
    if (last && run[0] <= last[1]) last[1] = Math.max(last[1], run[1]);
    else merged.push(run);
  }
  const out: Segment[] = [];
  let at = 0;
  for (const [a, b] of merged) {
    if (a > at) out.push({ from: at, to: a, mounted: false });
    out.push({ from: a, to: b, mounted: true });
    at = b;
  }
  if (at < count) out.push({ from: at, to: count, mounted: false });
  return out;
}

/** The height of a group's slots `from` to `to` (exclusive), as the model has
 * it. */
export function spanHeight(flow: Flow, group: number, from: number, to: number): number {
  const start = flow.starts[group];
  const count = (group + 1 < flow.starts.length ? flow.starts[group + 1] : flow.total) - start;
  const bottom = to >= count ? flow.ends[group] : flow.tops[start + to];
  return bottom - flow.tops[start + from];
}
