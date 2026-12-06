import { invoke } from "../../services/tauriClient";
import { type KeyChord, type Platform, platformFrom } from "./browserControls";

/**
 * The in-app zoom's keys (033 FR-002, research.md §4): Ctrl (⌘ on macOS) with
 * + or = zooms in, with - zooms out, with 0 returns to 100%. Rust holds the
 * steps and the zoom; the page only says which way (033 FR-004). On macOS the
 * View menu's items do the same in Rust (`app_menu.rs`).
 */

export type ZoomStep = "in" | "out" | "reset";

const STEPS: Record<string, ZoomStep> = { "+": "in", "=": "in", "-": "out", "0": "reset" };

/** The step `event`'s chord asks for on `platform`, if it is a zoom key.
 * Shift is ignored, so Ctrl Shift = and the keypad's keys count; Alt, and on
 * macOS ⌃, make it another chord. */
export function zoomStepFor(platform: Platform, event: KeyChord): ZoomStep | undefined {
  const mac = platform === "macos";
  const mod = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!mod || event.altKey) return undefined;
  return STEPS[event.key];
}

/** How much wheel movement (CSS px) asks for one step. A notch of a wheel is
 * 100 px at 100% in Chromium on Windows and 53 or so in WebKitGTK, and the
 * zoom makes it fewer CSS px (26 at 200% in WebKitGTK); a trackpad's scroll is
 * many small events, one step for each 20 px of it. */
const WHEEL_STEP_PX = 20;
/** A pause this long (ms) starts the count again. */
const WHEEL_PAUSE_MS = 250;

/** The wheel's zoom (033 FR-012, research.md §8): the modifier held while the
 * wheel turns, which is the zoom keys' (Ctrl, or ⌘ on macOS, where browsers
 * keep Ctrl + wheel for the system's own zoom). A wheel up zooms in and down
 * zooms out, through the same steps and range as the keys, which Rust holds.
 * On Windows, WebView2 (Chromium) sends a touchpad's pinch to the page as a
 * wheel with `ctrlKey` and no key held, so there the key must really be down
 * (seen as a keydown): that wheel is the pinch's (033 FR-011) and is left
 * alone. WebKit's pinches don't come as wheels. */
export function installZoomWheel(
  target: Window = window,
  userAgent: string = navigator.userAgent,
): () => void {
  const platform = platformFrom(userAgent);
  const modifier = platform === "macos" ? "Meta" : "Control";
  const needsKey = platform === "windows";
  let held = false;
  let carried = 0;
  let last = 0;
  const onKey = (event: KeyboardEvent) => {
    if (event.key === modifier) held = event.type === "keydown";
  };
  const onBlur = () => (held = false);
  const onWheel = (event: WheelEvent) => {
    // The chord's shape is the keys' (`zoomStepFor`), on the wheel.
    if ((needsKey && !held) || event.deltaY === 0) return;
    const { ctrlKey, metaKey, altKey, shiftKey } = event;
    if (zoomStepFor(platform, { key: "0", ctrlKey, metaKey, altKey, shiftKey }) === undefined) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    // Lines and pages, which some wheels report, are worth more than pixels.
    const px = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 400 : 1);
    carried =
      event.timeStamp - last > WHEEL_PAUSE_MS || Math.sign(px) !== Math.sign(carried)
        ? px
        : carried + px;
    last = event.timeStamp;
    if (Math.abs(carried) < WHEEL_STEP_PX) return;
    const step: ZoomStep = carried < 0 ? "in" : "out";
    carried = 0;
    // A failed step leaves the page as it was.
    invoke("zoom", { step }).catch(() => {});
  };
  target.addEventListener("keydown", onKey, true);
  target.addEventListener("keyup", onKey, true);
  target.addEventListener("blur", onBlur);
  target.addEventListener("wheel", onWheel, { capture: true, passive: false });
  return () => {
    target.removeEventListener("keydown", onKey, true);
    target.removeEventListener("keyup", onKey, true);
    target.removeEventListener("blur", onBlur);
    target.removeEventListener("wheel", onWheel, true);
  };
}

/** Installs the listener on `target`, in every build: the zoom is a feature,
 * not one of the browser controls only production builds take out. Returns a
 * function that removes it. */
export function installZoomKeys(
  target: Window = window,
  userAgent: string = navigator.userAgent,
): () => void {
  const platform = platformFrom(userAgent);
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.isComposing) return;
    const step = zoomStepFor(platform, event);
    if (!step) return;
    event.preventDefault();
    event.stopPropagation();
    // A failed step leaves the page as it was.
    invoke("zoom", { step }).catch(() => {});
  };
  target.addEventListener("keydown", onKeyDown, true);
  return () => target.removeEventListener("keydown", onKeyDown, true);
}
