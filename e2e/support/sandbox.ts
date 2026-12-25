import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { repoRoot, seedBinary } from "./build";

/**
 * The throwaway sandbox every E2E app runs in, shared by the test runner
 * (wdio.conf.ts, one sandbox per spec file) and the `wdio session` launcher
 * (e2e/session.ts), so the two isolate identically (constitution 1.2.0,
 * 003 research.md §21). Nothing here reads or writes the developer's real
 * databases, config directory or keyring; docs/development/test-isolation.md
 * says what that covers.
 *
 * The functions set variables on this process's environment, which the app,
 * launched from here (support/app.ts), inherits.
 */

/**
 * The current sandbox's directory. It lives on `globalThis`, not in a module
 * variable, for the reason support/app.ts gives: WebdriverIO loads
 * `wdio.conf.ts` apart from the spec files, so this module is evaluated twice
 * in a worker, and a spec that reseeds (`locking`) must see the sandbox the config's
 * copy made.
 */
interface SandboxState {
  dir: string | undefined;
  /** A folder outside the sandbox the seed was made in (see
   * {@link seedCollection}'s `seedDir`), emptied when the sandbox goes. */
  seedDir?: string;
}
/** The name every sandbox directory starts with, in the system's temp folder
 * (`fs.mkdtempSync` adds six random letters and digits). */
export const SANDBOX_PREFIX = "hoplodex-e2e-";

/** The file the harness writes into a sandbox when it makes it: the process
 * id of the process that owns it. Only a directory that has one is a
 * sandbox for {@link sweepStaleSandboxes}; the prefix alone is not enough
 * (`document-preview` writes plain files named `hoplodex-e2e-screen-<pid>.png` into the same
 * folder). {@link removeSandbox} deletes it last. */
export const OWNER_MARKER = ".hoplodex-e2e-owner";

const stateKey = Symbol.for("io.github.exodious.HoploDex.e2e.sandbox");
const globals = globalThis as { [stateKey]?: SandboxState };
const state: SandboxState = (globals[stateKey] ??= { dir: undefined });

/** The current sandbox's directory, if there is one. */
export function sandboxPath(): string | undefined {
  return state.dir;
}

/** Where the documents folder, and so the suggested location for a new
 * database, points during a session (003 research.md §19). */
function writeUserDirs(configDir: string, documents: string) {
  fs.mkdirSync(configDir, { recursive: true });
  fs.writeFileSync(path.join(configDir, "user-dirs.dirs"), `XDG_DOCUMENTS_DIR="${documents}"\n`);
}

/**
 * Mesa's shader cache on Linux, kept across sandboxes and runs (in
 * node_modules, which the dev container keeps in a volume). Rendering in
 * software (the dev container's Xvfb has no GPU), Mesa compiles the shader
 * for a dialog's box-shadow the first time one is drawn: about a second in
 * which the window paints nothing, so `settle()` waits it out. With each
 * sandbox's own empty cache, every spec paid it again (#102). It holds
 * compiled shaders, nothing of the app's or the developer's.
 */
export const SHADER_CACHE = path.join(repoRoot, "node_modules", ".cache", "hoplodex-e2e-shaders");

/** Where the store shots' sandbox is (011 FR-017): the chooser shows the
 * path of the databases, so it is the same one on every run. Not under
 * {@link SANDBOX_PREFIX} with six random characters, so a sweep leaves it to
 * the run that owns it. */
export const STORE_SHOTS_SANDBOX = "/tmp/hoplodex-store-shots";

function makeSandbox(): string {
  return fs.mkdtempSync(path.join(os.tmpdir(), SANDBOX_PREFIX));
}

/** Where the VMs' session check (`e2e/vm/session-check.e2e.ts`,
 * `scripts/tart-vm.sh session-check` and `scripts/proxmox-vm.sh
 * session-check`) keeps its sandbox from the run that leaves the app to a real
 * log out or shutdown to the run after the user is back: in the user's home,
 * since macOS empties the temp folder at boot. */
export const SESSION_CHECK_SANDBOX = path.join(os.homedir(), ".hoplodex-session-check");

/** The session check's runs, as HOPLODEX_E2E_SESSION_CHECK names them: a real
 * screen lock or sleep, which the run sees through to the unlock, a real log
 * out or shutdown, which ends the run, and the run that checks what the app
 * kept once the user is back. */
export const SESSION_CHECK_RUNS = [
  "lock",
  "sleep",
  "logout",
  "shutdown",
  "after-logout",
  "after-shutdown",
] as const;
export type SessionCheckRun = (typeof SESSION_CHECK_RUNS)[number];

/** This session check run, from HOPLODEX_E2E_SESSION_CHECK, which only the
 * VMs' `session-check` scripts set: it locks or ends the whole session, so it
 * never runs by itself. */
export function sessionCheckRun(): SessionCheckRun {
  const run = process.env.HOPLODEX_E2E_SESSION_CHECK;
  if (!SESSION_CHECK_RUNS.includes(run as SessionCheckRun)) {
    throw new Error(
      `HOPLODEX_E2E_SESSION_CHECK is "${run ?? ""}", not one of ${SESSION_CHECK_RUNS.join(", ")}: ` +
        "the session check runs only through scripts/tart-vm.sh or scripts/proxmox-vm.sh session-check, in a test VM",
    );
  }
  return run as SessionCheckRun;
}

/**
 * A sandbox at the fixed path `dir`: one an earlier run left is removed first,
 * or with `reuse` kept, with its databases and settings, but only a directory
 * holding an owner marker (a plain file) whose process has ended; anything
 * else there, or a run still in progress, is an error and nothing is removed.
 * A marker written before this boot names a process that has ended, whatever
 * now runs under its id (the session check keeps its sandbox across a
 * shutdown and restart of the VM).
 */
function makeFixedSandbox(dir: string, reuse = false): string {
  if (!path.isAbsolute(dir)) throw new Error(`${dir} is not an absolute path`);
  if (fs.existsSync(dir)) {
    const owner = ownerOf(dir);
    if (owner === undefined) {
      throw new Error(`${dir} exists and is not an E2E sandbox (no owner marker); not removing it`);
    }
    const bootedAt = Date.now() - os.uptime() * 1000;
    const marked = fs.statSync(path.join(dir, OWNER_MARKER)).mtimeMs;
    if (owner !== process.pid && marked >= bootedAt && processRunning(owner)) {
      throw new Error(`${dir} belongs to the running process ${owner}; wait for it to end`);
    }
    if (reuse) return dir;
    fs.rmSync(dir, { recursive: true, force: true });
  } else if (reuse) {
    throw new Error(`${dir} isn't there: no earlier run left a sandbox to go on with`);
  }
  fs.mkdirSync(dir);
  return dir;
}

/**
 * Points the app at a throwaway data, config, cache and documents directory
 * for this session, so each spec starts at a first run and E2E runs never
 * see the developer's real databases, their recent list or their Documents
 * folder (constitution 1.2.0, 003 research.md §21). A `user-dirs.dirs` in the
 * scratch config directory moves the documents folder into the sandbox too,
 * so even accepting the suggested location for a new database stays inside
 * it.
 *
 * Specs read HOPLODEX_E2E_DOCUMENTS to type locations inside the sandbox.
 * Returns the sandbox's directory.
 */
export function isolateAppData(options: { fixedDir?: string; reuse?: boolean } = {}): string {
  const root = options.fixedDir ? makeFixedSandbox(options.fixedDir, options.reuse) : makeSandbox();
  state.dir = root;
  // Says whose sandbox this is, so a later run can tell it from one still in
  // use and sweep it if this process never got to removeSandbox() (#111).
  fs.writeFileSync(path.join(root, OWNER_MARKER), `${process.pid}\n`);
  const [data, cache, config, documents] = ["data", "cache", "config", "documents"].map((name) => {
    const dir = path.join(root, name);
    fs.mkdirSync(dir, { recursive: true });
    return dir;
  });
  // An E2E build takes its config and cache directories (and the app
  // identifier's folder in each) and its documents folder from these, on
  // every platform, and won't start without them (src-tauri/src/app_dirs.rs):
  // Windows' known folders ignore APPDATA and the like (#27).
  process.env.HOPLODEX_E2E_CONFIG_HOME = config;
  process.env.HOPLODEX_E2E_CACHE_HOME = cache;
  process.env.HOPLODEX_E2E_DOCUMENTS = documents;
  // The E2E build's in-memory keyring is kept here between launches, so a
  // remembered passphrase outlives a relaunch (003 research.md §10).
  process.env.HOPLODEX_E2E_KEYRING_FILE = path.join(root, "keyring.json");
  // An E2E build never hands an opened document to the OS, which would start
  // a real viewer: it writes the copy's path here instead (open_document, #27).
  process.env.HOPLODEX_E2E_OPENED_LOG = path.join(root, "opened.log");
  // Nor can a WebDriver click the native confirmation that comes before it
  // (007 research.md §16): an E2E build appends each request's title here and
  // answers from HOPLODEX_E2E_CONSENT, set per session below.
  process.env.HOPLODEX_E2E_CONSENT_LOG = path.join(root, "consent.log");
  // Nor can it type into the native passphrase dialog (amended 2026-11-04 to
  // 003 FR-007): an E2E build answers it from this queue, which the specs
  // fill (ui.ts, `answerPassphrase`), and logs each prompt here.
  process.env.HOPLODEX_E2E_PASSPHRASES = path.join(root, "passphrases.queue");
  process.env.HOPLODEX_E2E_PASSPHRASE_LOG = path.join(root, "passphrase.log");
  // Nor can it pick in the native file and folder choosers Rust opens (the
  // import's, the export's and the databases' and backups' folders, code
  // scanning alerts paths/cwe-73): an E2E build
  // answers them from this queue, which the specs fill (ui.ts, `answerChooser`).
  process.env.HOPLODEX_E2E_CHOOSER = path.join(root, "chooser.queue");
  // Nor does a test machine mount a network share: an E2E build takes a folder
  // under this one to be on one, so an export there asks first.
  process.env.HOPLODEX_E2E_NETWORK_FOLDER = path.join(root, "network-share");
  // The troubleshooting log stays off, so no run gets its notice on the chooser
  // or writes its file: the journeys that want it clear this and relaunch
  // (013 plan.md "Test Levels").
  process.env.HOPLODEX_LOG = "off";

  if (process.platform === "linux") {
    process.env.XDG_DATA_HOME = data;
    process.env.XDG_CACHE_HOME = cache;
    process.env.XDG_CONFIG_HOME = config;
    writeUserDirs(config, documents);
    fs.mkdirSync(SHADER_CACHE, { recursive: true });
    process.env.MESA_SHADER_CACHE_DIR = SHADER_CACHE;
  } else if (process.platform === "darwin") {
    // macOS ignores XDG_*: Tauri builds every directory (Application Support,
    // Caches, Documents) from HOME, so the app gets a home of its own inside
    // the sandbox (#28). Only the app: cargo, run from here, keeps the real one.
    const home = path.join(root, "home");
    const homeDocuments = path.join(home, "Documents");
    fs.mkdirSync(path.join(home, "Library", "Application Support"), { recursive: true });
    fs.mkdirSync(homeDocuments, { recursive: true });
    process.env.HOPLODEX_E2E_HOME = home;
    process.env.HOPLODEX_E2E_DOCUMENTS = homeDocuments;
  }
  return root;
}

/** The per-session settings a spec can change. `true` or a number turns the
 * setting on; whatever the developer's own environment holds never reaches
 * the app. */
export interface SessionSettings {
  /** How many seconds the idle lock's minute lasts. */
  idleMinuteSeconds?: number;
  /** How many seconds each phase of an upgrade (the backup before it, and the
   * upgrade itself) is held, so a screenshot can catch it (009 research.md
   * §14; an E2E build only). */
  upgradePhaseSeconds?: number;
}

/**
 * Sets the environment variables for a session's app settings from `settings`,
 * and clears the ones it doesn't turn on. Called once per session, after
 * `isolateAppData`.
 *
 * The native confirmation before a document goes to another app is answered
 * "Open in another app" unless a spec says otherwise: it sets
 * HOPLODEX_E2E_CONSENT (`open` or `cancel`) itself and calls relaunchApp(),
 * which launches with what it set, and puts `open` back when it is done.
 */
export function applySessionSettings(settings: SessionSettings = {}) {
  delete process.env.HOPLODEX_E2E_SEED_PASSPHRASE;
  // PDF preview is on; a spec that wants it off (a viewer that can't be used
  // safely, 007 FR-003a) sets HOPLODEX_E2E_PDF_PREVIEW=off and relaunches.
  delete process.env.HOPLODEX_E2E_PDF_PREVIEW;
  process.env.HOPLODEX_E2E_CONSENT = "open";
  // The queue answers the passphrase dialog unless a spec shows the real one
  // (HOPLODEX_E2E_PASSPHRASE_DIALOG=native, the real-input spec).
  delete process.env.HOPLODEX_E2E_PASSPHRASE_DIALOG;
  if (settings.idleMinuteSeconds !== undefined) {
    process.env.HOPLODEX_E2E_IDLE_MINUTE_SECONDS = String(settings.idleMinuteSeconds);
  } else {
    delete process.env.HOPLODEX_E2E_IDLE_MINUTE_SECONDS;
  }
  if (settings.upgradePhaseSeconds !== undefined) {
    process.env.HOPLODEX_E2E_UPGRADE_PHASE_SECONDS = String(settings.upgradePhaseSeconds);
  } else {
    delete process.env.HOPLODEX_E2E_UPGRADE_PHASE_SECONDS;
  }
}

/** The database 0.1.0 made, kept in the repository (009 research.md §12),
 * which the upgrade journeys copy. */
export const RELEASE_FIXTURE_0_1_0 = path.join(
  repoRoot,
  "src-tauri",
  "tests",
  "fixtures",
  "releases",
  "0.1.0.hoplodex",
);

/** The SHA-256 of the file at `file`, in hex. */
export function sha256Of(file: string): string {
  return createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

/**
 * Copies the stored 0.1.0 database (`source`, by default
 * {@link RELEASE_FIXTURE_0_1_0}) into `folder`, which must be inside the
 * current sandbox, as `<name>.hoplodex` (009 US3), and returns the copy's path
 * and SHA-256. The folder is made if it isn't there. Nothing is read from or
 * written outside the sandbox but the source, and an existing file at the
 * name is never replaced.
 */
export function copyReleaseFixture(
  folder: string,
  name: string,
  source: string = RELEASE_FIXTURE_0_1_0,
): { path: string; sha256: string } {
  if (!state.dir) throw new Error("copyReleaseFixture() needs isolateAppData() first");
  if (name === "" || name !== path.basename(name) || name === "." || name === "..") {
    throw new Error(`"${name}" is not a plain file name`);
  }
  const inside = path.relative(state.dir, path.resolve(folder));
  if (inside.startsWith("..") || path.isAbsolute(inside)) {
    throw new Error(`${folder} is not inside the sandbox`);
  }
  fs.mkdirSync(folder, { recursive: true });
  const target = path.join(folder, `${name}.hoplodex`);
  fs.copyFileSync(source, target, fs.constants.COPYFILE_EXCL);
  return { path: target, sha256: sha256Of(target) };
}

/** Runs the human-testing seed `buildApp` built. */
function runSeed(args: string[], stdio: "inherit" | "pipe") {
  return spawnSync(seedBinary, args, {
    cwd: repoRoot,
    stdio: ["ignore", stdio, "inherit"],
    encoding: "utf-8",
  });
}

/**
 * Seeds the human-testing databases for the screenshot walk in
 * e2e/screenshots/ and for 007's preview spec, which want a realistic collection rather than an empty
 * one. The seed writes only into a directory it creates, so it gets a new
 * `seed` folder inside the sandbox, with its databases, backups and a
 * `machine.json` whose recent list names them. The app's config directory
 * then moves there, keeping the sandbox's documents folder, and the specs
 * read the seed's fixed passphrase from HOPLODEX_E2E_SEED_PASSPHRASE.
 * Returns that passphrase.
 *
 * Shared collection's pending changes are kept by this build; with
 * `pendingFrom` they were kept by that version of HoploDex, in a form this
 * build can't resume (008 FR-016). With `fixedTimes` the seed stamps its
 * backups, last open and documents so the screens read the same on any day
 * (the store shots, 011 FR-017). With `seedDir` the seed is made in that
 * existing, empty folder instead of the sandbox's `seed` (the store shots'
 * chooser shows its path); it is emptied again by {@link removeSandbox}.
 */
export function seedCollection(
  options: {
    pendingFrom?: string;
    fixedTimes?: boolean;
    seedDir?: string;
    showcase?: boolean;
    /** `false` skips "Linked collection", most of the seed's time. */
    linked?: boolean;
  } = {},
): string {
  if (!state.dir) throw new Error("seedCollection() needs isolateAppData() first");
  const dir = options.seedDir
    ? prepareMountedFolder(options.seedDir)
    : path.join(state.dir, "seed");
  if (options.seedDir) state.seedDir = dir;
  const seedArgs = ["--dir", dir];
  if (options.pendingFrom) seedArgs.push("--pending-from", options.pendingFrom);
  if (options.linked === false) seedArgs.push("--no-linked");
  if (options.fixedTimes) seedArgs.push("--fixed-times");
  if (options.showcase) seedArgs.push("--showcase");
  if (runSeed(seedArgs, "inherit").status !== 0) {
    throw new Error("seeding the screenshot collection failed");
  }
  const printed = runSeed(["--print-passphrase"], "pipe");
  if (printed.status !== 0) throw new Error("reading the seed's passphrase failed");
  const passphrase = printed.stdout.trim();
  process.env.HOPLODEX_E2E_SEED_PASSPHRASE = passphrase;

  process.env.HOPLODEX_E2E_CONFIG_HOME = path.join(dir, "config");
  return passphrase;
}

/** The marker `examples/support/sandbox.rs` leaves in a folder it seeded. */
const SEED_MARKER = ".hoplodex-sandbox";

/**
 * `dir`, an existing folder that something mounted for this run (a tmpfs:
 * `scripts/dev-container.sh --store-shots`), made ready for a seed: empty, or
 * holding only what an earlier seed made (it has the seed's marker), which is
 * removed. Nothing else is ever removed, and a folder that isn't there is an
 * error, so the seed is never made in (or the sandbox's removal run on) a real
 * folder by accident.
 */
function prepareMountedFolder(dir: string): string {
  if (!path.isAbsolute(dir) || !fs.existsSync(dir) || !fs.statSync(dir).isDirectory()) {
    throw new Error(
      `${dir} is not a folder here: run through \`scripts/dev-container.sh --store-shots\``,
    );
  }
  const entries = fs.readdirSync(dir);
  if (entries.length > 0 && !entries.includes(SEED_MARKER)) {
    throw new Error(`${dir} is not empty and was not made by the seed; not touching it`);
  }
  emptyFolder(dir);
  return dir;
}

/** Removes what is in `dir`, leaving `dir` itself (it may be a mount point). */
function emptyFolder(dir: string) {
  for (const name of fs.readdirSync(dir))
    fs.rmSync(path.join(dir, name), { recursive: true, force: true });
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Removes the directory `root`, retrying for up to `timeoutMs` ms, and
 * returns whether it is gone. The app's processes may still be shutting down
 * (on Windows, WebView2's browser process keeps its user data folder open for
 * a moment after the app that started it is gone, and `rmSync` then throws
 * EPERM or EBUSY rather than returning), and write cache files as they go.
 *
 * The owner marker goes last, so a directory that can't be removed yet is
 * still one a later run knows to sweep (it is put back if the final step
 * fails after it went).
 */
async function removeDirectory(root: string, timeoutMs: number): Promise<boolean> {
  const marker = path.join(root, OWNER_MARKER);
  const deadline = Date.now() + timeoutMs;
  let lastError: unknown;
  for (let delay = 50; ; delay = Math.min(delay * 2, 1000)) {
    try {
      if (!fs.existsSync(root)) return true;
      for (const name of fs.readdirSync(root)) {
        if (name !== OWNER_MARKER)
          fs.rmSync(path.join(root, name), { recursive: true, force: true });
      }
      fs.rmSync(marker, { force: true });
      try {
        fs.rmdirSync(root);
      } catch (error) {
        if (!fs.existsSync(marker) && fs.existsSync(root)) {
          fs.writeFileSync(marker, `${process.pid}\n`);
        }
        throw error;
      }
      return true;
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "ENOENT") return true;
      lastError = error;
    }
    if (Date.now() >= deadline) break;
    await sleep(delay);
  }
  console.warn(
    `Could not remove the E2E sandbox ${root} after ${timeoutMs} ms; the next run will sweep it ` +
      `once this process has exited (${lastError instanceof Error ? lastError.message : lastError})`,
  );
  return false;
}

/** How long {@link removeSandbox} keeps trying. A tree-killed app's
 * WebView2 releases its folder within a second; this is for a slow disk or a
 * virus scanner, and it is only spent when something holds the folder. */
const REMOVE_TIMEOUT_MS = 30_000;

/** Removes the sandbox. It tries again for up to 30 s, and logs a sandbox it
 * could not remove rather than dropping it silently. */
export async function removeSandbox() {
  const seedDir = state.seedDir;
  state.seedDir = undefined;
  if (seedDir && fs.existsSync(path.join(seedDir, SEED_MARKER))) emptyFolder(seedDir);
  const root = state.dir;
  if (!root) return;
  state.dir = undefined;
  await removeDirectory(root, REMOVE_TIMEOUT_MS);
}

/** Whether a process with this id is running. Not being allowed to signal it
 * (EPERM) means it is. */
export function processRunning(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code !== "ESRCH";
  }
}

/** The owner marker's process id, or undefined if `dir` has no readable one. */
function ownerOf(dir: string): number | undefined {
  try {
    const marker = path.join(dir, OWNER_MARKER);
    if (!fs.lstatSync(marker).isFile()) return undefined;
    const text = fs.readFileSync(marker, "utf-8").trim();
    return /^\d{1,10}$/.test(text) && Number(text) > 0 ? Number(text) : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The sandboxes in `parent` that an earlier run left behind: a real
 * directory (not a link) directly in it, named {@link SANDBOX_PREFIX} and six
 * letters or digits, that holds an owner marker (a plain file) whose process
 * is no longer running. Anything else is not ours and is never listed: a
 * file, a folder without a marker, a sandbox whose owner still runs (another
 * worker of this run, a `npm run session` or another run entirely), and one
 * this process owns.
 */
export function findStaleSandboxes(
  parent: string = os.tmpdir(),
  isRunning: (pid: number) => boolean = processRunning,
): string[] {
  const name = new RegExp(`^${SANDBOX_PREFIX}[A-Za-z0-9]{6}$`);
  const stale: string[] = [];
  for (const entry of fs.readdirSync(parent, { withFileTypes: true })) {
    if (!entry.isDirectory() || !name.test(entry.name)) continue;
    const dir = path.join(parent, entry.name);
    const owner = ownerOf(dir);
    if (owner === undefined || owner === process.pid || isRunning(owner)) continue;
    stale.push(dir);
  }
  return stale;
}

/**
 * Removes the sandboxes earlier, interrupted runs left in the system's temp
 * folder (a Ctrl+C, a crashed worker or a closed session never reaches
 * {@link removeSandbox}), at the start of a run (#111). It logs each one it
 * removes and each one it could not (something still holds it); it never
 * throws, so a run isn't stopped by an old folder. Safe beside other runs:
 * see {@link findStaleSandboxes}.
 */
export async function sweepStaleSandboxes(
  parent: string = os.tmpdir(),
  isRunning: (pid: number) => boolean = processRunning,
  timeoutMs = 5000,
): Promise<{ removed: string[]; kept: string[] }> {
  const removed: string[] = [];
  const kept: string[] = [];
  let stale: string[] = [];
  try {
    stale = findStaleSandboxes(parent, isRunning);
  } catch (error) {
    console.warn(`Could not look for old E2E sandboxes in ${parent}: ${String(error)}`);
  }
  for (const dir of stale) {
    ((await removeDirectory(dir, timeoutMs)) ? removed : kept).push(dir);
  }
  if (removed.length > 0) {
    console.log(`Removed ${removed.length} E2E sandbox(es) an earlier run left behind.`);
  }
  return { removed, kept };
}
