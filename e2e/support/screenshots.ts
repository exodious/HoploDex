import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { browser } from "@wdio/globals";
import { appPid } from "./app";
import { settle } from "./ui";

/**
 * Screenshots of the real app (WebKitGTK, the engine users get), for pull
 * requests and docs. `npm run screenshots` runs the dedicated walk in
 * e2e/screenshots/; any other spec can call `shot()` too, and it saves only
 * when the run was started with `--screenshots` (which sets
 * HOPLODEX_SCREENSHOTS to the output directory), so ordinary E2E runs are
 * unaffected.
 */

/** The in-app zoom a screenshot run takes its shots at (`--zoom=<percent>`,
 * 033 FR-008), 100 without it. */
export const SCREENSHOT_ZOOM = Number(process.env.HOPLODEX_SCREENSHOT_ZOOM ?? 100);

/** Window size every screenshot run uses, so before/after shots line up. It
 * is the default window size in tauri.conf.json, and the smallest window
 * (800×600) for a zoomed run. */
export const SCREENSHOT_WINDOW =
  SCREENSHOT_ZOOM > 100 ? { width: 800, height: 600 } : { width: 1200, height: 800 };

const outDir = process.env.HOPLODEX_SCREENSHOTS;

/**
 * Waits until the app is idle (`settle()`) and then until every finite
 * animation and transition has run to its end, however long. `settle()`
 * leaves the decorative ones alone (a firearm drawing drawing itself in, a
 * form section's highlight, 1.4 to 1.8 s) because a test must not wait on
 * them, but a screenshot must not catch one half-way. Endless animations (the
 * chooser plate's cycle) are skipped: they never finish, and the chooser's
 * shots stop them with `settleChooserPlate()`. Two animation frames pass
 * after the last one ends, so the final state is painted.
 */
export async function settleForShot(timeout = 10000) {
  await settle(timeout);
  const state = await browser.execute(async (limit: number) => {
    const running = () =>
      document
        .getAnimations()
        .filter(
          (a) =>
            (a.playState === "running" || a.pending) &&
            a.effect?.getComputedTiming().iterations !== Infinity,
        ).length;
    return new Promise<string>((resolve) => {
      let calm = 0;
      let last = 0;
      let over = false;
      const deadline = window.setTimeout(() => {
        over = true;
        resolve(`${last} animations never finished`);
      }, limit);
      const frame = () => {
        if (over) return;
        last = running();
        calm = last ? 0 : calm + 1;
        if (calm >= 2) {
          window.clearTimeout(deadline);
          resolve("");
        } else {
          requestAnimationFrame(frame);
        }
      };
      requestAnimationFrame(frame);
    });
  }, timeout);
  if (state) throw new Error(`The page has ${state}`);
}

export function screenshotsEnabled(): boolean {
  return Boolean(outDir);
}

/** Sets the window's size and waits until the page has been laid out at it:
 * `setWindowSize` can return before the window manager has resized the window.
 * (A size the window already has is not waited on.) */
export async function resizeWindow(width: number, height: number) {
  const before = await browser.getWindowSize();
  if (before.width === width && before.height === height) return;
  const inner = () => browser.execute(() => [window.innerWidth, window.innerHeight]);
  const [wasWidth, wasHeight] = await inner();
  await browser.setWindowSize(width, height);
  await browser.waitUntil(
    async () => {
      const [w, h] = await inner();
      return w !== wasWidth || h !== wasHeight;
    },
    { timeout: 5000, timeoutMsg: `the window never resized to ${width}x${height}` },
  );
  await settle();
}

/**
 * Saves the window as `<name>.png` in the screenshot directory (no-op when
 * screenshots are off). `fullPage` grows the window to fit the page or the
 * open dialog, whichever scrolls further, then puts it back.
 */
export async function shot(name: string, options: { fullPage?: boolean } = {}) {
  if (!outDir) return;
  fs.mkdirSync(outDir, { recursive: true });

  // Let entrance fades and transitions run out rather than catching them
  // half-way; the style below only guards against one that starts later.
  await settleForShot();

  // Wait for the bundled fonts.
  await browser.execute(async () => {
    const style = document.createElement("style");
    style.id = "hd-screenshot-freeze";
    style.textContent =
      // Zero-length rather than none, so an animation that fills forwards
      // (the empty collection's drawing) shows where it ends, not where it starts.
      "*, *::before, *::after { animation-duration: 0s !important; animation-delay: 0s !important; transition: none !important; caret-color: transparent !important; }";
    document.head.append(style);
    await document.fonts.ready;
  });

  // Grown from the window's own size, so a shot at 800 wide stays 800 wide.
  let before: { width: number; height: number } | undefined;
  if (options.fullPage) {
    const extra = await browser.execute(() => {
      let most = document.documentElement.scrollHeight - document.documentElement.clientHeight;
      for (const el of document.querySelectorAll<HTMLElement>("*")) {
        const overflowY = getComputedStyle(el).overflowY;
        if (overflowY === "auto" || overflowY === "scroll") {
          most = Math.max(most, el.scrollHeight - el.clientHeight);
        }
      }
      return most;
    });
    if (extra > 0) {
      const grow = Math.ceil((extra * SCREENSHOT_ZOOM) / 100);
      // WebDriver reports 0x0 until the session's first real resize.
      const size = await browser.getWindowSize();
      before = size.width ? size : SCREENSHOT_WINDOW;
      await resizeWindow(before.width, Math.min(before.height + grow, 4000));
    }
  }

  // The resize relays the page out: wait for it to be painted.
  await settleForShot();
  const zoomed = await browser.execute(() => window.devicePixelRatio !== 1);
  if (zoomed && process.platform === "linux") {
    // WebDriver's screenshot of a zoomed page is cut from the wrong place; the
    // X display has the window as drawn, at the display's top-left corner.
    const { width, height } = await browser.getWindowSize();
    const file = path.join(outDir, `${name}.png`);
    execFileSync("import", ["-window", "root", "-crop", `${width}x${height}+0+0`, "+repage", file]);
  } else {
    await browser.saveScreenshot(path.join(outDir, `${name}.png`));
  }

  if (before) await resizeWindow(before.width, before.height);
  await browser.execute(() => document.getElementById("hd-screenshot-freeze")?.remove());
}

/** Switches the color mode through the top bar's toggle, which the
 * collection and the chooser both have. With neither on the page (the pending
 * changes dialog over nothing, when the changes can't be resumed here) it sets
 * `data-theme` as `applyTheme` does, so that shot is taken in both modes too. */
export async function chooseTheme(label: "Light" | "Dark") {
  await browser.execute((title: string) => {
    const toggle = document.querySelector<HTMLElement>(`.hd-topbar label[title="${title}"]`);
    if (toggle) toggle.click();
    else document.documentElement.setAttribute("data-theme", title.toLowerCase());
  }, label);
  await settleForShot();
}

/**
 * Saves the app's window as `<name>.png` the way the user sees it (the X
 * display on Linux, `window-shot.ps1` on Windows, `macWindowShot` on macOS).
 * A WebDriver screenshot holds only the main web view, so it leaves out 007's
 * PDF surface, a child of the window that the viewer's dialog leaves open over
 * the PDF's place; this one has it. On Linux the window is the only one on the
 * worker's display and is at its corner, so the picture is the display's
 * top-left SCREENSHOT_WINDOW corner; on Windows it is the client area of this
 * worker's window (by `appPid()`), which paints itself into the picture; on
 * macOS it is this worker's window, by its CGWindowID, cropped to the page
 * below the title bar. Neither takes the screen, so another worker's window
 * on top can't show in it (#88). A no-op when screenshots are off. Wait for
 * the surface to be there first (the `preview:pdf-ready` event).
 */
export async function shotDisplay(name: string) {
  if (!outDir) return;
  if (
    process.platform !== "linux" &&
    process.platform !== "win32" &&
    process.platform !== "darwin"
  ) {
    throw new Error(
      "shotDisplay needs the X display (Linux), window-shot.ps1 (Windows) or screencapture (macOS)",
    );
  }
  fs.mkdirSync(outDir, { recursive: true });
  await settleForShot();
  await browser.execute(async () => {
    const style = document.createElement("style");
    style.id = "hd-screenshot-freeze";
    style.textContent =
      "*, *::before, *::after { animation-duration: 0s !important; animation-delay: 0s !important; transition: none !important; caret-color: transparent !important; }";
    document.head.append(style);
    await document.fonts.ready;
  });
  // The surface paints on its own clock, not the page's.
  await browser.pause(800);
  const file = path.join(outDir, `${name}.png`);
  if (process.platform === "win32") {
    // The window's client area, the main web view's size (see window-shot.ps1).
    execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        fileURLToPath(new URL("../scripts/window-shot.ps1", import.meta.url)),
        "-ProcessId",
        String(appPid()),
        "-Out",
        file,
      ],
      // windowsHide: no console window of its own over the app.
      { stdio: "pipe", windowsHide: true },
    );
  } else if (process.platform === "darwin") {
    await macWindowShot(file);
  } else {
    const { width, height } = SCREENSHOT_WINDOW;
    execFileSync("import", ["-window", "root", "-crop", `${width}x${height}+0+0`, "+repage", file]);
  }
  await browser.execute(() => document.getElementById("hd-screenshot-freeze")?.remove());
}

/**
 * Saves the screen as `<name>.png`, for what no page or window shot holds:
 * the native passphrase dialog (amended 2026-11-04 to 003 FR-007), a window
 * of its own over the app's (a sheet on macOS). The X display's top-left on
 * Linux and the whole screen on macOS (`screencapture`). On Windows, the
 * dialog's own window as it paints itself (`dialog-input.ps1 -Shot`), so a
 * window over it (another worker's app, a system message) can't show. A no-op
 * when screenshots are off.
 */
export async function shotScreen(name: string) {
  if (!outDir) return;
  fs.mkdirSync(outDir, { recursive: true });
  // The dialog draws itself after its log says it changed.
  await browser.pause(600);
  const file = path.join(outDir, `${name}.png`);
  if (process.platform === "win32") {
    const tool = fileURLToPath(new URL("../scripts/dialog-input.ps1", import.meta.url));
    execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        tool,
        "-ProcessId",
        String(appPid()),
        "-Shot",
        file,
      ],
      {
        stdio: "pipe",
        windowsHide: true,
      },
    );
  } else if (process.platform === "darwin") {
    execFileSync("screencapture", ["-x", "-t", "png", file]);
  } else {
    execFileSync("import", ["-window", "root", "-crop", "1400x1000+0+0", "+repage", file]);
  }
}

/**
 * macOS: saves the page area of this worker's app window as the PNG `file`,
 * one pixel to a point (#88). `screencapture -l` captures one window's own
 * contents by its CGWindowID, the PDF surface (a child web view) included, so
 * another worker's window on top of this one can't show in it, as it would in
 * a capture of a screen rectangle. The id comes from e2e/scripts/window-id.js,
 * by the app's process id. The window has a title bar above the page, and
 * WebDriver's rectangle doesn't say where the page starts, so the page is the
 * window less what the web view's size leaves over, cropped
 * (e2e/scripts/png-crop.js), and scaled down on a Retina display (two pixels
 * to a point) with `sips`. A window that is wholly covered can come out
 * stale, since WebKit stops painting it; a partly covered one is whole.
 */
export async function macWindowShot(file: string) {
  const script = fileURLToPath(new URL("../scripts/window-id.js", import.meta.url));
  const win = JSON.parse(
    execFileSync("osascript", ["-l", "JavaScript", script, String(appPid())], {
      encoding: "utf8",
    }),
  ) as { id: number; width: number; height: number };
  const view = await browser.execute(() => ({
    width: window.innerWidth,
    height: window.innerHeight,
  }));
  const raw = `${file}.window.png`;
  try {
    // -o: no shadow, so the picture is the window and nothing around it.
    execFileSync("screencapture", ["-x", "-o", "-t", "png", "-l", String(win.id), raw]);
    const png = fs.readFileSync(raw);
    const scale = png.readUInt32BE(16) / win.width; // the IHDR's width
    const px = (points: number) => Math.round(points * scale);
    // The title bar is above the page; any frame at the sides is shared out.
    const top = px(win.height - view.height);
    const left = px((win.width - view.width) / 2);
    execFileSync("osascript", [
      "-l",
      "JavaScript",
      fileURLToPath(new URL("../scripts/png-crop.js", import.meta.url)),
      raw,
      file,
      String(left),
      String(top),
      String(px(view.width)),
      String(px(view.height)),
    ]);
    if (scale !== 1) {
      execFileSync("sips", ["-z", String(view.height), String(view.width), file]);
    }
  } finally {
    fs.rmSync(raw, { force: true });
  }
}
