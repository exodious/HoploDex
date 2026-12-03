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

/** The windowed list on screen offers itself here; returns how it withdraws. */
export function registerAnchorSource(next: AnchorSource): () => void {
  source = next;
  return () => {
    if (source === next) source = null;
  };
}

/** The anchor of the list on screen, or null when there is none (no list, or at
 * its top). */
export function captureAnchor(): ScrollAnchor | null {
  return source?.capture() ?? null;
}

/** Scrolls the list on screen to `anchor`; false when there is no such list or
 * row, and the caller keeps to the pixel position. */
export function restoreAnchor(anchor: ScrollAnchor): boolean {
  return source?.restore(anchor) ?? false;
}
