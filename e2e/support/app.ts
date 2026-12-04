import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { browser } from "@wdio/globals";
import { flatpakLauncher, flatpakMode } from "./flatpak";

/**
 * Starts, ends and restarts the app under test. An E2E build (the `e2e`
 * Cargo feature) carries its own WebDriver server, `tauri-plugin-wdio-webdriver`,
 * on 127.0.0.1 at `TAURI_WEBDRIVER_PORT` (#29), a port per worker, so
 * WebdriverIO talks to the app directly and the harness, not a driver, owns the app's process: it
 * launches the app before a session, and ending a session only makes the
 * server forget it.
 */

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/** The Cargo profile E2E builds and drives: `e2e` (release without fat LTO,
 * so a backend change rebuilds in seconds), or `release` with
 * HOPLODEX_E2E_PROFILE=release, as a release check (docs/development/e2e.md). */
export const buildProfile = process.env.HOPLODEX_E2E_PROFILE || "e2e";
if (buildProfile !== "e2e" && buildProfile !== "release") {
  throw new Error(`HOPLODEX_E2E_PROFILE must be "e2e" or "release", not "${buildProfile}"`);
}

/** Cargo's target directory. The real-keychain journey's `keychain-check` build
 * (HOPLODEX_E2E_KEYCHAIN=1, support/build.ts) has one of its own, so it never
 * replaces the `e2e` binary that `scripts/check-no-webdriver.mjs` reads (#350). */
export const targetDir = path.resolve(
  repoRoot,
  process.env.HOPLODEX_E2E_KEYCHAIN === "1"
    ? "src-tauri/target/keychain-check"
    : "src-tauri/target",
);

export const application = path.resolve(
  targetDir,
  `${buildProfile}/hoplodex` + (process.platform === "win32" ? ".exe" : ""),
);

/**
 * How a run starts its app. The default starts the built binary directly; the
 * Flatpak check's starts it inside its sandbox (`flatpakLauncher`, 011
 * research.md §16). Everything else about a launch, the port clean-up, waiting
 * for the WebDriver server and the app's process, is the same for both.
 */
export interface Launcher {
  /** Starts the app with its WebDriver server on `port` and returns its process. */
  start(port: number): ChildProcess;
  /** Called after the app's process was killed, to end what that left running
   * (the Flatpak's sandbox). */
  afterKill?(): Promise<void>;
}

/** The first worker's WebDriver port; each later worker of a run takes the
 * next one up. */
const FIRST_PORT = 4445;

/**
 * This worker's port and app. They live on `globalThis`, not in module
 * variables, because WebdriverIO 10 loads `wdio.conf.ts` (and everything it
 * imports) apart from the spec files, so this module is evaluated twice in a
 * worker: the config's copy launches the app and gives the worker its port,
 * and a spec's copy, which `relaunchApp()` belongs to, would otherwise start
 * with the first port and no app. It would then clear the first worker's port
 * (killing that worker's app), start a second app there, and leave the first
 * one running while the new session still went to the worker's own port (#86).
 * One state per process is what every copy needs.
 */
interface WorkerApp {
  /** Where this worker's app's WebDriver server listens. */
  port: number;
  app: ChildProcess | undefined;
  /** What started `app`, so that a relaunch starts it the same way. */
  launcher: Launcher | undefined;
  /** What the crash check saw, until `takeCrashes()`. */
  crashes: string[];
  /** The apps `killApp()` killed itself. */
  killed: WeakSet<ChildProcess>;
}

const stateKey = Symbol.for("io.github.exodious.HoploDex.e2e.workerApp");
const globals = globalThis as { [stateKey]?: WorkerApp };
const state: WorkerApp = (globals[stateKey] ??= {
  port: FIRST_PORT,
  app: undefined,
  launcher: undefined,
  crashes: [],
  killed: new WeakSet(),
});

/**
 * Gives this worker a WebDriver port of its own, so the apps of workers
 * running side by side don't collide, and returns it. `cid` is WebdriverIO's
 * worker id, "<capability>-<worker>"; a run numbers its workers from 0 and
 * never reuses a number, so the port is the first one plus the worker's.
 */
export function assignWorkerPort(cid: string): number {
  const worker = Number(cid.split("-")[1]);
  if (!Number.isInteger(worker) || worker < 0) throw new Error(`unexpected worker id "${cid}"`);
  return setPort(FIRST_PORT + worker);
}

/** Sets the port the app's WebDriver server will listen on, and returns it.
 * The `wdio session` launcher (session.ts) picks one clear of the workers'. */
export function setPort(next: number): number {
  state.port = next;
  return state.port;
}

function exited(child: ChildProcess): boolean {
  return child.exitCode !== null || child.signalCode !== null;
}

function running(child: ChildProcess | undefined): child is ChildProcess {
  return child !== undefined && !exited(child);
}

/**
 * An app from an earlier run that was interrupted (Ctrl+C, a crash) before
 * `afterSession` ended it can still hold this worker's WebDriver port, and the
 * new app would then fail to bind it. Clearing the port first keeps repeated or
 * interrupted runs self-healing.
 */
function clearPort(taken: number) {
  let pids: string[];
  try {
    if (process.platform === "linux") {
      const out = execFileSync("ss", ["-ltnp", `sport = :${taken}`], { encoding: "utf-8" });
      pids = [...out.matchAll(/pid=(\d+)/g)].map((match) => match[1]);
    } else if (process.platform === "darwin") {
      const out = execFileSync("lsof", ["-t", `-iTCP:${taken}`, "-sTCP:LISTEN"], {
        encoding: "utf-8",
      });
      pids = out.split(/\s+/).filter(Boolean);
    } else if (process.platform === "win32") {
      // Proto, local address, foreign address, state, PID. A listening row's
      // foreign address is a zero one; the state's name is in the system's
      // language.
      const out = execFileSync("netstat", ["-ano", "-p", "TCP"], { encoding: "utf-8" });
      pids = out
        .split(/\r?\n/)
        .map((line) => line.trim().split(/\s+/))
        .filter(([, local, foreign]) => local?.endsWith(`:${taken}`) && /:0$/.test(foreign ?? ""))
        .map((columns) => columns[columns.length - 1])
        .filter((pid) => pid !== "0");
    } else {
      return;
    }
  } catch {
    // ss or lsof unavailable, or no matching socket: nothing to clean up
    return;
  }
  for (const pid of pids) {
    try {
      process.kill(Number(pid), "SIGKILL");
    } catch {
      // already gone
    }
  }
}

/** The app's own environment. On macOS that includes the sandbox's HOME
 * (support/sandbox.ts), which only the app gets; a launch without one would use
 * the developer's real Application Support folder, so it refuses. */
function appEnv(): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { ...process.env, TAURI_WEBDRIVER_PORT: String(state.port) };
  if (process.platform === "darwin") {
    const home = process.env.HOPLODEX_E2E_HOME;
    if (!home) throw new Error("HOPLODEX_E2E_HOME is unset: the app would see the real home");
    env.HOME = home;
    env.CFFIXED_USER_HOME = home;
  }
  return env;
}

/** Starts the built binary directly, with this process's environment (the
 * default launcher). Its standard error is piped, for the crash check. */
export const binaryLauncher: Launcher = {
  start: () =>
    spawn(application, [], {
      env: appEnv(),
      stdio: ["ignore", "inherit", "pipe"],
    }),
};

/** Starts the built binary as {@link binaryLauncher} does, but apart from
 * this run, in a session of its own with its output in the file `log`, so it
 * can outlive the run ({@link leaveAppRunning}): no hang-up when the terminal
 * running the tests closes, and no write to a pipe nobody reads. The crash
 * check doesn't see it: the run after it reads the log ({@link crashLinesIn}).
 * For the macOS VM's log out check (`e2e/vm/session-check.e2e.ts`), which
 * leaves the app for loginwindow to quit. */
export function detachedLauncher(log: string): Launcher {
  return {
    start: () => {
      const out = fs.openSync(log, "a");
      try {
        return spawn(application, [], {
          env: appEnv(),
          detached: true,
          stdio: ["ignore", out, out],
        });
      } finally {
        fs.closeSync(out);
      }
    },
  };
}

/**
 * What a process that aborts or crashes writes to standard error. The app's
 * WebKit processes on Linux share the app's; HoploDex's helpers don't
 * (theirs is discarded). docs/development/e2e.md says what each OS checks.
 */
const CRASH_LINES = [
  // The app's own handler of a fatal signal (platform/core_dumps.rs, Linux).
  /ending without a core dump \(#166\)/,
  // A panic, which aborts: the app's hook (logging.rs) or, in a debug build, Rust's.
  /^\[PANIC\] /,
  /^thread '.*' panicked at /,
  /Segmentation fault/,
  // glibc's heap checks, assertions and fortify.
  /^(malloc|calloc|realloc|free|munmap_chunk|mremap_chunk|malloc_consolidate|int_malloc|_int_memalign|tcache_thread_shutdown)\(\): /,
  /^(double free or corruption|corrupted (size vs\. prev_size|double-linked list))/,
  /^Fatal glibc error: |malloc\.c:\d+: .*Assertion .* failed/,
  /\*\*\* (stack smashing|buffer overflow) detected \*\*\*/,
  // macOS's libmalloc.
  /\bmalloc: (\*\*\* error|Heap corruption detected|double free)/,
];

const isCrashLine = (line: string) => CRASH_LINES.some((crash) => crash.test(line));

/** The crash lines in `text`, the log of an app {@link detachedLauncher} started. */
export function crashLinesIn(text: string): string[] {
  return text.split("\n").filter(isCrashLine);
}

/**
 * The crash check (#166 follow-up), for an app whose standard error is piped
 * (the binary's; the Flatpak's goes to its log). It passes that on to this
 * worker's, and records each crash line, and the app ending any other way
 * than a clean quit (exit code 0) or `killApp()`'s SIGKILL: a fault or an
 * abort ends it with a signal, an exit status of 128 plus the signal (the
 * handler above) or, on Windows, a status such as 0xc0000005.
 */
function watchForCrashes(child: ChildProcess) {
  if (!child.stderr) return;
  createInterface({ input: child.stderr }).on("line", (line) => {
    process.stderr.write(`${line}\n`);
    if (isCrashLine(line)) state.crashes.push(line);
  });
  child.once("exit", (code, signal) => {
    if (code === 0 || (signal === "SIGKILL" && state.killed.has(child))) return;
    const how =
      code === null ? `signal ${signal}` : `exit code ${code} (0x${(code >>> 0).toString(16)})`;
    state.crashes.push(`the app ended on its own with ${how}`);
  });
}

/** What the crash check has seen since the last call. */
export function takeCrashes(): string[] {
  return state.crashes.splice(0);
}

/**
 * Fails the worker's spec file if the crash check saw anything, naming it.
 * It works through the worker's exit status, which `afterSession` can still
 * change: WebdriverIO only logs what a hook throws, and the last app is
 * ended, and can still crash, after the tests have been counted.
 */
export function failOnCrashes() {
  const crashes = takeCrashes();
  if (crashes.length === 0) return;
  console.error(
    "E2E crash check: a process of the app aborted or crashed, so this spec file fails " +
      `(docs/development/e2e.md). It saw:\n  ${crashes.join("\n  ")}`,
  );
  // The runner ends the worker with `process.exit(0)` after passing tests.
  process.once("exit", () => {
    process.exitCode = 1;
  });
}

/** The launcher a launch without one uses: the one this worker last used, so
 * a relaunch starts the app the way the first launch did; else the Flatpak's
 * under HOPLODEX_E2E_FLATPAK=1 (011 research.md §16), else the binary. */
function defaultLauncher(): Launcher {
  return state.launcher ?? (flatpakMode() ? flatpakLauncher() : binaryLauncher);
}

/**
 * Launches the app with `launcher` (by default the one this worker last used,
 * else the binary, or the Flatpak's under HOPLODEX_E2E_FLATPAK=1) and this
 * process's environment (the sandbox, the worker's display and the per-spec
 * settings `wdio.conf.ts` sets), and waits until its WebDriver server says it
 * is ready on the worker's port: it answers `/status` as soon as it listens,
 * but says `ready` only once the page has loaded (the vendored plugin's #77
 * patch). A session's first script sent before that could wait out the whole
 * script timeout on macOS.
 */
export async function launchApp(launcher: Launcher = defaultLauncher(), timeout = 30000) {
  if (running(state.app)) throw new Error("the app is already running");
  clearPort(state.port);
  const child = launcher.start(state.port);
  watchForCrashes(child);
  state.app = child;
  state.launcher = launcher;
  const deadline = Date.now() + timeout;
  for (;;) {
    if (exited(child)) {
      throw new Error(`the app exited at launch (${child.exitCode ?? child.signalCode})`);
    }
    try {
      const status = await fetch(`http://127.0.0.1:${state.port}/status`);
      if (status.ok) {
        const body = (await status.json()) as { value?: { ready?: boolean } };
        if (body.value?.ready === true) return;
      }
    } catch {
      // not listening yet
    }
    if (Date.now() > deadline)
      throw new Error("the app's WebDriver server never said it was ready");
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
}

/** The process id of this worker's app, so a capture of the screen finds this
 * worker's window and not another worker's (#88). */
export function appPid(): number {
  const child = state.app;
  if (!running(child) || child.pid === undefined) throw new Error("the app isn't running");
  return child.pid;
}

/** Waits for the app's process to end, failing after `timeout` ms. */
export async function waitForAppToQuit(timeout = 15000) {
  const child = state.app;
  if (!running(child)) return;
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("the app never quit")), timeout);
    child.once("exit", () => {
      clearTimeout(timer);
      resolve();
    });
  });
}

/**
 * The WebKit processes (web, network) the app at `pid` started on Linux, with
 * the bwrap sandboxes they run in, each process before the sandbox it runs in.
 * HoploDex's own helpers aren't among them.
 */
function webKitProcessesOf(pid: number): number[] {
  const parent = new Map<number, number>();
  const name = new Map<number, string>();
  for (const entry of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(entry)) continue;
    let stat: string;
    try {
      stat = fs.readFileSync(`/proc/${entry}/stat`, "utf-8");
    } catch {
      continue; // ended meanwhile
    }
    // "<pid> (<name>) <state> <ppid> ...", and the name may hold ") ".
    const close = stat.lastIndexOf(")");
    name.set(Number(entry), stat.slice(stat.indexOf("(") + 1, close));
    parent.set(Number(entry), Number(stat.slice(close + 2).split(" ")[1]));
  }
  // Both walks are bounded: a pid reused while /proc was read could make the
  // parents it lists loop.
  const isAppDescendant = (child: number) => {
    let up = parent.get(child);
    for (let steps = 0; up !== undefined && up > 0 && steps < parent.size; steps++) {
      if (up === pid) return true;
      up = parent.get(up);
    }
    return false;
  };
  const web = [...name.keys()].filter(
    (p) => name.get(p)!.startsWith("WebKit") && isAppDescendant(p),
  );
  const sandboxes = new Set<number>();
  for (const p of web) {
    let up = parent.get(p)!;
    while (name.get(up) === "bwrap" && !sandboxes.has(up)) {
      sandboxes.add(up);
      up = parent.get(up)!;
    }
  }
  return [...web, ...sandboxes];
}

/**
 * Kills the app at once, with SIGKILL, so it runs no exit handler: a
 * faithful crash. A test of what a clean exit leaves behind uses the app's
 * own quit, or e2e/scripts/quit-cleanup.py.
 *
 * On Linux it first freezes the app, so it starts nothing more, and kills its
 * WebKit processes. Left behind, each would exit on its own, and WebKitGTK
 * 2.52's web process could abort doing that, a WebKitGTK bug fixed upstream
 * (#166). HoploDex's own helpers are left to see their parent die, as after a
 * crash.
 */
export async function killApp() {
  const child = state.app;
  const launcher = state.launcher;
  state.app = undefined;
  if (running(child)) {
    const exited = new Promise((resolve) => child.once("exit", resolve));
    if (process.platform === "linux" && child.pid !== undefined) {
      child.kill("SIGSTOP");
      for (const pid of webKitProcessesOf(child.pid)) {
        try {
          process.kill(pid, "SIGKILL");
        } catch {
          // already gone
        }
      }
    }
    state.killed.add(child);
    child.kill("SIGKILL");
    await exited;
  }
  // The crash check reads what is left, also of an app that had ended by
  // itself. A process the app left behind can hold the pipe open, so the
  // wait is bounded.
  const stderr = child?.stderr;
  if (stderr && !stderr.closed) {
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, 2000);
      stderr.once("close", () => {
        clearTimeout(timer);
        resolve();
      });
    });
  }
  await launcher?.afterKill?.();
}

/** Lets the app outlive this run: the session's end no longer kills it, and
 * this process doesn't wait for it. Only for an app started by
 * {@link detachedLauncher}, whose output doesn't come here. */
export function leaveAppRunning() {
  state.app?.unref();
  state.app = undefined;
}

/**
 * Ends the app (killing it if it is still running) and starts it again
 * against the same sandbox, display and port, with a new WebDriver session
 * on it. It is started the way the last launch was, or with `launcher`.
 */
export async function relaunchApp(launcher: Launcher | undefined = state.launcher) {
  await killApp();
  await launchApp(launcher);
  // The old session's delete fails, since the new app never knew it, and
  // WebdriverIO only warns about that.
  await browser.reloadSession();
}
