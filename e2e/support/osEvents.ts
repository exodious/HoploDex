import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

/**
 * The OS's notices on Linux, from python-dbusmock stand-ins on private buses
 * (011 research.md §6, §16): logind on a system bus, with a session whose
 * path its `GetSession("auto")` answers, and the two screen savers on a session
 * bus. The app's own listener
 * (src-tauri/src/platform/linux.rs) reads them as it reads a desktop's. The
 * Flatpak check (support/flatpak.ts) and the regular Linux E2E run of
 * `locking.e2e.ts` and `passphrase-dialog.e2e.ts` (wdio.conf.ts) start them,
 * and the real-keychain journey (support/keychain.ts) starts a real Secret
 * Service on its session bus.
 *
 * Isolation: the session bus is always one this module starts, with no service
 * activation but what the caller names, and the system bus is one it starts or
 * one the caller started (the Flatpak check's, env.sh's); every call here names
 * the bus's address, so nothing reaches the container's or the host's buses.
 * Imports nothing of the harness, so app.ts and flatpak.ts may import it.
 */

export interface Mock {
  /** The bus name it owns. */
  name: string;
  process: ChildProcess;
}

interface Bus {
  address: string;
  pid: number;
}

export interface OsEvents {
  /** Where the buses' configurations and sockets are. */
  dir: string;
  /** Where each stand-in's output goes (`standin-<name>.log`). */
  logDir: string;
  system: { address: string; pid: number | undefined };
  session: Bus;
  logind: Mock | undefined;
  screenSavers: Mock[];
}

const stateKey = Symbol.for("io.github.exodious.HoploDex.e2e.osEvents");
const globals = globalThis as { [stateKey]?: OsEvents };

/** The stand-ins `startOsEvents` started in this process. They live on
 * `globalThis`, for the reason support/app.ts gives. */
export function osEvents(): OsEvents {
  const run = globals[stateKey];
  if (!run) throw new Error("no OS-event stand-ins: startOsEvents() comes first");
  return run;
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Runs `gdbus` against the bus at `address`; throws on a failure. */
export function gdbus(address: string, args: string[]): string {
  const result = spawnSync("gdbus", ["call", "--address", address, ...args], { encoding: "utf-8" });
  if (result.status !== 0) {
    throw new Error(
      `gdbus ${args.join(" ")} failed: ${result.stderr.trim() || result.stdout.trim()}`,
    );
  }
  return result.stdout.trim();
}

export function nameHasOwner(address: string, name: string): boolean {
  try {
    return gdbus(address, [
      "--dest",
      "org.freedesktop.DBus",
      "--object-path",
      "/org/freedesktop/DBus",
      "--method",
      "org.freedesktop.DBus.NameHasOwner",
      name,
    ]).includes("true");
  } catch {
    return false;
  }
}

export interface MockSpec {
  bus: "system" | "session";
  address: string;
  name: string;
  /** A dbusmock template (a built-in name or the path of a template file), or
   * the object's path and interface. */
  template?: string;
  /** The template's parameters (`python3 -m dbusmock -p`). */
  parameters?: Record<string, string>;
  path?: string;
  iface?: string;
}

/** Starts a python-dbusmock stand-in owning `spec.name`, logging to `logDir`,
 * and waits until the bus says it does. */
export async function startMock(spec: MockSpec, logDir: string): Promise<Mock> {
  if (nameHasOwner(spec.address, spec.name)) {
    throw new Error(
      `${spec.name} already has an owner on the ${spec.bus} bus; stop the other stand-in first`,
    );
  }
  fs.mkdirSync(logDir, { recursive: true });
  const log = path.join(logDir, `standin-${spec.name}.log`);
  const fd = fs.openSync(log, "w");
  const args = [
    "-m",
    "dbusmock",
    spec.bus === "system" ? "--system" : "--session",
    ...(spec.template
      ? ["-t", spec.template]
      : [spec.name, spec.path as string, spec.iface as string]),
    ...(spec.parameters ? ["-p", JSON.stringify(spec.parameters)] : []),
  ];
  const env = { ...process.env };
  env[spec.bus === "system" ? "DBUS_SYSTEM_BUS_ADDRESS" : "DBUS_SESSION_BUS_ADDRESS"] =
    spec.address;
  const child = spawn("python3", args, { env, stdio: ["ignore", fd, fd] });
  fs.closeSync(fd);
  return waitForName(spec, child, log);
}

/** Waits until the bus says `child` owns `spec.name`; kills it and throws when it
 * exits first or never does. */
export async function waitForName(
  spec: Pick<MockSpec, "bus" | "address" | "name">,
  child: ChildProcess,
  log: string,
): Promise<Mock> {
  const deadline = Date.now() + 15000;
  for (;;) {
    if (child.exitCode !== null || child.signalCode !== null) {
      throw new Error(`the ${spec.name} stand-in exited at start; see ${log}`);
    }
    if (nameHasOwner(spec.address, spec.name)) return { name: spec.name, process: child };
    if (Date.now() > deadline) {
      child.kill("SIGKILL");
      throw new Error(`the ${spec.name} stand-in never took its name; see ${log}`);
    }
    await sleep(50);
  }
}

export async function stopMock(mock: Mock | undefined): Promise<void> {
  if (!mock) return;
  const child = mock.process;
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exited = new Promise<void>((resolve) => child.once("exit", () => resolve()));
  child.kill("SIGTERM");
  const timer = setTimeout(() => child.kill("SIGKILL"), 3000);
  await exited;
  clearTimeout(timer);
}

/**
 * A private bus of `type` in `dir`, open to everyone on it, with no service
 * activation but the session services named in `services` (files of
 * /usr/share/dbus-1/services, copied without their `SystemdService=`).
 */
function startBus(dir: string, type: "system" | "session", services: string[] = []): Bus {
  const servicedir = path.join(dir, `${type}-services`);
  fs.mkdirSync(servicedir, { recursive: true });
  for (const file of services) {
    const source = path.join("/usr/share/dbus-1/services", file);
    if (!fs.existsSync(source)) continue;
    const text = fs.readFileSync(source, "utf-8").replace(/^SystemdService=.*\n/m, "");
    fs.writeFileSync(path.join(servicedir, file), text);
  }
  const config = path.join(dir, `${type}.conf`);
  fs.writeFileSync(
    config,
    `<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
  "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>${type}</type>
  <listen>unix:path=${path.join(dir, `${type}_bus_socket`)}</listen>
  <servicedir>${servicedir}</servicedir>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
`,
  );
  // --print-address=1 and --print-pid=1, not the bare flags (#147, as env.sh).
  const result = spawnSync(
    "dbus-daemon",
    [`--config-file=${config}`, "--fork", "--print-address=1", "--print-pid=1"],
    { encoding: "utf-8" },
  );
  const [address, pid] = (result.stdout ?? "").split("\n");
  if (result.status !== 0 || !address || !/^\d+$/.test(pid ?? "")) {
    throw new Error(`could not start a private ${type} bus: ${result.stderr ?? result.error}`);
  }
  return { address, pid: Number(pid) };
}

export interface StartOsEventsOptions {
  /** A folder of the run's own for the buses; made if missing. */
  dir: string;
  /** Where the stand-ins' logs go. */
  logDir: string;
  /** A private system bus the caller already started (the Flatpak check's,
   * env.sh's); otherwise one is started here. */
  systemBus?: string;
  /** Session services the session bus may activate (the Flatpak check's two). */
  sessionServices?: string[];
  /** Start the screen-saver stand-ins (the default). */
  screenSavers?: boolean;
}

/**
 * Starts the buses and the stand-ins: logind on the system bus, with the
 * session the app listens to, and, unless told not to, both screen
 * savers on the session bus. Throws, having stopped what it started, when
 * any of it doesn't start.
 */
export async function startOsEvents(options: StartOsEventsOptions): Promise<OsEvents> {
  if (globals[stateKey]) throw new Error("the OS-event stand-ins are already started");
  if (!path.isAbsolute(options.dir)) throw new Error("the buses' folder must be absolute");
  fs.mkdirSync(options.dir, { recursive: true });
  const run: OsEvents = {
    dir: options.dir,
    logDir: options.logDir,
    system: { address: options.systemBus ?? "", pid: undefined },
    session: { address: "", pid: 0 },
    logind: undefined,
    screenSavers: [],
  };
  globals[stateKey] = run;
  try {
    if (!options.systemBus) run.system = startBus(options.dir, "system");
    run.session = startBus(options.dir, "session", options.sessionServices);
    run.logind = await startMock(
      {
        bus: "system",
        address: run.system.address,
        name: "org.freedesktop.login1",
        template: "logind",
      },
      run.logDir,
    );
    addLogindSession();
    if (options.screenSavers !== false) await startScreenSavers();
  } catch (error) {
    await stopOsEvents();
    throw error;
  }
  return run;
}

/** Stops the stand-ins and the buses started here, and forgets them. */
export async function stopOsEvents(): Promise<void> {
  const run = globals[stateKey];
  if (!run) return;
  delete globals[stateKey];
  await Promise.all([run.logind, ...run.screenSavers].map(stopMock));
  for (const pid of [run.session.pid, run.system.pid]) {
    if (!pid) continue;
    try {
      process.kill(pid, "SIGTERM");
    } catch {
      // already gone
    }
  }
}

/** The real Secret Service's launcher (scripts/flatpak/keyring-daemon.sh). */
const KEYRING_DAEMON = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../scripts/flatpak/keyring-daemon.sh",
);

/**
 * Starts a real Secret Service: a headless, unlocked gnome-keyring-daemon on the
 * private session bus at `address` only, with its data under `dataDir`
 * (scripts/flatpak/keyring-daemon.sh, which refuses the session bus of the
 * environment it was started from and starts the daemon with an empty
 * environment). Nothing here reaches another keyring: it is given that address and
 * no other. `guard` is the variable the script runs under: the Flatpak check's, or
 * the real-keychain journey's (support/keychain.ts).
 */
export async function startSecretService(options: {
  address: string;
  dataDir: string;
  logDir: string;
  guard: "HOPLODEX_FLATPAK_CHECK" | "HOPLODEX_E2E_KEYCHAIN";
}): Promise<Mock> {
  const name = "org.freedesktop.secrets";
  if (nameHasOwner(options.address, name)) {
    throw new Error(`${name} already has an owner on the private session bus`);
  }
  fs.mkdirSync(options.dataDir, { recursive: true });
  fs.mkdirSync(options.logDir, { recursive: true });
  const log = path.join(options.logDir, `standin-${name}.log`);
  const fd = fs.openSync(log, "w");
  const child = spawn(KEYRING_DAEMON, [options.address, options.dataDir], {
    env: { ...process.env, [options.guard]: "1" },
    stdio: ["ignore", fd, fd],
  });
  fs.closeSync(fd);
  return waitForName({ bus: "session", address: options.address, name }, child, log);
}

/** One entry of a keyring: its attributes and its secret. */
export interface KeyringEntry {
  attributes: Record<string, string>;
  secret: string;
}

/**
 * The entries under `service` in the Secret Service on the private session bus at
 * `address`, whose data is under `home`, read with `secret-tool search` against
 * that bus and no other (its environment is that address, the PATH and nothing
 * else, so it cannot find the container's own keyring).
 */
export function secretServiceEntries(
  address: string,
  home: string,
  service: string,
): KeyringEntry[] {
  // `secret-tool` prints an entry's secret on standard output and its attributes
  // on standard error, so the two are read together, in order.
  const result = spawnSync(
    "sh",
    [
      "-c",
      'exec secret-tool "$@" 2>&1',
      "secret-tool",
      "search",
      "--all",
      "--unlock",
      "service",
      service,
    ],
    {
      env: { PATH: process.env.PATH ?? "", HOME: home, DBUS_SESSION_BUS_ADDRESS: address },
      encoding: "utf-8",
      timeout: 20000,
    },
  );
  // `secret-tool search` prints nothing when nothing matches.
  const entries: KeyringEntry[] = [];
  let current: KeyringEntry | undefined;
  for (const line of (result.stdout ?? "").split("\n")) {
    if (line.startsWith("[/")) {
      current = { attributes: {}, secret: "" };
      entries.push(current);
    } else if (current && line.startsWith("secret = ")) {
      current.secret = line.slice("secret = ".length);
    } else if (current && line.startsWith("attribute.")) {
      const at = line.indexOf(" = ");
      if (at > 0) current.attributes[line.slice("attribute.".length, at)] = line.slice(at + 3);
    }
  }
  if (result.status !== 0 && result.status !== 1) {
    throw new Error(`secret-tool search failed (${result.status}): ${result.stdout}`);
  }
  return entries;
}

const SCREEN_SAVERS = [
  { name: "org.gnome.ScreenSaver", path: "/org/gnome/ScreenSaver" },
  // platform/linux.rs listens to either name.
  { name: "org.freedesktop.ScreenSaver", path: "/org/freedesktop/ScreenSaver" },
] as const;

/** Starts (again) the two screen-saver stand-ins; nothing when they run. */
export async function startScreenSavers(): Promise<void> {
  const run = osEvents();
  if (run.screenSavers.length > 0) return;
  for (const saver of SCREEN_SAVERS) {
    run.screenSavers.push(
      await startMock(
        {
          bus: "session",
          address: run.session.address,
          name: saver.name,
          path: saver.path,
          iface: saver.name,
        },
        run.logDir,
      ),
    );
  }
}

/** Stops the screen-saver stand-ins, so the next start of the app finds no
 * owner for either name (003 US6-4e, 011 US2-4). */
export async function stopScreenSavers(): Promise<void> {
  const run = osEvents();
  const savers = run.screenSavers.splice(0);
  await Promise.all(savers.map(stopMock));
}

const SYSTEM_LOGIND = [
  "--dest",
  "org.freedesktop.login1",
  "--object-path",
  "/org/freedesktop/login1",
] as const;

/** A session id as logind gives one, and its path: logind sends a session's
 * `Lock`, `Unlock` and `PropertiesChanged` from there, never from `session/auto`,
 * which it resolves only for calls made to it (systemd's `session_bus_path`). */
const SESSION_ID = "c1";
const SESSION_PATH = `/org/freedesktop/login1/session/${SESSION_ID}`;
const LOGIND_SESSION = ["--dest", "org.freedesktop.login1", "--object-path", SESSION_PATH];

const MOCK = "org.freedesktop.DBus.Mock";

/** `Manager.GetSession` as logind answers it: `auto` names the caller's session
 * ({@link SESSION_ID}, the only one), and a session that isn't there is an error.
 * dbusmock's own answers `session/<id>` for any id, `auto` included. */
const GET_SESSION = `p = "/org/freedesktop/login1/session/" + ("${SESSION_ID}" if args[0] == "auto" else args[0])
if p not in objects:
    raise dbus.exceptions.DBusException("No session " + args[0], name="org.freedesktop.login1.NoSuchSession")
ret = dbus.ObjectPath(p)`;

/** Gives the stand-in logind the session the app listens to, at its own path,
 * which `GetSession("auto")` answers (platform/linux.rs, 011 research.md §6). */
export function addLogindSession(): void {
  const address = osEvents().system.address;
  gdbus(address, [
    ...SYSTEM_LOGIND,
    "--method",
    `${MOCK}.AddSession`,
    SESSION_ID,
    "seat0",
    String(os.userInfo().uid),
    os.userInfo().username,
    "true",
  ]);
  // JSON's string escapes are GVariant text's, so gdbus reads the code as it is.
  gdbus(address, [
    ...SYSTEM_LOGIND,
    "--method",
    `${MOCK}.AddMethod`,
    "org.freedesktop.login1.Manager",
    "GetSession",
    "s",
    "o",
    JSON.stringify(GET_SESSION),
  ]);
}

/** Takes the session away again, so the next start of the app can't
 * read it: without it and without a screen saver, nothing tells the app the
 * screen locked and the setting shows as unavailable (011 US2-4, 011
 * research.md §6). {@link addLogindSession} puts it back. */
export function removeLogindSession(): void {
  gdbus(osEvents().system.address, [
    ...SYSTEM_LOGIND,
    "--method",
    `${MOCK}.RemoveObject`,
    SESSION_PATH,
  ]);
}

function emit(address: string, dest: string[], iface: string, signal: string, value: boolean) {
  gdbus(address, [...dest, "--method", `${MOCK}.EmitSignal`, iface, signal, "b", `[<${value}>]`]);
}

/** logind's `PrepareForSleep(starting)` (true: going to sleep; false: awake). */
export function emitPrepareForSleep(starting: boolean): void {
  emit(
    osEvents().system.address,
    [...SYSTEM_LOGIND],
    "org.freedesktop.login1.Manager",
    "PrepareForSleep",
    starting,
  );
}

/** logind's `PrepareForShutdown(starting)`. */
export function emitPrepareForShutdown(starting: boolean): void {
  emit(
    osEvents().system.address,
    [...SYSTEM_LOGIND],
    "org.freedesktop.login1.Manager",
    "PrepareForShutdown",
    starting,
  );
}

/** The logind session's `Lock` (true) or `Unlock` (false) signal. */
export function emitSessionLock(locked: boolean): void {
  gdbus(osEvents().system.address, [
    ...LOGIND_SESSION,
    "--method",
    `${MOCK}.EmitSignal`,
    "org.freedesktop.login1.Session",
    locked ? "Lock" : "Unlock",
    "",
    "[]",
  ]);
}

/** Sets the logind session's `LockedHint`, which the stand-in announces with
 * `PropertiesChanged`. */
export function setLockedHint(locked: boolean): void {
  gdbus(osEvents().system.address, [
    ...LOGIND_SESSION,
    "--method",
    `${MOCK}.UpdateProperties`,
    "org.freedesktop.login1.Session",
    `{'LockedHint': <${locked}>}`,
  ]);
}

/** The screen saver's `ActiveChanged(active)` (true: the screen locked), from
 * the stand-in for `name` (GNOME's by default; the app takes either). */
export function emitActiveChanged(
  active: boolean,
  name: (typeof SCREEN_SAVERS)[number]["name"] = "org.gnome.ScreenSaver",
): void {
  const saver = SCREEN_SAVERS.find((s) => s.name === name);
  if (!saver) throw new Error(`no such screen saver: ${name}`);
  emit(
    osEvents().session.address,
    ["--dest", saver.name, "--object-path", saver.path],
    saver.name,
    "ActiveChanged",
    active,
  );
}

export interface Inhibitor {
  what: string;
  who: string;
  why: string;
  mode: string;
}

/** logind's inhibitors that are still held. The stand-in's `Inhibit` keeps the
 * other end of each descriptor and drops the inhibitor once the app closes its
 * end, so this shows when the app has let go (011 research.md §6). */
export function inhibitors(): Inhibitor[] {
  const out = gdbus(osEvents().system.address, [
    ...SYSTEM_LOGIND,
    "--method",
    "org.freedesktop.login1.Manager.ListInhibitors",
  ]);
  return [
    ...out.matchAll(
      /\('((?:[^'\\]|\\.)*)', '((?:[^'\\]|\\.)*)', '((?:[^'\\]|\\.)*)', '((?:[^'\\]|\\.)*)', (?:uint32 )?\d+, (?:uint32 )?\d+\)/g,
    ),
  ].map(([, what, who, why, mode]) => ({ what, who, why, mode }));
}

/** Whether logind lists a delay inhibitor of HoploDex's for `what`: the stand-in
 * drops one when the app closes its end of the descriptor (011 research.md §6). */
export function holdsInhibitor(what: "sleep" | "shutdown"): boolean {
  return inhibitors().some((i) => i.who === "HoploDex" && i.what === what && i.mode === "delay");
}
