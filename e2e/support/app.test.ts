// @vitest-environment node
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { killApp, launchApp, setPort } from "./app";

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
