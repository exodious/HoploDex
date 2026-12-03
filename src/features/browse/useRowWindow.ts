import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { FocusEvent, RefObject } from "react";
import { registerAnchorSource } from "./scrollAnchor";
import type { ScrollAnchor } from "./scrollAnchor";
import { buildFlow, slotAt, windowFor } from "./windowFlow";
import type { Flow, Pin, SlotWindow } from "./windowFlow";

/** What a list reports about itself after each commit: where its groups start
 * and how tall the slots it has mounted are. Positions are from the top of the
 * list's container. */
export interface Measured {
  /** What comes before the first group's own space (a table's heading). */
  origin: number;
  /** What each group adds besides its slots: its title or heading. */
  chrome: number[];
  /** The height of each mounted slot: group, slot, px. */
  slots: [group: number, slot: number, height: number][];
}

export interface RowWindowOptions {
  /** The element the list is drawn in: its top is where the flow starts. */
  containerRef: RefObject<HTMLElement | null>;
  /** The groups the list is drawn from. Keep it the same between renders unless
   * the rows change, since each new one builds the flow again. */
  groups: unknown;
  /** How many slots (rows, or rows of tiles) each group has. */
  counts: number[];
  /** What names a slot in the cache of measured heights. */
  keyOf: (group: number, slot: number) => string | number;
  /** Where the slot named by `keyOf` is now, or null when no slot has the key. */
  locate: (key: string | number) => [group: number, slot: number] | null;
  /** Reads the geometry of what is mounted. Called after every commit. */
  measure: () => Measured;
  /** A slot's height before any has been measured. */
  estimate: number;
  /** How many slots the window moves by (it is rounded out to whole steps, so a
   * short scroll draws nothing new). */
  step: number;
  /** Changes when every cached height is stale, as a different column count. */
  resetKey: string | number;
}

/** Slots are windowed to this many viewports above and below the one in view. */
const OVERSCAN = 1;

/** The slots of a long list to draw, and the flow that places them (issue
 * #109). Only the slots near the viewport are mounted; spacers stand for the
 * rest, so the list is as tall as it would be drawn whole, its sticky titles
 * keep working and a scroll position means the same thing throughout.
 *
 * Heights are measured from what is mounted and cached by slot, so a slot that
 * has been seen keeps its height after it is unmounted; the rest take the mean of
 * those measured. When a measurement moves what lies above the viewport, the
 * scroll position moves by as much, so what the person is reading stays put. */
export function useRowWindow(options: RowWindowOptions): { flow: Flow; win: SlotWindow } {
  const { containerRef, groups, counts, step, estimate, resetKey } = options;
  const latest = useRef(options);
  const heights = useRef(new Map<string | number, number>());
  const sum = useRef(0);
  const layout = useRef({ origin: 0, chrome: [] as number[], fallback: estimate });
  const width = useRef<number | null>(null);
  const staleKey = useRef(resetKey);
  const resetPending = useRef(false);
  const flowRef = useRef<Flow | null>(null);
  const pending = useRef<ScrollAnchor | null>(null);
  const target = useRef<number | null>(null);
  const shown = useRef(groups);
  const shownCounts = useRef(counts.join(","));
  const viewed = useRef(0);
  const [version, setVersion] = useState(0);
  const [win, setWin] = useState<SlotWindow>({ first: 0, last: step * 2 });

  const countsKey = counts.join(",");
  const flow = useMemo(
    () => buildFlowFrom(options, heights.current, layout.current),
    // `version` stands for the heights and layout in the refs, which changed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [groups, countsKey, version],
  );

  // Moves the window to where the page is scrolled to.
  const place = useCallback(() => {
    const el = containerRef.current;
    const current = flowRef.current;
    if (!el || !current) return;
    const top = -el.getBoundingClientRect().top;
    viewed.current = top;
    const view = window.innerHeight;
    const next = windowFor(
      current,
      top - view * OVERSCAN,
      top + view * (1 + OVERSCAN),
      latest.current.step,
    );
    setWin((was) => (was.first === next.first && was.last === next.last ? was : next));
  }, [containerRef]);

  // Rows added, removed or moved above the view would move what is in it, as
  // would a slot standing for other rows (tiles in fewer columns), so when the
  // rows or slots change the slot at the top of the view goes back to its place.
  // Where the view was is read from before the commit: a page that got shorter
  // has already moved it.
  useLayoutEffect(() => {
    const was = flowRef.current;
    if ((shown.current !== groups || shownCounts.current !== countsKey) && was) {
      pending.current ??= anchorIn(viewed.current, was, latest.current.keyOf);
    }
    shown.current = groups;
    shownCounts.current = countsKey;
    latest.current = options;
    flowRef.current = flow;
    place();
  });

  // Lets `AppShell` keep where the list is scrolled to by its row, and go back to
  // that row once the list is mounted again and its heights have settled.
  useLayoutEffect(
    () =>
      registerAnchorSource({
        capture: () => {
          const el = containerRef.current;
          const current = flowRef.current;
          return el && current
            ? anchorIn(-el.getBoundingClientRect().top, current, latest.current.keyOf)
            : null;
        },
        restore: (anchor) => {
          if (!latest.current.locate(anchor.key)) return false;
          pending.current = anchor;
          setVersion((v) => v + 1);
          return true;
        },
      }),
    [containerRef],
  );

  // Reads what the commit drew. A change builds the flow again, and the scroll
  // position follows the slot at the top of the view. It runs after every commit
  // and sets state only when something measured differs, so it settles.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useLayoutEffect(() => {
    const el = containerRef.current;
    const old = flowRef.current;
    if (!el || !old) return;
    // The page is as tall as the flow only once it is drawn, so a scroll that
    // follows a change waits for the commit that draws it, and goes to a position
    // rather than by a distance, which a page that got shorter has already moved.
    if (target.current !== null) {
      const to = target.current;
      target.current = null;
      window.scrollTo(0, to);
      place();
    }
    const { measure, keyOf, estimate: initial } = latest.current;
    const stale = resetPending.current || staleKey.current !== resetKey;
    if (stale) {
      heights.current.clear();
      sum.current = 0;
      layout.current.fallback = initial;
      resetPending.current = false;
      staleKey.current = resetKey;
    }
    const measured = measure();
    const store = heights.current;
    let changed = stale;
    for (const [group, slot, height] of measured.slots) {
      // A slot with no height isn't laid out (its page is hidden), so says nothing.
      if (height <= 0) continue;
      const key = keyOf(group, slot);
      const was = store.get(key);
      if (was !== undefined && Math.abs(was - height) <= 0.5) continue;
      store.set(key, height);
      sum.current += height - (was ?? 0);
      changed = true;
    }
    const mean = store.size > 0 ? sum.current / store.size : initial;
    if (Math.abs(mean - layout.current.fallback) > 1) {
      layout.current.fallback = mean;
      changed = true;
    }
    const { origin, chrome } = layout.current;
    if (
      Math.abs(measured.origin - origin) > 0.5 ||
      measured.chrome.length !== chrome.length ||
      measured.chrome.some((h, i) => Math.abs(h - chrome[i]) > 0.5)
    ) {
      layout.current.origin = measured.origin;
      layout.current.chrome = measured.chrome;
      changed = true;
    }
    if (!changed) {
      const wanted = pending.current;
      pending.current = null;
      const at = wanted && latest.current.locate(wanted.key);
      if (wanted && at) {
        const top = el.getBoundingClientRect().top + window.scrollY;
        window.scrollTo(0, top + old.tops[old.starts[at[0]] + at[1]] - wanted.offset);
        place();
      }
      return;
    }
    const viewTop = -el.getBoundingClientRect().top;
    if (viewTop > 0 && old.total > 0) {
      const anchor = Math.min(slotAt(old, viewTop), old.total - 1);
      const next = buildFlowFrom(latest.current, store, layout.current);
      const moved = next.tops[anchor] - old.tops[anchor];
      if (Math.abs(moved) > 0.5) target.current = window.scrollY + moved;
    }
    setVersion((v) => v + 1);
  });

  useEffect(() => {
    let frame = 0;
    const schedule = () => {
      if (!frame) {
        frame = requestAnimationFrame(() => {
          frame = 0;
          place();
        });
      }
    };
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [place]);

  // A different width wraps text differently, so every height measured is stale.
  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      const next = entry.contentRect.width;
      if (width.current !== null && Math.abs(next - width.current) > 1) {
        resetPending.current = true;
        setVersion((v) => v + 1);
      }
      width.current = next;
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [containerRef]);

  return { flow, win };
}

/** The slot at the top of the view in `flow`, by its key and its offset from the
 * top of the view (`viewTop` px below the top of the list), or null when the view
 * is at the top of the list. */
function anchorIn(
  viewTop: number,
  flow: Flow,
  keyOf: RowWindowOptions["keyOf"],
): ScrollAnchor | null {
  if (flow.total === 0 || viewTop <= 0) return null;
  const slot = Math.min(slotAt(flow, viewTop), flow.total - 1);
  let group = flow.starts.length - 1;
  while (flow.starts[group] > slot) group -= 1;
  return { key: keyOf(group, slot - flow.starts[group]), offset: flow.tops[slot] - viewTop };
}

function buildFlowFrom(
  options: RowWindowOptions,
  heights: Map<string | number, number>,
  layout: { origin: number; chrome: number[]; fallback: number },
): Flow {
  return buildFlow({
    slots: options.counts,
    heightOf: (group, slot) => heights.get(options.keyOf(group, slot)) ?? layout.fallback,
    chrome: layout.chrome,
    origin: layout.origin,
  });
}

/** The group and the slot element a focused element is in, from the `data-slot`
 * of the slot and the `data-group` of the group around it, or null for anything
 * else. */
function slotOf(target: EventTarget | null): [group: number, slot: HTMLElement] | null {
  if (!(target instanceof Element)) return null;
  const slot = target.closest<HTMLElement>("[data-slot]");
  const group = slot?.closest<HTMLElement>("[data-group]");
  if (!slot || !group) return null;
  return [Number(group.dataset.group), slot];
}

/** The slot that holds the keyboard focus, to keep it drawn when the window
 * scrolls past it (an unmounted element loses the focus), and the handlers
 * that follow the focus: put them on the element around the list. The focus is
 * followed by the key of the row or tile it is in (`keyAt`), and `locate` finds
 * that key's slot on each render, so the pin moves with it when the rows or the
 * columns change. */
export function useFocusPin(
  keyAt: (group: number, slot: HTMLElement) => string | number,
  locate: RowWindowOptions["locate"],
): [Pin | null, { onFocus: (e: FocusEvent) => void; onBlur: (e: FocusEvent) => void }] {
  const [key, setKey] = useState<string | number | null>(null);
  const latestKeyAt = useRef(keyAt);
  useLayoutEffect(() => {
    latestKeyAt.current = keyAt;
  });
  const handlers = useMemo(
    () => ({
      onFocus: (e: FocusEvent) => {
        const at = slotOf(e.target);
        setKey(at ? latestKeyAt.current(...at) : null);
      },
      onBlur: (e: FocusEvent) => {
        // The window lost the focus, not the element: keep the pin for its return.
        if (document.activeElement === e.target) return;
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setKey(null);
      },
    }),
    [],
  );
  const at = key === null ? null : locate(key);
  return [at && { group: at[0], slot: at[1] }, handlers];
}
