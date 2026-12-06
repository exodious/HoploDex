import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { KeyChord } from "./browserControls";

const backend = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("../../services/tauriClient", () => ({ invoke: backend.invoke }));

import { installZoomKeys, installZoomWheel, zoomStepFor } from "./zoomKeys";

const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/140.0";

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

describe("033 US1 - the wheel's zoom", () => {
  let remove: () => void;
  beforeEach(() => backend.invoke.mockReset().mockResolvedValue(150));
  afterEach(() => remove());

  function key(type: "keydown" | "keyup", name: string) {
    window.dispatchEvent(new KeyboardEvent(type, { key: name, bubbles: true }));
  }
  function wheel(deltaY: number, init: WheelEventInit = {}, at = 0): WheelEvent {
    const event = new WheelEvent("wheel", {
      deltaY,
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
      ...init,
    });
    // jsdom has no time stamps of its own worth using.
    Object.defineProperty(event, "timeStamp", { value: at });
    document.body.dispatchEvent(event);
    return event;
  }

  it("steps in on a wheel up and out on a wheel down, with the modifier on the wheel", () => {
    remove = installZoomWheel(window, LINUX);
    const up = wheel(-100, {}, 0);
    wheel(100, {}, 1000);
    expect(up.defaultPrevented).toBe(true);
    expect(backend.invoke.mock.calls).toEqual([
      ["zoom", { step: "in" }],
      ["zoom", { step: "out" }],
    ]);
  });

  it("counts small wheel events, a trackpad's, to one step for each 20 px", () => {
    remove = installZoomWheel(window, LINUX);
    for (let i = 0; i < 16; i++) wheel(-5, {}, i * 10);
    expect(backend.invoke).toHaveBeenCalledTimes(4);
    // Lines are worth more than pixels.
    wheel(-1, { deltaMode: 1 }, 5000);
    expect(backend.invoke).toHaveBeenCalledTimes(4);
    wheel(-3, { deltaMode: 1 }, 5010);
    expect(backend.invoke).toHaveBeenCalledTimes(5);
  });

  it("starts counting again after a pause or a change of direction", () => {
    remove = installZoomWheel(window, LINUX);
    wheel(-15, {}, 0);
    wheel(-15, {}, 1000); // after a pause: 15 again, not 30
    expect(backend.invoke).not.toHaveBeenCalled();
    wheel(15, {}, 1010); // the other way: 15, not 0
    expect(backend.invoke).not.toHaveBeenCalled();
    wheel(15, {}, 1020);
    expect(backend.invoke.mock.calls).toEqual([["zoom", { step: "out" }]]);
  });

  // 033 FR-011, FR-012: WebView2 sends a touchpad's pinch as a wheel with ctrlKey
  // and no key down; that is the pinch's, whatever it does with it.
  it("on Windows leaves a wheel with ctrlKey and no Ctrl held, which is a pinch, alone", () => {
    remove = installZoomWheel(window, WINDOWS);
    const pinch = wheel(-100);
    expect(pinch.defaultPrevented).toBe(false);
    key("keydown", "Control");
    expect(wheel(-100, {}, 1000).defaultPrevented).toBe(true);
    key("keyup", "Control");
    expect(wheel(-100, {}, 2000).defaultPrevented).toBe(false);
    key("keydown", "Control");
    window.dispatchEvent(new Event("blur")); // the keyup went to another window
    expect(wheel(-100, {}, 3000).defaultPrevented).toBe(false);
    expect(backend.invoke.mock.calls).toEqual([["zoom", { step: "in" }]]);
  });

  it("takes ⌘ and not Ctrl on macOS, and leaves a wheel with no modifier alone", () => {
    remove = installZoomWheel(window, MAC);
    expect(wheel(-100, { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(wheel(-100, { ctrlKey: false, metaKey: true }, 1000).defaultPrevented).toBe(true);
    expect(wheel(-100, { ctrlKey: false }, 2000).defaultPrevented).toBe(false);
    expect(wheel(0, { ctrlKey: false, metaKey: true }, 3000).defaultPrevented).toBe(false);
    expect(backend.invoke.mock.calls).toEqual([["zoom", { step: "in" }]]);
  });

  it("leaves Ctrl + Alt and Ctrl + ⌘ alone, as the keys do", () => {
    remove = installZoomWheel(window, LINUX);
    expect(wheel(-100, { altKey: true }).defaultPrevented).toBe(false);
    expect(wheel(-100, { metaKey: true }, 1000).defaultPrevented).toBe(false);
    expect(backend.invoke).not.toHaveBeenCalled();
  });
});
