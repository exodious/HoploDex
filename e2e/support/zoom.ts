import { execFileSync } from "node:child_process";
import { browser } from "@wdio/globals";
import { settle } from "./ui";

/** The in-app zoom's steps (033 FR-001), as Rust holds them. */
export const ZOOM_STEPS = [100, 110, 125, 150, 175, 200] as const;

/** Sets the in-app zoom to `percent`, one of the steps, through the `zoom`
 * command the keys use, and waits for the page to be laid out at it. */
export async function zoomTo(percent: number) {
  if (!(ZOOM_STEPS as readonly number[]).includes(percent)) {
    throw new Error(`${percent}% is not a zoom step`);
  }
  // Straight to the command: it is unscoped, and works with nothing open,
  // where `invokeCommand`'s status call doesn't.
  const step = (to: "reset" | "in") =>
    browser.execute(
      (data: { step: string }) =>
        (
          window as unknown as {
            __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<number> };
          }
        ).__TAURI_INTERNALS__.invoke("zoom", data),
      { step: to },
    );
  let now = await step("reset");
  while (now < percent) now = await step("in");
  await settle();
}

/** Pinches the main web view to `scale` the way the platform's web view takes
 * a pinch (E2E builds only: there's no trackpad or touchscreen, 033 FR-011): a
 * trackpad's events through GTK on Linux, the WKWebView's magnification on
 * macOS, WebView2's page scale factor on Windows. A real one is tried by hand
 * (033 research.md §8). */
export async function pinch(scale: number) {
  await browser.execute((to: number) => {
    type Invoke = (cmd: string, args: unknown) => Promise<unknown>;
    const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
      .__TAURI_INTERNALS__;
    void internals.invoke("plugin:event|emit", { event: "e2e-pinch", payload: to });
  }, scale);
}

/** How far a pinch magnifies the page: 1 when it doesn't. */
export function pinchScale(): Promise<number> {
  return browser.execute(() => window.visualViewport?.scale ?? 1);
}

/** Whether the WebKitGTK the app runs on can reset a pinch (2.54 and later),
 * from the development package it was built against; null where that can't
 * be read. */
export function webkitGtkResetsPinch(): boolean | null {
  try {
    const [major, minor] = execFileSync("pkg-config", ["--modversion", "webkit2gtk-4.1"], {
      encoding: "utf8",
    })
      .trim()
      .split(".")
      .map(Number);
    return major > 2 || (major === 2 && minor >= 54);
  } catch {
    return null;
  }
}

/** Whether the app keeps a pinch on this computer (033 FR-011): everywhere
 * but a Linux whose WebKitGTK is older than 2.54; null where that can't be
 * read. */
export function keepsPinch(): boolean | null {
  return process.platform === "linux" ? webkitGtkResetsPinch() : true;
}

/** How many window pixels one CSS px is drawn as, in the page: the page zoom,
 * the OS's scale and a pinch. WebKitGTK and WKWebView put the pinch in
 * `devicePixelRatio`; WebView2 keeps it in `visualViewport.scale` (the same
 * rule as `PreviewSurface`'s). */
export function drawnRatio(): Promise<number> {
  return browser.execute(() => {
    const scale = window.visualViewport?.scale ?? 1;
    const layout = document.documentElement.clientWidth;
    const inRatio =
      Math.abs(window.innerWidth * scale - layout) < Math.abs(window.innerWidth - layout);
    return window.devicePixelRatio * (scale > 1 && !inRatio ? scale : 1);
  });
}

/** Presses a zoom key the way WebDriver's keys reach the page: a keydown on
 * the focused element, with Ctrl (⌘ on macOS). Says whether the page canceled
 * it. */
export function pressZoomKey(key: "=" | "+" | "-" | "0"): Promise<boolean> {
  const mac = process.platform === "darwin";
  return browser.execute(
    (data: KeyboardEventInit) => {
      const target = document.activeElement ?? document.body;
      const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...data });
      target.dispatchEvent(event);
      return event.defaultPrevented;
    },
    { key, ctrlKey: !mac, metaKey: mac, shiftKey: key === "+" },
  );
}

/** The page's zoom, from the layout viewport's width against `baseWidth`, its
 * width at 100% in the same window. */
export async function pageZoom(baseWidth: number): Promise<number> {
  const width = await browser.execute(() => document.documentElement.clientWidth);
  return Math.round((100 * baseWidth) / width / 5) * 5;
}

/** Waits until the page's zoom (from `pageZoom`) is `percent`, give or take
 * rounding: 110% and 125% round to the nearest 5. */
export async function waitForZoom(baseWidth: number, percent: number) {
  const near = (z: number) => Math.abs(z - percent) <= 5;
  await browser.waitUntil(async () => near(await pageZoom(baseWidth)), {
    timeout: 5000,
    timeoutMsg: `the page never reached ${percent}%`,
  });
  await settle();
}

/** What is wider than the window, or cut off at its right edge (033 FR-008):
 * the document's own sideways scroll, each element whose box ends past the
 * window's right edge and isn't hidden by a clipping ancestor, each whose
 * own content (a line that can't wrap) runs past the edge, and each
 * scrolling box that scrolls sideways. Up to ten, each described by its tag,
 * classes and first words. */
export function sidewaysOverflow(): Promise<string[]> {
  return browser.execute(() => {
    const width = document.documentElement.clientWidth;
    const found: string[] = [];
    const describe = (el: Element) =>
      `${el.tagName.toLowerCase()}.${[...el.classList].join(".")} "${(el.textContent ?? "")
        .trim()
        .slice(0, 30)}"`;
    if (document.documentElement.scrollWidth > width + 1) {
      found.push(`the document is ${document.documentElement.scrollWidth}px wide in ${width}px`);
    }
    const clipped = (el: Element) => {
      for (let up = el.parentElement; up; up = up.parentElement) {
        const style = getComputedStyle(up);
        if (style.overflowX !== "visible") return true;
      }
      return false;
    };
    for (const el of document.querySelectorAll("body *")) {
      if (found.length >= 10) break;
      const box = el.getBoundingClientRect();
      if (box.width === 0 || box.height === 0) continue;
      const style = getComputedStyle(el);
      if (style.visibility === "hidden") continue;
      if (
        (style.overflowX === "auto" || style.overflowX === "scroll") &&
        el.scrollWidth > el.clientWidth + 1
      ) {
        found.push(`scrolls sideways: ${describe(el)}`);
      } else if (box.right > width + 1 && !clipped(el)) {
        found.push(`ends at ${Math.round(box.right)}px: ${describe(el)}`);
      } else if (
        style.overflowX === "visible" &&
        box.left + el.scrollWidth > width + 1 &&
        el.scrollWidth > el.clientWidth + 1 &&
        !clipped(el)
      ) {
        // Its own content (a line that can't wrap) runs past its box.
        found.push(
          `its content ends at ${Math.round(box.left + el.scrollWidth)}px: ${describe(el)}`,
        );
      }
    }
    return found;
  });
}

/** Words drawn across two lines (033 FR-008): a column or a box squeezed
 * narrower than a word breaks it mid-word ("Unde / r-insur / ed", a name a
 * letter a line), which the sideways check can't see. Each run of four or more
 * letters on the page is checked; paths and addresses, which may break anywhere,
 * and visually hidden text are not. Up to ten, each with where it is. */
export function brokenWords(): Promise<string[]> {
  return browser.execute(() => {
    const found: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    for (let node = walker.nextNode(); node && found.length < 10; node = walker.nextNode()) {
      const parent = node.parentElement;
      if (!parent || parent.closest(".hd-sr-only, script, style")) continue;
      const box = parent.getBoundingClientRect();
      if (box.width <= 1) continue;
      const text = node.textContent ?? "";
      for (const chunk of text.matchAll(/\S+/g)) {
        if (/[/\\@]/.test(chunk[0])) continue;
        for (const word of chunk[0].matchAll(/\p{L}{4,}/gu)) {
          const start = chunk.index + word.index;
          range.setStart(node, start);
          range.setEnd(node, start + word[0].length);
          // A zero-width box is where a line breaks after a hyphen ("BSD-3-" over
          // "Clause"), not part of the word.
          const lines = new Set(
            [...range.getClientRects()].filter((r) => r.width > 1).map((r) => Math.round(r.top)),
          );
          if (lines.size > 1) {
            found.push(
              `"${word[0]}" across ${lines.size} lines in ${parent.tagName.toLowerCase()}.${[
                ...parent.classList,
              ].join(".")}`,
            );
            break;
          }
        }
      }
    }
    return found;
  });
}
