// @vitest-environment node
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { crashLinesIn, killApp, launchApp, setPort, takeCrashes, waitForAppToQuit } from "./app";

/** A process that names itself (its `/proc` name, as an exec would), starts
 * its children, logs "<pid> <name>" and stays up. Given a port, it answers the
 * harness's `/status`, ready once its whole tree has logged. */
const STAND_IN = `
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const http = require("node:http");
const [, script, tree, log, port] = process.argv;
const node = JSON.parse(tree);
process.title = node.name;
for (const child of node.children ?? []) {
  spawn(process.execPath, [script, JSON.stringify(child), log], { stdio: "ignore" });
}
fs.appendFileSync(log, process.pid + " " + node.name + "\\n");
const count = (n) => 1 + (n.children ?? []).reduce((sum, c) => sum + count(c), 0);
if (port) {
  http.createServer((_, res) => {
    const ready = fs.readFileSync(log, "utf-8").trim().split("\\n").length >= count(node);
    res.end(JSON.stringify({ value: { ready } }));
  }).listen(Number(port), "127.0.0.1");
}
setInterval(() => {}, 1 << 30);
`;

interface Tree {
  name: string;
  children?: Tree[];
}

/** The app's processes on Linux with WebKit's sandbox on, as `ps` shows them. */
const APP: Tree = {
  name: "hoplodex",
  children: [
    { name: "bwrap", children: [{ name: "bwrap", children: [{ name: "WebKitWebProcess" }] }] },
    { name: "WebKitNetworkProcess" },
    { name: "hoplodex" },
  ],
};

const size = (tree: Tree): number =>
  1 + (tree.children ?? []).reduce((sum, child) => sum + size(child), 0);

let dir: string;
const started: number[] = [];

function logged(log: string): { pid: number; name: string }[] {
  return fs
    .readFileSync(log, "utf-8")
    .trim()
    .split("\n")
    .map((line) => {
      const [pid, name] = line.split(" ");
      started.push(Number(pid));
      return { pid: Number(pid), name };
    });
}

/** Whether `pid` runs: a killed process may stay a zombie until reaped. */
function alive(pid: number): boolean {
  try {
    const stat = fs.readFileSync(`/proc/${pid}/stat`, "utf-8");
    return !"ZX".includes(stat[stat.lastIndexOf(")") + 2]);
  } catch {
    return false;
  }
}

async function freePort(): Promise<number> {
  const server = net.createServer().listen(0, "127.0.0.1");
  await new Promise((resolve) => server.once("listening", resolve));
  const { port } = server.address() as net.AddressInfo;
  await new Promise((resolve) => server.close(resolve));
  return port;
}

beforeEach(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "hoplodex-app-test-"));
  fs.writeFileSync(path.join(dir, "stand-in.cjs"), STAND_IN);
});

afterEach(() => {
  for (const pid of started.splice(0)) {
    try {
      process.kill(pid, "SIGKILL");
    } catch {
      // already gone
    }
  }
  fs.rmSync(dir, { recursive: true, force: true });
});

describe.runIf(process.platform === "linux")("killApp", () => {
  // WebKitGTK 2.52's web process could abort when it outlived the app and
  // exited on its own (#166).
  it("ends the app's WebKit processes and their sandboxes with it, and nothing else", async () => {
    const script = path.join(dir, "stand-in.cjs");
    const start = (tree: Tree, log: string, port?: number) =>
      spawn(
        process.execPath,
        [script, JSON.stringify(tree), log, ...(port ? [String(port)] : [])],
        {
          stdio: "ignore",
        },
      );

    // Another worker's app, whose processes aren't this app's to end.
    const otherLog = path.join(dir, "other.log");
    start(APP, otherLog);
    setPort(await freePort());
    const appLog = path.join(dir, "app.log");
    let root: ChildProcess | undefined;
    await launchApp({ start: (port) => (root = start(APP, appLog, port)) }, 10_000);
    await vi.waitFor(() => expect(logged(otherLog)).toHaveLength(size(APP)), { timeout: 10_000 });
    const app = logged(appLog);
    const other = logged(otherLog);
    const helper = app.find(({ name, pid }) => name === "hoplodex" && pid !== root?.pid);

    await killApp();

    // The helper is left to see its parent die, as after a crash.
    await vi.waitFor(() => expect(app.filter(({ pid }) => alive(pid))).toEqual([helper]), {
      timeout: 5_000,
    });
    expect(other.filter(({ pid }) => !alive(pid))).toEqual([]);
  }, 20_000);
});

/** A stand-in app with a piped standard error: ready at once; `/end?how=`
 * then makes it abort, quit cleanly or only print `line`. */
const CRASHING = `
const http = require("node:http");
const [, port] = process.argv;
http.createServer((req, res) => {
  const url = new URL(req.url, "http://127.0.0.1");
  const how = url.searchParams.get("how");
  const line = url.searchParams.get("line");
  const answer = () => {
    res.end(JSON.stringify({ value: { ready: true } }));
    if (how === "abort") setImmediate(() => process.abort());
    if (how === "quit") setImmediate(() => process.exit(0));
  };
  // The line is written before the answer: a caller may kill the app on it.
  if (line) process.stderr.write(line + "\\n", answer);
  else answer();
}).listen(Number(port), "127.0.0.1");
`;

const ABORT_LINE = "hoplodex: SIGABRT, ending without a core dump (#166)";

describe("the crash check", () => {
  let port: number;

  beforeEach(async () => {
    takeCrashes();
    port = setPort(await freePort());
    await launchApp(
      {
        start: () =>
          spawn(process.execPath, ["-e", CRASHING, String(port)], {
            stdio: ["ignore", "ignore", "pipe"],
          }),
      },
      10_000,
    );
  });

  afterEach(killApp);

  const end = (query: Record<string, string>) =>
    fetch(`http://127.0.0.1:${port}/end?${new URLSearchParams(query)}`);

  it("records the line and the end of an app that aborts", async () => {
    await end({ how: "abort", line: ABORT_LINE });
    await waitForAppToQuit(10_000);
    await killApp();

    const crashes = takeCrashes();
    expect(crashes).toContain(ABORT_LINE);
    expect(crashes.filter((c) => c.startsWith("the app ended on its own with "))).toHaveLength(1);
  });

  it.each([
    "free(): corrupted unsorted chunks",
    "malloc(): unaligned tcache chunk detected",
    "double free or corruption (!prev)",
    "corrupted size vs. prev_size",
    "Fatal glibc error: malloc assertion failure in sysmalloc: x",
    "*** stack smashing detected ***: terminated",
    "Segmentation fault (core dumped)",
    "hoplodex(71,0x2) malloc: *** error for object 0x1: pointer being freed was not allocated",
    "[PANIC] at src/session.rs:12",
    "thread 'main' panicked at src/session.rs:12:5:",
  ])("records %j from a process of an app that stays up", async (line) => {
    await end({ line });
    await vi.waitFor(() => expect(takeCrashes()).toEqual([line]));
    await killApp();
    expect(takeCrashes()).toEqual([]);
  });

  it("passes over the harness's own kill and other lines", async () => {
    await end({ line: "[INFO] started --render-helper (process 12)" });
    await killApp();
    expect(takeCrashes()).toEqual([]);
  });

  it("passes over an app that quit", async () => {
    await end({ how: "quit" });
    await waitForAppToQuit(10_000);
    await killApp();
    expect(takeCrashes()).toEqual([]);
  });
});

describe("crashLinesIn", () => {
  it("finds the crash lines in a detached app's log, and only those", () => {
    const malloc =
      "hoplodex(71,0x2) malloc: *** error for object 0x1: pointer being freed was not allocated";
    const log = `[INFO] started\n${malloc}\n[INFO] quitting: the user is logging out\n${ABORT_LINE}\n`;
    expect(crashLinesIn(log)).toEqual([malloc, ABORT_LINE]);
    expect(crashLinesIn("[INFO] started\n[INFO] quitting\n")).toEqual([]);
  });
});

// What wdio.conf.ts's `afterSession` does in a worker whose tests all passed.
describe("failOnCrashes", () => {
  const worker = (stderrLine: string) =>
    spawnSync(
      process.execPath,
      [
        "--import",
        "tsx",
        "--input-type=module",
        "-e",
        `import { failOnCrashes, killApp, launchApp, setPort, waitForAppToQuit } from "./e2e/support/app.ts";
         import { spawn } from "node:child_process";
         const port = setPort(${standInPort});
         await launchApp({ start: () => spawn(process.execPath, ["-e", ${JSON.stringify(CRASHING)}, String(port)], { stdio: ["ignore", "ignore", "pipe"] }) }, 10000);
         await fetch("http://127.0.0.1:" + port + "/end?" + new URLSearchParams(${JSON.stringify({
           line: stderrLine,
         })}));
         await killApp();
         failOnCrashes();
         process.exit(0);`,
      ],
      {
        cwd: path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../.."),
        encoding: "utf-8",
        // A loaded runner (every test file at once on macOS's three CPUs) can
        // take well over 20 s to start Node, tsx and the stand-in.
        timeout: 90_000,
      },
    );
  let standInPort: number;
  beforeEach(async () => {
    standInPort = await freePort();
  });

  it("fails a spec file whose tests passed, naming the line", () => {
    const result = worker(ABORT_LINE);
    expect(result.stderr).toContain(`E2E crash check: `);
    expect(result.stderr).toContain(`It saw:\n  ${ABORT_LINE}`);
    expect(result.status).toBe(1);
  }, 120_000);

  it("leaves a spec file with nothing seen passing", () => {
    const result = worker("an ordinary line");
    expect(result.stderr).not.toContain("E2E crash check");
    expect(result.status).toBe(0);
  }, 120_000);
});
