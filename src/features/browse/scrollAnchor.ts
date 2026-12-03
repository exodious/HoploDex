/*
 * Where a windowed list was scrolled to, by the row that was at the top of the
 * view (issue #109), kept in memory for the session by `AppShell` beside the
 * scroll position. The page is only as tall as the heights known so far say, so
 * after the list is mounted again a pixel position can land rows away from where
 * it was; the row's key and its offset from the top of the view say where to go.
 * Nothing is written to disk.
 */

/** The row (or the first tile of a row of tiles) at the top of the view. */
export interface ScrollAnchor {
  key: string | number;
  /** Px from the top of the view to the top of that row; negative when it is
   * partly above. */
  offset: number;
}

interface AnchorSource {
  capture: () => ScrollAnchor | null;
  /** Whether the row is in the list; if so, the list scrolls to it once its
   * heights have settled. */
  restore: (anchor: ScrollAnchor) => boolean;
}

let source: AnchorSource | null = null;

/** An anchor asked for before the list is on screen (it is still loading), and
 * where to go if the list turns out not to have the row. */
let pending: { anchor: ScrollAnchor; fallback: () => void } | null = null;
let stopWatching = () => {};

const TAKE_OVER = ["wheel", "keydown", "pointerdown", "touchstart"] as const;

/** Drops an anchor still waiting for its list: the page is going elsewhere, or
 * the person has taken over the scrolling. */
export function clearPendingAnchor() {
  pending = null;
  stopWatching();
  stopWatching = () => {};
}

/** The windowed list on screen offers itself here; returns how it withdraws. A
 * list that mounts while an anchor waits is scrolled to it at once. */
export function registerAnchorSource(next: AnchorSource): () => void {
  source = next;
  const waiting = pending;
  clearPendingAnchor();
  if (waiting && !next.restore(waiting.anchor)) waiting.fallback();
  return () => {
    if (source === next) source = null;
  };
}

/** The anchor of the list on screen, or null when there is none (no list, or at
 * its top). */
export function captureAnchor(): ScrollAnchor | null {
  return source?.capture() ?? null;
}

/** Scrolls the list to `anchor`: the one on screen, or the one that mounts next
 * until the person scrolls or the page changes. False when the list on screen
 * has no such row, and the caller keeps to the pixel position; `fallback` is
 * that for a list that mounts later. */
export function restoreAnchor(anchor: ScrollAnchor, fallback: () => void = () => {}): boolean {
  clearPendingAnchor();
  if (source) return source.restore(anchor);
  pending = { anchor, fallback };
  for (const type of TAKE_OVER) window.addEventListener(type, clearPendingAnchor);
  stopWatching = () => {
    for (const type of TAKE_OVER) window.removeEventListener(type, clearPendingAnchor);
  };
  return true;
}
