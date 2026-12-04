import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { appPid } from "./app";
import { postDistributedNotice } from "./macInput";

/**
 * The OS's sleep, screen-lock and session-end notices, sent to the running
 * app on Windows and macOS (#36), so its own listener (src-tauri/src/platform/)
 * and everything after it run as at the real thing. Only the sender is a
 * stand-in; the computer itself never sleeps, locks or signs out.
 *
 * - **Windows:** `e2e/scripts/system-message.ps1` sends the window messages to
 *   the app's hidden window, found by its process id, so no other app gets them;
 *   a session end goes to each of the app's top-level windows (#349).
 * - **macOS:** the screen lock's distributed notices, under their real names
 *   (`com.apple.screenIsLocked`, `com.apple.screenIsUnlocked`). They reach
 *   every app of the user, so they lock every HoploDex running there, a
 *   developer's own included: only with `HOPLODEX_E2E_SYSTEM_NOTICES=1`, which
 *   CI's macOS E2E and `scripts/tart-vm.sh test` set, never on a developer's
 *   Mac, and only with one worker, so no other worker's app gets them. A sleep (IOKit) or power-off (NSWorkspace) notice can't
 *   be posted from outside the app.
 *
 * Linux's notices come over D-Bus, from stand-ins of their own.
 */

export type SystemNotice = "sleep" | "wake" | "screenLocked" | "screenUnlocked" | "sessionEnd";

const WINDOWS_SENDER = fileURLToPath(new URL("../scripts/system-message.ps1", import.meta.url));

const WINDOWS_NOTICE: Record<SystemNotice, string> = {
  sleep: "Suspend",
  wake: "Resume",
  screenLocked: "Lock",
  screenUnlocked: "Unlock",
  sessionEnd: "EndSession",
};

const MAC_NOTICE: Partial<Record<SystemNotice, string>> = {
  screenLocked: "com.apple.screenIsLocked",
  screenUnlocked: "com.apple.screenIsUnlocked",
};

/** Whether `notice` can be sent here: on Windows each one; on macOS the
 * screen lock's, when opted in and running one worker. */
export function canSendSystemNotice(notice: SystemNotice): boolean {
  if (process.platform === "win32") return true;
  return (
    process.platform === "darwin" &&
    process.env.HOPLODEX_E2E_SYSTEM_NOTICES === "1" &&
    Number(process.env.HOPLODEX_E2E_WORKERS || 1) === 1 &&
    MAC_NOTICE[notice] !== undefined
  );
}

/** Skips the test unless every one of `notices` can be sent here. Call it
 * from a `function`, not an arrow, to have Mocha's `this`. */
export function skipWithoutSystemNotices(context: Mocha.Context, ...notices: SystemNotice[]) {
  if (!notices.every(canSendSystemNotice)) context.skip();
}

/** Sends `notice` to this worker's app, and returns once its listener has
 * answered it (on Windows) or it is posted (on macOS). */
export function sendSystemNotice(notice: SystemNotice) {
  if (!canSendSystemNotice(notice)) {
    throw new Error(`the ${notice} notice can't be sent on ${process.platform} here`);
  }
  if (process.platform === "darwin") {
    postDistributedNotice(MAC_NOTICE[notice]!);
    return;
  }
  execFileSync(
    "powershell",
    [
      "-NoProfile",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      WINDOWS_SENDER,
      "-ProcessId",
      String(appPid()),
      "-Notice",
      WINDOWS_NOTICE[notice],
    ],
    { stdio: "pipe", windowsHide: true },
  );
}
