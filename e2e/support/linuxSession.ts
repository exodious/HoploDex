import { execFileSync, spawn } from "node:child_process";
import os from "node:os";

/**
 * The test user's desktop session on the Linux test VM, through logind, for
 * the session check (`e2e/vm/session-check.e2e.ts`, `scripts/proxmox-vm.sh
 * session-check linux`): a real screen lock, as GNOME takes it when logind
 * asks, and a real sleep. Only that check calls these; it runs only in the VM.
 */

function loginctl(...args: string[]): string {
  return execFileSync("loginctl", args, { encoding: "utf8" }).trim();
}

/** The id of this user's local graphical session (Wayland or X11). */
function desktopSession(): string {
  for (const id of loginctl("list-sessions", "--no-legend").split("\n")) {
    const session = id.trim().split(/\s+/)[0];
    if (!session) continue;
    const properties = Object.fromEntries(
      loginctl("show-session", session, "--property=Name", "--property=Type", "--property=Remote")
        .split("\n")
        .map((line) => line.split("=", 2)),
    );
    if (
      properties.Name === os.userInfo().username &&
      /^(wayland|x11)$/.test(properties.Type) &&
      properties.Remote === "no"
    ) {
      return session;
    }
  }
  throw new Error("this user has no local desktop session");
}

/** Whether the desktop session's screen is locked (logind's LockedHint, which
 * GNOME sets once its lock screen is up). */
export function screenIsLocked(): boolean {
  return loginctl("show-session", desktopSession(), "--property=LockedHint", "--value") === "yes";
}

/** Locks the screen for real: logind sends the session's `Lock`, GNOME locks
 * it and says so (its screen saver's `ActiveChanged`, logind's `LockedHint`).
 * A user may lock their own session. */
export function lockScreen() {
  loginctl("lock-session", desktopSession());
}

/** Unlocks it again the same way, with no password: logind's `Unlock`. */
export function unlockScreen() {
  loginctl("unlock-session", desktopSession());
}

/** Suspends the VM for real, as the desktop's Suspend does: logind sends
 * `PrepareForSleep(true)`, waits for the app's delay inhibitor, and the guest
 * goes to S3, where it stays until `scripts/proxmox-vm.sh` wakes it through
 * Proxmox. Asked through the user's systemd manager, which logind lets suspend
 * while the desktop session is up, and not waited for. */
export function suspend() {
  spawn("systemd-run", ["--user", "--quiet", "systemctl", "suspend"], {
    detached: true,
    stdio: "ignore",
  }).unref();
}
