import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

/**
 * Real input on macOS, through `src-tauri/examples/real_input.swift` (the
 * tool the window controls and PDF surface checks use): the keys a person
 * presses, the menu bar they use and the quit event the Dock sends, for the
 * app's quit routes (#107), which
 * WebDriver can't reach and which differ on each OS. Needs Accessibility for
 * whatever runs the suite, as the macOS checks in docs/development/ do. A test
 * that uses it starts with {@link skipWithoutMacInput}.
 *
 * Every function here is addressed to the process `pid` (a key by
 * `CGEvent.postToPid`, the menu bar and the quit events through the
 * Accessibility API and Apple Events), because another app can take the front
 * (another worker's, with HOPLODEX_E2E_WORKERS above 1). Only the real_input tool's
 * `activate`, which {@link pressCommandQ} and {@link chooseMenuBarItem} call
 * first, and its pointer and `key` commands go to the frontmost app or the
 * screen; and the session check's {@link lockScreen} and {@link logOutAfter}
 * lock or end the whole session.
 */

const SOURCE = fileURLToPath(new URL("../../src-tauri/examples/real_input.swift", import.meta.url));

/** Whether this computer is a Mac. */
export const HAS_MAC_INPUT = process.platform === "darwin";

/** Skips the test, or from a `before` hook the whole block, anywhere but
 * macOS. Call it from a `function`, not an arrow, to have Mocha's `this`. */
export function skipWithoutMacInput(context: Mocha.Context) {
  if (!HAS_MAC_INPUT) context.skip();
}

let tool: string | undefined;

/** The compiled tool, built once per worker into a scratch folder. */
function realInput(): string {
  if (!tool) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hoplodex-real-input-"));
    tool = path.join(dir, "real_input");
    execFileSync("swiftc", ["-O", "-o", tool, SOURCE], { stdio: "inherit" });
  }
  return tool;
}

/** Makes `pid`'s app the frontmost one, so the menu bar and a key sent to the
 * frontmost app reach it (addressed to the frontmost app, not to `pid`: it
 * can lose the front again at once, to another app that launches). */
function bringToFront(pid: number) {
  execFileSync(realInput(), ["activate", String(pid)]);
}

/** Posts the key with virtual key code `code` (and `mods`, such as "shift")
 * to the process `pid` alone, as `pressCommandQ` does: the native passphrase
 * dialog is a sheet on its window (amended 2026-11-04 to 003 FR-007). */
export function keyTo(pid: number, code: number, mods?: string) {
  execFileSync(realInput(), ["key-to", String(pid), String(code), ...(mods ? [mods] : [])]);
}

/** Presses the element of `pid`'s accessibility tree named `title` (a button
 * or a checkbox), as VoiceOver's press does. Returns whether it was found. */
export function pressElement(pid: number, title: string): boolean {
  return (
    execFileSync(realInput(), ["press", String(pid), title])
      .toString()
      .trim() === "pressed"
  );
}

/** Presses ⌘Q in the app with process id `pid`. The key is posted to that
 * process alone (`CGEvent.postToPid`), not to whichever app is frontmost when
 * it arrives: another app can take the front meanwhile, as another worker's
 * did when one launched, and a global ⌘Q would quit it instead (#122). */
export function pressCommandQ(pid: number) {
  bringToFront(pid);
  // 12 is the virtual key code of Q.
  execFileSync(realInput(), ["key-to", String(pid), "12", "cmd"]);
}

/** Quits the app with process id `pid` as the Dock's Quit does: with the
 * quit Apple Event, addressed to that one process (`terminate:` on its side). */
export function sendQuitEvent(pid: number) {
  const result = execFileSync(realInput(), ["quit", String(pid)])
    .toString()
    .trim();
  if (result !== "sent") throw new Error("the quit event wasn't sent");
}

/** Quits the app with process id `pid` as loginwindow does when a log out,
 * restart or shut down asks every application to quit: the quit Apple Event
 * with its `kAEQuitReason` (`kAEReallyLogOut`, "rlgo"), sent to that one
 * process (003 FR-039, #107). */
export function sendLogOutQuitEvent(pid: number) {
  const result = execFileSync(realInput(), ["quit", String(pid), "rlgo"])
    .toString()
    .trim();
  if (result !== "sent") throw new Error(`the log out's quit event wasn't sent: ${result}`);
}

/** The title of the application menu's Quit item in the app with process id
 * `pid`: "Quit" and the process's localized name, which is the executable's in
 * the E2E build and the bundle's in a release. */
export function quitMenuItemTitle(pid: number): string {
  const paths = execFileSync(realInput(), ["menu", String(pid)]).toString();
  const title = /(?:^|> )(Quit [^>\n]*?)(?: \[disabled\])?$/m.exec(paths)?.[1];
  if (!title) throw new Error(`the menu bar has no Quit item:\n${paths}`);
  return title;
}

/** Chooses the menu bar item titled `title` in the app with process id `pid`
 * through the Accessibility API, as VoiceOver would (addressed to that
 * process; the app is brought to the front first). */
export function chooseMenuBarItem(pid: number, title: string) {
  bringToFront(pid);
  const result = execFileSync(realInput(), ["press", String(pid), title])
    .toString()
    .trim();
  if (result !== "pressed") throw new Error(`the menu bar has no "${title}" item`);
}

/** `pid`'s largest window on screen, in screen points: x, y, width, height. */
export function windowBounds(pid: number): [number, number, number, number] {
  const out = execFileSync(realInput(), ["bounds", String(pid)])
    .toString()
    .trim();
  const bounds = out.split(" ").map(Number);
  if (bounds.length !== 4 || bounds.some((n) => !Number.isFinite(n))) {
    throw new Error(`no window bounds for process ${pid}: "${out}"`);
  }
  return bounds as [number, number, number, number];
}

/** A real left click at the screen point (`x`, `y`), to whatever window is
 * there: not addressed to a process, so for one worker only. */
export function clickAt(x: number, y: number) {
  execFileSync(realInput(), ["click", String(Math.round(x)), String(Math.round(y))]);
}

/** Posts the distributed notification `name` to every process of this user
 * that observes it, at once. Not addressed to one process: e2e/support/systemNotices.ts
 * guards the names that reach other apps. */
export function postDistributedNotice(name: string) {
  const result = execFileSync(realInput(), ["notify", name]).toString().trim();
  if (result !== "posted") throw new Error(`the notice ${name} wasn't posted: ${result}`);
}

/** Whether this user's screen is locked, as loginwindow says
 * (`CGSSessionScreenIsLocked` in the console session's record). */
export function screenIsLocked(): boolean {
  return /"CGSSessionScreenIsLocked"=Yes/.test(
    execFileSync("ioreg", ["-n", "Root", "-d1"]).toString(),
  );
}

/** Locks the screen for real with Control-Command-Q, posted at the HID level,
 * as the keyboard does: loginwindow locks it and posts the real
 * `com.apple.screenIsLocked` to every app of the user. Unlocking needs the
 * password at the lock screen, so only the macOS VM's session check does this
 * (`scripts/tart-vm.sh session-check`), which restarts the VM afterwards. */
export function lockScreen() {
  // 12 is the virtual key code of Q.
  execFileSync(realInput(), ["key", "12", "ctrl+cmd"]);
}

/** Logs this user out for real once the process `pid` (the test run) has
 * ended, as the Apple menu's Log Out does once confirmed: loginwindow's
 * kAEReallyLogOut asks every app to quit with a log out's reason, then ends the
 * session. Sent from a process apart from this one, which the log out would
 * end too, and only after the run, so that Terminal, which runs it, has
 * nothing left running to ask about and cancel the log out with. What it says
 * ("sent", or why not) goes to the file `log`. Needs Automation for
 * loginwindow (`scripts/tart-vm.sh setup`); only the macOS VM's session check
 * does this. */
export function logOutAfter(pid: number, log: string) {
  const out = fs.openSync(log, "a");
  try {
    spawn(
      "/bin/sh",
      [
        "-c",
        'while kill -0 "$1" 2>/dev/null; do sleep 1; done; sleep 5; exec "$0" logout',
        realInput(),
        String(pid),
      ],
      { detached: true, stdio: ["ignore", out, out] },
    ).unref();
  } finally {
    fs.closeSync(out);
  }
}
