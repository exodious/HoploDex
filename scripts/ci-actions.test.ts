// @vitest-environment node
// What the CI composite actions guard: the npm every job and the dev container
// install (code scanning alert build-ci/cwe-829), and the paths whose pull
// requests run the Flatpak check (code scanning alert build-ci/cwe-693,
// 011 FR-021).
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import yaml from "js-yaml";
import { describe, expect, it } from "vitest";

const ROOT = path.resolve(import.meta.dirname, "..");
const read = (file: string) => fs.readFileSync(path.join(ROOT, file), "utf8");

type Step = { id?: string; run?: string; env?: Record<string, string> };
type Action = { runs: { steps?: Step[] } };
type Workflow = { jobs: Record<string, { steps?: Step[] }> };

const actionFiles = fs
  .readdirSync(path.join(ROOT, ".github/actions"))
  .map((dir) => `.github/actions/${dir}/action.yml`);
const workflowFiles = fs
  .readdirSync(path.join(ROOT, ".github/workflows"))
  .filter((f) => f.endsWith(".yml"))
  .map((f) => `.github/workflows/${f}`);
const actionSteps = (file: string) => (yaml.load(read(file)) as Action).runs.steps ?? [];
const workflowSteps = (file: string) =>
  Object.values((yaml.load(read(file)) as Workflow).jobs).flatMap((job) => job.steps ?? []);

// The package specs of each `npm install|i|add` of npm itself in shell text.
function npmSelfInstalls(script: string): string[] {
  return script
    .split(/\n|;|&&|\|\|?/)
    .map((command) =>
      command
        .trim()
        .split(/\s+/)
        .map((t) => t.replace(/^["']|["']$/g, "")),
    )
    .filter(([cmd, sub]) => cmd === "npm" && ["install", "i", "add"].includes(sub))
    .flatMap((tokens) => tokens.slice(2).filter((t) => t === "npm" || t.startsWith("npm@")));
}

// The Dockerfile's ARG defaults and RUN scripts, comments dropped and
// continuation lines joined.
function dockerfile() {
  const instructions = read("Dockerfile")
    .split("\n")
    .filter((line) => !/^\s*#/.test(line))
    .join("\n")
    .replace(/\\\n/g, " ")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  const args: Record<string, string> = {};
  const runs: string[] = [];
  for (const line of instructions) {
    const keyword = line.split(/\s/, 1)[0].toUpperCase();
    const rest = line.replace(/^\S+\s*/, "");
    if (keyword === "ARG" && rest.includes("=")) {
      const [name, value] = rest.split(/=(.*)/s);
      args[name] = value;
    } else if (keyword === "RUN") {
      runs.push(rest.replace(/\$\{(\w+)\}/g, (_, name: string) => args[name] ?? ""));
    }
  }
  return { args, runs };
}

describe("code scanning alert build-ci/cwe-829 - one exact npm, moved by hand", () => {
  it("reads npm installs of npm out of shell, not comments or other packages", () => {
    expect(
      npmSelfInstalls(
        '# npm install --global npm@1.2.3\nnpm ci\nnpm i -g npm && npm install -g "npm@2.0.0"; npm install npm-run-all',
      ),
    ).toEqual(["npm", "npm@2.0.0"]);
  });

  it("the Dockerfile's NPM_VERSION is an exact npm 12, and both it and the setup action install it", () => {
    const { args, runs } = dockerfile();
    const version = args.NPM_VERSION;
    expect(version).toMatch(/^12\.\d+\.\d+$/);
    expect(runs.flatMap(npmSelfInstalls)).toEqual([`npm@${version}`]);
    const setup = actionSteps(".github/actions/setup/action.yml").flatMap((s) =>
      npmSelfInstalls(s.run ?? ""),
    );
    expect(setup).toEqual([`npm@${version}`]);
  });

  it("no workflow or action installs npm by a range", () => {
    for (const [file, steps] of [
      ...actionFiles.map((f) => [f, actionSteps(f)] as const),
      ...workflowFiles.map((f) => [f, workflowSteps(f)] as const),
    ]) {
      for (const spec of steps.flatMap((s) => npmSelfInstalls(s.run ?? ""))) {
        expect(spec, file).toMatch(/^npm@\d+\.\d+\.\d+$/);
      }
    }
  });
});

describe("code scanning alert build-ci/cwe-693 - FLATPAK_PATHS covers what the Flatpak check protects", () => {
  const scope = actionSteps(".github/actions/scope/action.yml").find((s) => s.id === "scope");
  const flatpakPaths = new RegExp(scope?.env?.FLATPAK_PATHS ?? "(?!)");

  it("covers the Flatpak's keyring store, the troubleshooting log's command and the logging module", () => {
    for (const file of [
      "src-tauri/core/src/services/keyring.rs",
      "src-tauri/core/src/services/keyring/portal.rs",
      "src-tauri/core/src/commands/troubleshooting_log.rs",
      "src-tauri/src/commands/troubleshooting_log.rs",
      "src-tauri/core/src/logging.rs",
      "src-tauri/core/src/logging/file.rs",
    ]) {
      expect(flatpakPaths.test(file), file).toBe(true);
    }
    expect(flatpakPaths.test("src-tauri/core/src/logging_other.rs")).toBe(false);
  });

  it("covers every path docs/development/flatpak.md lists, and each exists", () => {
    const doc = read("docs/development/flatpak.md");
    const list = /changes any of these\s+paths \(`011 FR-021`\):([\s\S]*?)\n\n/.exec(doc)?.[1];
    expect(list).toBeDefined();
    const paths: string[] = [];
    for (const part of list!.split(";")) {
      const under = /under\s+`([^`]+)`:/.exec(part);
      const items = part.slice(under ? under.index + under[0].length : 0);
      for (const [, item] of items.matchAll(/`([^`]+)`/g)) paths.push((under?.[1] ?? "") + item);
    }
    expect(paths.length).toBeGreaterThan(20);
    for (const p of paths) {
      expect(fs.existsSync(path.join(ROOT, p)), p).toBe(true);
      expect(flatpakPaths.test(p.endsWith("/") ? `${p}x.rs` : p), p).toBe(true);
    }
  });
});

// The apt action's own script, run as GitHub runs a `shell: bash` step, with
// stand-ins for sudo, timeout, sleep and apt-get. A refused mirror makes the
// real apt-get update print "W: Failed to fetch" and exit 0 (ubuntu:24.04).
const describeLinux = process.platform === "linux" ? describe : describe.skip;

describeLinux("the apt action retries a mirror that fails", () => {
  const script = actionSteps(".github/actions/apt/action.yml")[0].run!;
  const run = (updateFails: number, downloadFails: number) => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "apt-action-"));
    const stub = (name: string, body: string) =>
      fs.writeFileSync(path.join(dir, name), `#!/bin/bash\n${body}\n`, { mode: 0o755 });
    stub("sudo", 'exec "$@"');
    stub("timeout", 'while [[ $1 == -* ]]; do shift; done; shift; exec "$@"');
    stub("sleep", "true");
    stub(
      "apt-get",
      `kind=$1; [[ " $* " != *" --download-only "* ]] || kind=download
       echo "$kind" >> "${dir}/calls"
       n=$(grep -cx "$kind" "${dir}/calls")
       if [ "$kind" = update ] && [ "$n" -le ${updateFails} ]; then
         echo "W: Failed to fetch http://archive.ubuntu.com/ubuntu/dists/noble/InRelease  Could not connect"
         echo "W: Some index files failed to download. They have been ignored, or old ones used instead."
       elif [ "$kind" = download ] && [ "$n" -le ${downloadFails} ]; then
         echo "E: Failed to fetch http://archive.ubuntu.com/ubuntu/pool/main/r/rpm/rpm.deb"; exit 100
       fi`,
    );
    const r = spawnSync("bash", ["--noprofile", "--norc", "-eo", "pipefail", "-c", script], {
      env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, SETS: "packages" },
      encoding: "utf8",
    });
    const calls = fs.readFileSync(path.join(dir, "calls"), "utf8").trim().split("\n");
    fs.rmSync(dir, { recursive: true });
    const warnings = r.stdout.split("\n").filter((l) => l.startsWith("::warning::"));
    return { status: r.status, calls, warnings };
  };

  it("fetches the lists again while apt-get update reports one it couldn't fetch", () => {
    const r = run(2, 0);
    expect(r.status).toBe(0);
    expect(r.calls).toEqual(["update", "update", "update", "download", "install"]);
    expect(r.warnings).toHaveLength(2);
  });

  it("goes on after three tries when a list never comes, failing nothing by itself", () => {
    const r = run(99, 0);
    expect(r.status).toBe(0);
    expect(r.calls).toEqual(["update", "update", "update", "download", "install"]);
    expect(r.warnings).toHaveLength(3);
  });

  it("fetches the lists again before each retry of the download, and fails with apt's status after three", () => {
    const r = run(0, 99);
    expect(r.status).toBe(100);
    expect(r.calls).toEqual(["update", "download", "update", "download", "update", "download"]);
  });
});

// GitHub's stop-commands contract: nothing between `::stop-commands::<T>` and
// `::<T>::` is acted on. The same script and stand-ins, with an apt that prints
// workflow-command-looking lines: each must sit inside a stop, the action's
// own warnings outside one, and commands must be on again however it exits.
describeLinux("the apt action keeps apt's output from issuing workflow commands (#369)", () => {
  const script = actionSteps(".github/actions/apt/action.yml")[0].run!;
  const run = (downloadFails: boolean, installFails: boolean) => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "apt-action-"));
    const stub = (name: string, body: string) =>
      fs.writeFileSync(path.join(dir, name), `#!/bin/bash\n${body}\n`, { mode: 0o755 });
    stub("sudo", 'exec "$@"');
    stub("timeout", 'while [[ $1 == -* ]]; do shift; done; shift; exec "$@"');
    stub("sleep", "true");
    stub(
      "apt-get",
      `echo "::warning::apt says $*"
       echo "::warning::apt says on stderr $*" >&2
       if [[ " $* " == *" --download-only "* ]]; then [ ${downloadFails ? 1 : 0} = 0 ] || exit 100
       elif [ "$1" = install ]; then [ ${installFails ? 1 : 0} = 0 ] || exit 100; fi`,
    );
    const r = spawnSync("bash", ["--noprofile", "--norc", "-eo", "pipefail", "-c", script], {
      env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, SETS: "packages" },
      encoding: "utf8",
    });
    fs.rmSync(dir, { recursive: true });
    return { status: r.status, lines: r.stdout.trim().split("\n") };
  };
  // Walks the output as the runner reads it; returns the one token used.
  const check = ({ lines }: { lines: string[] }) => {
    let stopped: string | undefined;
    const tokens = new Set<string>();
    for (const line of lines) {
      const stop = /^::stop-commands::(.+)$/.exec(line)?.[1];
      if (stop) {
        expect(stopped, line).toBeUndefined();
        stopped = stop;
        tokens.add(stop);
      } else if (stopped && line === `::${stopped}::`) {
        stopped = undefined;
      } else if (line.startsWith("::warning::apt says")) {
        expect(stopped, line).toBeDefined();
      } else if (line.startsWith("::warning::try")) {
        expect(stopped, line).toBeUndefined();
      }
    }
    expect(stopped, lines.join("\n")).toBeUndefined();
    expect(tokens.size).toBe(1);
    return [...tokens][0];
  };

  it("runs every apt call with commands stopped, and only those", () => {
    const r = run(false, false);
    expect(r.status).toBe(0);
    // Each call's stdout and stderr line, both in the step's one stream.
    expect(r.lines.filter((l) => l.startsWith("::warning::apt says"))).toHaveLength(6);
    check(r);
  });

  it("starts commands again when the download fails, its warnings outside", () => {
    const r = run(true, false);
    expect(r.status).toBe(100);
    expect(r.lines.filter((l) => l.startsWith("::warning::try"))).toHaveLength(3);
    check(r);
  });

  it("starts commands again when the install fails, with a fresh token each run", () => {
    const failed = run(false, true);
    expect(failed.status).toBe(100);
    expect(check(failed)).not.toBe(check(run(false, false)));
  });
});

type Job = {
  name?: string;
  if?: string;
  "continue-on-error"?: unknown;
  strategy?: { matrix?: { os?: unknown } };
  steps: (Step & {
    name?: string;
    uses?: string;
    if?: string;
    "continue-on-error"?: unknown;
    with?: Record<string, string>;
  })[];
};
const jobs = (file: string) => (yaml.load(read(file)) as { jobs: Record<string, Job> }).jobs;
const ci = () => jobs(".github/workflows/ci.yml");
const codeql = () => jobs(".github/workflows/codeql.yml");
const MACOS_SCAN = "/language:rust/os:macOS";

describe("macOS runs on main, not on pull requests (#485)", () => {
  it("skips the end-to-end job on pull requests only, and its failure fails it", () => {
    const job = ci()["macos-e2e"];
    expect(job.if).toBe("github.event_name != 'pull_request'");
    expect(job.name).toBe("E2E (macOS)");
    expect(job["continue-on-error"]).toBeUndefined();
    expect(job.steps.filter((s) => s["continue-on-error"] !== undefined)).toEqual([]);
    expect(job.steps.some((s) => s.run?.includes("npm run test:e2e"))).toBe(true);
  });

  it("scans the macOS Rust on every push to main, where a failure fails the job", () => {
    const job = codeql().rust;
    const os =
      /^\$\{\{ fromJSON\(github\.event_name == 'pull_request' && '(.*)' \|\| '(.*)'\) \}\}$/.exec(
        String(job.strategy?.matrix?.os),
      );
    expect(os, "the matrix").not.toBeNull();
    expect(JSON.parse(os![1])).toEqual(["ubuntu-latest", "windows-latest"]);
    expect(JSON.parse(os![2])).toEqual(["ubuntu-latest", "windows-latest", "macos-latest"]);
    expect(job.if).toBeUndefined();
    expect(job["continue-on-error"]).toBeUndefined();
    expect(job.steps.filter((s) => s["continue-on-error"] !== undefined)).toEqual([]);
  });

  it("uploads the empty macOS result from pull requests only, and says macOS was not scanned", () => {
    const uploads = Object.values(codeql()).flatMap((job) =>
      job.steps
        .filter((s) => s.uses?.startsWith("github/codeql-action/upload-sarif@"))
        .map((step) => ({ job, step })),
    );
    expect(uploads).toHaveLength(1);
    const [{ job, step }] = uploads;
    expect(step.with?.category).toBe(MACOS_SCAN);
    expect(job.if).toBe("github.event_name == 'pull_request'");
    expect(job.name).toMatch(/macOS.*not scanned/i);
  });

  it("keeps the optimized-build refusal check in releases on all three systems, and off pull requests", () => {
    for (const id of ["linux-e2e", "windows-e2e", "macos-e2e"]) {
      const step = ci()[id].steps.find(
        (s) => s.run?.includes("--profile e2e") && s.run.includes("--test import_reader_test"),
      );
      expect(step?.if, id).toBe(
        "${{ !cancelled() && inputs.release && steps.scope.outputs.run == 'true' }}",
      );
    }
  });
});

describe("a failed download is retried (#485)", () => {
  it("installs the code scan's Linux packages through the retrying action", () => {
    const { steps } = codeql().rust;
    const apt = steps.find((s) => s.uses === "./.github/actions/apt");
    expect(apt?.with?.sets).toContain("build");
    expect(apt?.if).toBe("runner.os == 'Linux'");
    expect(steps.some((s) => s.run?.includes("apt-get"))).toBe(false);
  });

  describeLinux("the install check's image pull, with a stand-in container engine", () => {
    const check = (pullFails: number, checkStatus: number) => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "install-check-"));
      const stub = (name: string, body: string) =>
        fs.writeFileSync(path.join(dir, name), `#!/bin/bash\n${body}\n`, { mode: 0o755 });
      stub("sleep", "true");
      stub(
        "docker",
        `echo "$1" >> "${dir}/calls"
         if [ "$1" = pull ]; then [ "$(grep -cx pull "${dir}/calls")" -gt ${pullFails} ]
         else exit ${checkStatus}; fi`,
      );
      fs.writeFileSync(path.join(dir, "hoplodex.deb"), "");
      const r = spawnSync(
        "sh",
        ["scripts/check-linux-install.sh", "ubuntu:24.04", path.join(dir, "hoplodex.deb")],
        { cwd: ROOT, env: { ...process.env, PATH: `${dir}:${process.env.PATH}` } },
      );
      const calls = fs.readFileSync(path.join(dir, "calls"), "utf8").trim().split("\n");
      fs.rmSync(dir, { recursive: true });
      return { status: r.status, calls };
    };

    it("pulls again after a failed pull, then runs the check once", () => {
      expect(check(2, 0)).toEqual({ status: 0, calls: ["pull", "pull", "pull", "run"] });
    });

    it("runs a failing check once, and fails", () => {
      expect(check(0, 1)).toEqual({ status: 1, calls: ["pull", "run"] });
    });
  });

  // The script as it runs in the container, with everything it calls stood in for.
  describeLinux("the packages fetched inside the install check's containers", () => {
    const inside = (kind: "deb" | "rpm", downloadFails: number, installStatus = 0) => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "install-inside-"));
      const stub = (name: string, body: string) =>
        fs.writeFileSync(path.join(dir, name), `#!/bin/bash\n${body}\n`, { mode: 0o755 });
      const manager = `
        args=" $* "; what=package; [[ $args != *binutils* ]] || what=binutils
        if [[ $args == *" --download-only "* || $args == *" --downloadonly "* ]]; then
          echo "download $what" >> "${dir}/calls"
          [ "$(grep -cx "download $what" "${dir}/calls")" -gt ${downloadFails} ]
        elif [[ $args == *" install "* ]]; then
          echo "install $what" >> "${dir}/calls"
          exit ${installStatus}
        fi`;
      stub("apt-get", manager);
      stub("dnf", manager);
      stub("sleep", "true");
      stub("ldd", "echo 'libc.so.6 => /usr/lib/libc.so.6'");
      stub("xdg-open", "true");
      stub("readelf", "echo ' 0x1 (NEEDED) Shared library: [libc.so.6]'");
      stub("rpm", "echo 'libc.so.6()(64bit)'");
      stub("dpkg-deb", "echo libc6");
      stub("dpkg", "echo 'libc6:amd64: /usr/lib/libc.so.6'");
      const r = spawnSync(
        "sh",
        ["scripts/check-linux-install.sh", "--inside", `/check/hoplodex.${kind}`],
        { cwd: ROOT, env: { ...process.env, PATH: `${dir}:${process.env.PATH}` } },
      );
      const calls = fs.readFileSync(path.join(dir, "calls"), "utf8").trim().split("\n");
      fs.rmSync(dir, { recursive: true });
      return { status: r.status, calls };
    };

    it.each(["deb", "rpm"] as const)("downloads again after a failure (%s)", (kind) => {
      const fetched = (what: string) => [
        `download ${what}`,
        `download ${what}`,
        `download ${what}`,
        `install ${what}`,
      ];
      expect(inside(kind, 2)).toEqual({
        status: 0,
        calls: [...fetched("package"), ...fetched("binutils")],
      });
    });

    it.each(["deb", "rpm"] as const)("installs once, and fails with it (%s)", (kind) => {
      const r = inside(kind, 0, 1);
      expect(r.status).not.toBe(0);
      expect(r.calls).toEqual(["download package", "install package"]);
    });
  });
});
