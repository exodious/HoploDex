import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { KeyChord } from "./browserControls";

const backend = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("../../services/tauriClient", () => ({ invoke: backend.invoke }));

import { installZoomKeys, zoomStepFor } from "./zoomKeys";

const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15";

function chord(key: string, mods: Partial<Omit<KeyChord, "key">> = {}): KeyChord {
  return { key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods };
}

describe("033 US1 - Make Everything in the App Larger: the zoom keys", () => {
  // 033 US1-1 to US1-4, FR-002.
  it("takes Ctrl with +, =, - and 0 on Windows and Linux, Shift or not", () => {
    for (const platform of ["windows", "linux"] as const) {
      expect(zoomStepFor(platform, chord("=", { ctrlKey: true }))).toBe("in");
      expect(zoomStepFor(platform, chord("+", { ctrlKey: true, shiftKey: true }))).toBe("in");
      expect(zoomStepFor(platform, chord("+", { ctrlKey: true }))).toBe("in");
      expect(zoomStepFor(platform, chord("-", { ctrlKey: true }))).toBe("out");
      expect(zoomStepFor(platform, chord("0", { ctrlKey: true }))).toBe("reset");
    }
  });

  it("takes ⌘ and not Ctrl on macOS", () => {
    expect(zoomStepFor("macos", chord("=", { metaKey: true }))).toBe("in");
    expect(zoomStepFor("macos", chord("+", { metaKey: true, shiftKey: true }))).toBe("in");
    expect(zoomStepFor("macos", chord("-", { metaKey: true }))).toBe("out");
    expect(zoomStepFor("macos", chord("0", { metaKey: true }))).toBe("reset");
    expect(zoomStepFor("macos", chord("=", { ctrlKey: true }))).toBeUndefined();
    expect(zoomStepFor("macos", chord("=", { metaKey: true, ctrlKey: true }))).toBeUndefined();
  });

  it("leaves other chords alone", () => {
    for (const event of [
      chord("="),
      chord("0"),
      chord("=", { ctrlKey: true, altKey: true }),
      chord("-", { ctrlKey: true, metaKey: true }),
      chord("9", { ctrlKey: true }),
      chord("l", { ctrlKey: true }),
      chord("_", { ctrlKey: true, shiftKey: true }),
    ]) {
      expect(zoomStepFor("linux", event)).toBeUndefined();
    }
    expect(zoomStepFor("macos", chord("0", { metaKey: true, altKey: true }))).toBeUndefined();
  });
});

describe("033 US1 - the installed listener", () => {
  let remove: () => void;
  beforeEach(() => backend.invoke.mockReset().mockResolvedValue(150));
  afterEach(() => remove());

  function press(target: EventTarget, init: KeyboardEventInit): KeyboardEvent {
    const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(event);
    return event;
  }

  // 033 US1-6: in a text field or a dialog the key zooms and types nothing;
  // the page's own listeners don't see it.
  it("sends one step for each press, wherever focus is, and cancels the key", () => {
    remove = installZoomKeys(window, LINUX);
    const field = document.createElement("input");
    document.body.append(field);
    const pageHeard = vi.fn();
    field.addEventListener("keydown", pageHeard);
    const event = press(field, { key: "=", ctrlKey: true });
    press(field, { key: "=", ctrlKey: true, repeat: true });
    press(document.body, { key: "0", ctrlKey: true });
    expect(event.defaultPrevented).toBe(true);
    expect(pageHeard).not.toHaveBeenCalled();
    expect(backend.invoke.mock.calls).toEqual([
      ["zoom", { step: "in" }],
      ["zoom", { step: "in" }],
      ["zoom", { step: "reset" }],
    ]);
    field.remove();
  });

  it("leaves a key alone while an input method is composing, and other keys alone", () => {
    remove = installZoomKeys(window, MAC);
    const composing = press(document.body, { key: "=", metaKey: true, isComposing: true });
    const typed = press(document.body, { key: "=" });
    expect(composing.defaultPrevented).toBe(false);
    expect(typed.defaultPrevented).toBe(false);
    expect(backend.invoke).not.toHaveBeenCalled();
  });

  it("is gone once removed", () => {
    remove = installZoomKeys(window, LINUX);
    remove();
    press(document.body, { key: "=", ctrlKey: true });
    expect(backend.invoke).not.toHaveBeenCalled();
  });
});
