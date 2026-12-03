import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { type Mock, gdbus, secretServiceEntries, startSecretService, stopMock } from "./osEvents";

/**
 * The real-keychain journey's support (#36; specs/keychain.e2e.ts): the app is the
 * `keychain-check` build (support/build.ts), the E2E build with the OS keyring in
 * place of the in-memory store, and these are the store's own tools, to see what
 * the app left in it, lock it, and delete what it saved.
 *
 * It writes to a real OS store, so it runs only with HOPLODEX_E2E_KEYCHAIN=1,
 * which `scripts/os-keyring-test.sh --e2e` sets, as the OS keyring test does
 * (docs/development/testing.md, "The OS keyring"). Every entry is the app's own
 * kind, `passphrase:` and the id of a database the run made, and
 * {@link removeKeychainEntries} deletes them when the session ends, failed or not.
 *
 * - **Linux:** a gnome-keyring-daemon on the worker's private session bus
 *   (support/osEvents.ts), never the container's, the host's or a desktop's; its
 *   data is in the sandbox. Locked: `Secret.Service.Lock`. Missing: the daemon stopped.
 * - **macOS:** the throwaway keychain `os-keyring-test.sh` makes the default one;
 *   {@link keychainMode} refuses any other, and {@link prepareKeychainHome} makes it
 *   the only one the app, under the sandbox's home, can find. Locked: `security lock-keychain`, whose
 *   prompt is answered Cancel through the Accessibility API.
 * - **Windows:** the signed-in user's Credential Manager (an interactive logon). It
 *   has no locked state, and is missing only for a logon that isn't interactive,
 *   where the app has no window.
 */

/** The service of every entry the app saves (services/keyring.rs). */
export const KEYCHAIN_SERVICE = "io.github.exodious.HoploDex";
/** How long one of the store's tools may take. */
const TOOL_TIMEOUT = 20000;

interface KeychainRun {
  /** Linux: the real Secret Service and where it is. */
  secrets?: Mock;
  address?: string;
  dataDir?: string;
}

const stateKey = Symbol.for("io.github.exodious.HoploDex.e2e.keychain");
const globals = globalThis as { [stateKey]?: KeychainRun };

/** Lives on `globalThis`, for the reason support/app.ts gives. */
function run(): KeychainRun {
  return (globals[stateKey] ??= {});
}

/** Runs one of the store's tools, with a time limit. */
function tool(command: string, args: string[]) {
  return spawnSync(command, args, { encoding: "utf-8", timeout: TOOL_TIMEOUT });
}

/** The throwaway keychain `scripts/os-keyring-test.sh` made the default (macOS). */
function throwawayKeychain(): { path: string; password: string } {
  const keychain = process.env.HOPLODEX_OS_KEYRING_TEST_KEYCHAIN;
  const password = process.env.HOPLODEX_OS_KEYRING_TEST_KEYCHAIN_PASSWORD;
  if (!keychain || !password) {
    throw new Error("no throwaway keychain: run this through scripts/os-keyring-test.sh --e2e");
  }
  return { path: keychain, password };
}

/**
 * Whether this is the real-keychain journey's run (HOPLODEX_E2E_KEYCHAIN=1). On
 * macOS it refuses to go on unless the default keychain is the throwaway one, so
 * the app never writes to or locks a login keychain.
 */
export function keychainMode(): boolean {
  if (process.env.HOPLODEX_E2E_KEYCHAIN !== "1") return false;
  if (process.env.HOPLODEX_E2E_FLATPAK === "1") {
    throw new Error("HOPLODEX_E2E_KEYCHAIN and HOPLODEX_E2E_FLATPAK are separate runs");
  }
  if (process.platform === "darwin") {
    const keychain = throwawayKeychain();
    const found = tool("security", ["default-keychain", "-d", "user"]).stdout.trim();
    const current = found.replace(/^"|"$/g, "");
    if (current !== keychain.path || current.endsWith("/login.keychain-db")) {
      throw new Error(
        `the default keychain is ${current}, not the throwaway one: run this through scripts/os-keyring-test.sh --e2e`,
      );
    }
  }
  return true;
}

/**
 * macOS: makes the throwaway keychain the only one, and the default, for the home
 * the app is given (HOPLODEX_E2E_HOME, support/sandbox.ts). macOS reads a user's
 * keychain list from the home's own preferences, so under the sandbox's home the
 * app finds no keychain at all until this, and after it none but the throwaway one.
 */
export function prepareKeychainHome(): void {
  if (process.platform !== "darwin") return;
  const home = process.env.HOPLODEX_E2E_HOME;
  if (!home) throw new Error("HOPLODEX_E2E_HOME is unset: isolateAppData() comes first");
  fs.mkdirSync(path.join(home, "Library", "Preferences"), { recursive: true });
  const keychain = throwawayKeychain().path;
  for (const args of [
    ["list-keychains", "-d", "user", "-s", keychain],
    ["default-keychain", "-d", "user", "-s", keychain],
  ]) {
    const result = spawnSync("security", args, {
      env: { ...process.env, HOME: home },
      encoding: "utf-8",
      timeout: TOOL_TIMEOUT,
    });
    if (result.status !== 0) throw new Error(`security ${args[0]} failed: ${result.stderr}`);
  }
}

/** Linux: starts the real Secret Service on the private session bus at `address`,
 * with its data in the sandbox. */
export async function startKeychain(sandbox: string, address: string): Promise<void> {
  if (process.platform !== "linux") return;
  const state = run();
  state.address = address;
  state.dataDir = path.join(sandbox, "keyring");
  state.secrets = await startSecretService({
    address,
    dataDir: state.dataDir,
    logDir: path.join(sandbox, "os-events"),
    guard: "HOPLODEX_E2E_KEYCHAIN",
  });
}

/** Linux: stops the Secret Service, so the app's next start finds no keyring. */
export async function stopKeychain(): Promise<void> {
  const state = run();
  const secrets = state.secrets;
  state.secrets = undefined;
  await stopMock(secrets);
}

/** Locks the keyring the app uses: on Linux the login collection, through the
 * Secret Service, as a desktop does at a screen lock; on macOS the throwaway keychain. */
export function lockKeychain(): void {
  if (process.platform === "linux") {
    const reply = gdbus(run().address as string, [
      "--dest",
      "org.freedesktop.secrets",
      "--object-path",
      "/org/freedesktop/secrets",
      "--method",
      "org.freedesktop.Secret.Service.Lock",
      "['/org/freedesktop/secrets/collection/login']",
    ]);
    if (!reply.includes("/org/freedesktop/secrets/collection/login")) {
      throw new Error(`the login collection wasn't locked: ${reply}`);
    }
  } else if (process.platform === "darwin") {
    const result = tool("security", ["lock-keychain", throwawayKeychain().path]);
    if (result.status !== 0) throw new Error(`security lock-keychain failed: ${result.stderr}`);
  } else {
    throw new Error("the Credential Manager has no locked state");
  }
}

/** macOS: unlocks the throwaway keychain again. */
export function unlockKeychain(): void {
  const keychain = throwawayKeychain();
  const result = tool("security", ["unlock-keychain", "-p", keychain.password, keychain.path]);
  if (result.status !== 0) throw new Error(`security unlock-keychain failed: ${result.stderr}`);
}

/**
 * macOS: waits for the prompt macOS shows to unlock the keychain for the app's
 * read (SecurityAgent's), and presses its Cancel through the Accessibility API.
 * Returns whether one was there to press within `timeout` ms.
 */
export async function cancelUnlockPrompt(timeout = 20000): Promise<boolean> {
  // Loaded here: macInput.ts resolves its tool's source when it loads, which
  // wdio.conf.ts's own tests can't.
  const { pressElement } = await import("./macInput");
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const pids = tool("pgrep", ["-x", "SecurityAgent"]).stdout.split("\n").filter(Boolean);
    for (const pid of pids) {
      if (pressElement(Number(pid), "Cancel")) return true;
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  return false;
}

/** The Credential Manager's target of the app's entry for `user` (Windows). */
function windowsTarget(user: string): string {
  return `${user}.${KEYCHAIN_SERVICE}`;
}

/** Whether the OS store holds the app's entry for the database `databaseId`, read
 * with the store's own tool. The store must be unlocked. */
export function savedInKeychain(databaseId: string): boolean {
  const user = `passphrase:${databaseId}`;
  if (process.platform === "linux") {
    const state = run();
    return secretServiceEntries(
      state.address as string,
      state.dataDir as string,
      KEYCHAIN_SERVICE,
    ).some((entry) => Object.values(entry.attributes).includes(user));
  }
  if (process.platform === "darwin") {
    // No -g: the secret isn't read, so an unlocked keychain asks nothing.
    const result = tool("security", [
      "find-generic-password",
      "-s",
      KEYCHAIN_SERVICE,
      "-a",
      user,
      throwawayKeychain().path,
    ]);
    return result.status === 0;
  }
  const result = tool("cmdkey", [`/list:${windowsTarget(user)}`]);
  // Its header names the target whether or not one is stored: only a
  // `Target:` line is an entry.
  return (result.stdout ?? "")
    .split(/\r?\n/)
    .some((line) => line.trim().startsWith("Target:") && line.includes(windowsTarget(user)));
}

/** The ids of the databases on the sandbox's recent list (its `machine.json`). */
export function recentDatabaseIds(): string[] {
  const config = process.env.HOPLODEX_E2E_CONFIG_HOME;
  if (!config) return [];
  const file = path.join(config, KEYCHAIN_SERVICE, "machine.json");
  if (!fs.existsSync(file)) return [];
  const machine = JSON.parse(fs.readFileSync(file, "utf-8")) as {
    recentDatabases?: { databaseId?: string | null }[];
  };
  return (machine.recentDatabases ?? [])
    .map((entry) => entry.databaseId)
    .filter((id): id is string => typeof id === "string" && /^[0-9a-f]+$/.test(id));
}

/**
 * Deletes the app's entries for the sandbox's databases from the OS store, whatever
 * the journey got to; called when the session ends, before the sandbox goes. On
 * Linux the store is the sandbox's own and goes with it; on macOS the throwaway
 * keychain is deleted by the script too, so this is for a keychain left behind.
 * Logs what it couldn't delete, and never throws.
 */
export function removeKeychainEntries(): void {
  if (process.platform === "linux") return;
  for (const id of recentDatabaseIds()) {
    const user = `passphrase:${id}`;
    try {
      if (process.platform === "darwin") {
        const keychain = throwawayKeychain();
        tool("security", ["unlock-keychain", "-p", keychain.password, keychain.path]);
        // Every keychain on the search list, not the throwaway one alone, until
        // none holds it: the app's own HOME is the sandbox's.
        for (let i = 0; i < 5; i++) {
          const deleted = tool("security", [
            "delete-generic-password",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            user,
          ]);
          if (deleted.status !== 0) break;
        }
      } else {
        tool("cmdkey", [`/delete:${windowsTarget(user)}`]);
      }
      if (savedInKeychain(id)) console.error(`could not delete the keychain entry ${user}`);
    } catch (error) {
      console.error(`could not delete the keychain entry ${user}: ${String(error)}`);
    }
  }
}
