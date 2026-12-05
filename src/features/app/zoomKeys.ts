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
