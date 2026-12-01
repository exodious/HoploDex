import { SlideshowOrder } from "./order";
import type { PhotoRef } from "./order";

/** One slideshow, from the button that starts it until another starts or the
 * database closes. The shell keeps it, so going back from a record finds it
 * (030 research.md §7). */
export interface SlideshowSession {
  order: SlideshowOrder;
  /** The photos in the order they come up. It may end with one picked ahead,
   * so it can be loaded before it is due. */
  history: PhotoRef[];
  /** The position of the photo on screen. */
  at: number;
  /** The furthest position that has been on screen. */
  seen: number;
  /** The options the current round was begun with. */
  options: string;
  playing: boolean;
  caption: boolean;
}

export function newSlideshow(random: () => number = Math.random): SlideshowSession {
  return {
    order: new SlideshowOrder(random),
    history: [],
    at: 0,
    seen: 0,
    options: "",
    playing: true,
    caption: false,
  };
}

/** Brings the session up to date with the photos now included. Changed
 * `options` begin a new round (030 FR-007); otherwise the round goes on. The
 * photo on screen stays if it is still included, and another takes its place
 * if not (030 FR-021). */
export function include(session: SlideshowSession, photos: PhotoRef[], options: string): void {
  const ids = new Set(photos.map((photo) => photo.id));
  const kept = (list: PhotoRef[]) => list.filter((photo) => ids.has(photo.id));
  const { history, at, seen } = session;
  const current: PhotoRef | undefined = history[at];
  const newRound = session.options !== options;
  if (newRound) session.order.reset(photos, history.slice(0, at + 1));
  else session.order.update(photos, history.slice(0, seen + 1), history.slice(seen + 1));
  session.options = options;
  const behind = kept(history.slice(0, at));
  const shownAhead = newRound ? [] : kept(history.slice(at + 1, seen + 1));
  const onScreen = current && ids.has(current.id) ? current : session.order.next();
  session.history = onScreen ? [...behind, onScreen, ...shownAhead] : [];
  session.at = onScreen ? behind.length : 0;
  session.seen = Math.max(0, session.history.length - 1);
}

/** Picks the next photo before it is due. One photo alone has no next. */
export function pickAhead(session: SlideshowSession, photoCount: number): void {
  if (photoCount < 2 || session.history.length > session.at + 1) return;
  const photo = session.order.next();
  if (photo) session.history.push(photo);
}

/** Moves one photo back (-1) or forward (1), if there is one (030 FR-012). */
export function move(session: SlideshowSession, by: -1 | 1, photoCount: number): void {
  if (by === 1) pickAhead(session, photoCount);
  const to = session.at + by;
  if (to < 0 || to >= session.history.length) return;
  session.at = to;
  session.seen = Math.max(session.seen, to);
  pickAhead(session, photoCount);
}
