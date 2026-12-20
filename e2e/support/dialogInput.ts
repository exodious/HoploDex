import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { browser } from "@wdio/globals";
import { appPid } from "./app";
import { clickAt, keyTo, pressElement, windowBounds } from "./macInput";
import { realClickAtScreen, realKeyOutsidePage, screenPoint } from "./realInput";
import { passphraseLog } from "./ui";

/**
 * Real keys into the native passphrase dialog (amended 2026-11-04 to 003
 * FR-007), which no WebDriver can reach, on every OS: X11's XTest on Linux
 * (`e2e/scripts/x11-input.py`, through `realInput.ts`), `real_input.swift`'s
 * `key-to` on macOS (to the app's process alone, `macInput.ts`), and on
 * Windows `e2e/scripts/dialog-input.ps1`, which posts them to the app's dialog
 * itself (the foreground window may be another worker's app). The app must have been launched with
 * `HOPLODEX_E2E_PASSPHRASE_DIALOG=native`; what the dialog shows comes back
 * through its log (`ui.ts`, `passphraseLog`). Texts are lowercase letters,
 * digits and spaces, which every OS's helper can type.
 */

export type DialogKey = "Return" | "Escape" | "Tab" | "space" | "BackSpace";

/** macOS's virtual key codes for what the texts and keys use. */
const MAC_CODES: Record<string, number> = {
  a: 0,
  s: 1,
  d: 2,
  f: 3,
  h: 4,
  g: 5,
  z: 6,
  x: 7,
  c: 8,
  v: 9,
  b: 11,
  q: 12,
  w: 13,
  e: 14,
  r: 15,
  y: 16,
  t: 17,
  "1": 18,
  "2": 19,
  "3": 20,
  "4": 21,
  "6": 22,
  "5": 23,
  "9": 25,
  "7": 26,
  "8": 28,
  "0": 29,
  o: 31,
  u: 32,
  i: 34,
  p: 35,
  l: 37,
  j: 38,
  k: 40,
  n: 45,
  m: 46,
  " ": 49,
  Return: 36,
  Tab: 48,
  BackSpace: 51,
  Escape: 53,
  space: 49,
};

const WINDOWS_INPUT = fileURLToPath(new URL("../scripts/dialog-input.ps1", import.meta.url));

/** Windows: posts `text` or `key` to the app's passphrase dialog, not to the
 * foreground window, which another worker's app can take (dialog-input.ps1).
 * Returns what the script printed. */
function windowsInput(args: string[]): string {
  return execFileSync(
    "powershell",
    [
      "-NoProfile",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      WINDOWS_INPUT,
      "-ProcessId",
      String(appPid()),
      ...args,
    ],
    { stdio: "pipe", windowsHide: true },
  )
    .toString()
    .trim();
}

const WINDOWS_REAL_INPUT = fileURLToPath(
  new URL("../../src-tauri/examples/real_input.ps1", import.meta.url),
);

/** Windows: src-tauri/examples/real_input.ps1, real pointer input and window
 * bounds. Returns what it printed. */
function windowsRealInput(args: string[]): string {
  return execFileSync(
    "powershell",
    ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", WINDOWS_REAL_INPUT, ...args],
    { stdio: "pipe", windowsHide: true },
  )
    .toString()
    .trim();
}

function checkText(text: string) {
  if (!/^[a-z0-9 ]*$/.test(text)) {
    throw new Error(`the dialog's real input types lowercase letters, digits and spaces only`);
  }
}

/** Types `text` into the dialog's focused field. */
export async function typeInDialog(text: string) {
  checkText(text);
  if (process.platform === "linux") {
    for (const char of text) await realKeyOutsidePage(char === " " ? "space" : char);
  } else if (process.platform === "darwin") {
    const pid = appPid();
    for (const char of text) keyTo(pid, MAC_CODES[char]);
  } else if (process.platform === "win32") {
    windowsInput(["-Text", text]);
  } else {
    throw new Error(`no real input for the passphrase dialog on ${process.platform}`);
  }
}

/** Presses `key` in the dialog. */
export async function pressInDialog(key: DialogKey) {
  if (process.platform === "linux") await realKeyOutsidePage(key);
  else if (process.platform === "darwin") keyTo(appPid(), MAC_CODES[key]);
  else if (process.platform === "win32") windowsInput(["-Key", key]);
  else throw new Error(`no real input for the passphrase dialog on ${process.platform}`);
}

/** Presses the dialog's Cancel button. On Linux with real keys, from the open
 * dialog's one field: Tab past Show passphrase to Cancel (GTK puts it before
 * the primary button), then Space. On macOS through the accessibility tree, as
 * VoiceOver would. On Windows with a real click in its middle, the button
 * found by its control id; the dialog is in front, as it comes up. With more
 * than one worker another's app can be at that point, so there the dialog is
 * sent what the button sends it when clicked ({@link canClickScreen}). */
export async function pressCancelButton() {
  if (process.platform === "linux") {
    await pressInDialog("Tab");
    await pressInDialog("Tab");
    await pressInDialog("space");
  } else if (process.platform === "darwin") {
    if (!pressElement(appPid(), "Cancel")) throw new Error("no Cancel button to press");
  } else if (process.platform === "win32") {
    if (canClickScreen()) {
      const [x, y] = windowsInput(["-Locate", "Cancel"]).split(" ");
      windowsRealInput(["click", x, y]);
    } else windowsInput(["-Click", "Cancel"]);
  } else {
    throw new Error(`no real input for the passphrase dialog on ${process.platform}`);
  }
}

/** Whether a real click can be made on the screen here: on Linux each worker
 * has its own display; on Windows and macOS the workers share one, so only
 * with one worker, or the click could land in another's app (#122). */
export function canClickScreen(): boolean {
  if (process.platform === "linux") return true;
  return (
    (process.platform === "win32" || process.platform === "darwin") &&
    Number(process.env.HOPLODEX_E2E_WORKERS || 1) === 1
  );
}

export interface ScreenPoint {
  x: number;
  y: number;
}

/** How far into the main window from its left edge
 * {@link mainWindowEdge} is, in screen pixels (points on macOS). */
const EDGE_INSET = 32;

/** A point on the screen inside the main window, near its left edge and a
 * quarter of the way down, which no OS's passphrase dialog covers: macOS's
 * sheet hangs from the top middle, and GTK's and Windows' dialogs are
 * centered on the window. Not near the bottom: Windows places each new window
 * a step lower, and the taskbar then covers it. Call it while no dialog is up:
 * on Linux the page must see the pointer, and on Windows the window is brought
 * to the front. */
export async function mainWindowEdge(): Promise<ScreenPoint> {
  if (process.platform === "linux") {
    const height = await browser.execute(() => window.innerHeight);
    return screenPoint(EDGE_INSET, Math.round(height / 4));
  }
  const [x, y, , height] =
    process.platform === "darwin"
      ? windowBounds(appPid())
      : windowsRealInput(["bounds", String(appPid())])
          .split(" ")
          .map(Number);
  return { x: x + EDGE_INSET, y: y + Math.round(height / 4) };
}

/** A real left click at `point`, to whatever window is there (see
 * {@link canClickScreen}). Returns once it is sent, without waiting for any
 * window to see it. */
export async function clickScreen(point: ScreenPoint) {
  if (process.platform === "linux") await realClickAtScreen(point.x, point.y);
  else if (process.platform === "darwin") clickAt(point.x, point.y);
  else if (process.platform === "win32") {
    windowsRealInput(["click", String(point.x), String(point.y)]);
  } else throw new Error(`no real pointer input on ${process.platform}`);
}

/** The 003 FR-004 acknowledgment, the create dialog's checkbox. */
const ACKNOWLEDGMENT =
  "I have stored this passphrase somewhere safe. If it is forgotten, nobody, including HoploDex, can open this database or recover the collection.";

/** Ticks the create dialog's acknowledgment, with the focus in its
 * confirmation field: Tab past Show passphrases to it, then Space, on Linux and
 * Windows. macOS moves the focus between text fields only, unless the user
 * turned on full keyboard access, so there it is pressed through the
 * accessibility tree, as VoiceOver would. */
export async function tickAcknowledgment() {
  if (process.platform === "darwin") {
    if (!pressElement(appPid(), ACKNOWLEDGMENT)) throw new Error("no acknowledgment to tick");
    return;
  }
  await pressInDialog("Tab");
  await pressInDialog("Tab");
  await pressInDialog("space");
}

/** How many lines the dialog's log has, to wait for what comes after. */
export function logMark(): number {
  return passphraseLog().length;
}

/** Waits for a line after `mark` that `matches`, and returns it. */
export async function waitForLog(
  mark: number,
  matches: (line: Record<string, unknown>) => boolean,
  what: string,
  timeout = 15000,
): Promise<Record<string, unknown>> {
  let found: Record<string, unknown> | undefined;
  await browser
    .waitUntil(
      () => {
        found = passphraseLog().slice(mark).find(matches);
        return found !== undefined;
      },
      { timeout, interval: 100 },
    )
    .catch((error: unknown) => {
      // The lines when the wait ran out, not when it began.
      const last = passphraseLog()
        .slice(-6)
        .map((line) => JSON.stringify(line))
        .join("\n");
      throw new Error(
        `the passphrase dialog's log never showed ${what}; its last lines were:\n${last}`,
        {
          cause: error,
        },
      );
    });
  return found!;
}

/** Waits for the dialog to ask again after a refused try, and returns the
 * refusal. The log has it as soon as the backend sends it; the dialog
 * empties and focuses the field, and shows the refusal under it, a moment
 * later on its own thread, and keys sent before then are lost. */
export async function waitForRetry(mark: number): Promise<{ field: string; message: string }> {
  const line = await waitForLog(mark, (l) => "retry" in l, "the dialog asking again", 30000);
  const retry = line.retry as { field: "current" | "passphrase" | "confirmation"; message: string };
  await waitForView(mark, (v) => v[retry.field] === retry.message, "the refusal under its field");
  return retry;
}

/** What the dialog showed last after `mark`: its button, the line under each
 * field and the strength label. */
export interface DialogView {
  ready: boolean;
  current: string | null;
  passphrase: string | null;
  confirmation: string | null;
  strength: string | null;
}

/** Waits for a view after `mark` that `matches`. */
export async function waitForView(
  mark: number,
  matches: (view: DialogView) => boolean,
  what: string,
): Promise<DialogView> {
  const line = await waitForLog(mark, (l) => "view" in l && matches(l.view as DialogView), what);
  return line.view as DialogView;
}
