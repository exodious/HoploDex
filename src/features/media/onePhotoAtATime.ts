import type { SessionScope } from "../session/sessionScope";

/** The screens that show a full photo. */
type Screen = "header" | "viewer" | "slideshow";

// By scope, so a request left over from a closed database holds up nothing.
const queues = new WeakMap<SessionScope, Partial<Record<Screen, Promise<unknown>>>>();

/** Runs `request` once the screen's request before it has settled, so that it
 * has one full photo on request at a time: turning a photo takes a while, and
 * one moved past is never asked for. Resolves to null, having asked nothing,
 * when `wanted` says by then that nobody wants it (issue #449). */
export function onePhotoAtATime<T>(
  scope: SessionScope,
  screen: Screen,
  wanted: () => boolean,
  request: () => Promise<T>,
): Promise<T | null> {
  const queue = queues.get(scope) ?? {};
  queues.set(scope, queue);
  const result = (queue[screen] ?? Promise.resolve()).then(() => (wanted() ? request() : null));
  // Only that it has settled: the photo itself is the caller's alone (003 FR-033).
  queue[screen] = result.then(
    () => undefined,
    () => undefined,
  );
  return result;
}
