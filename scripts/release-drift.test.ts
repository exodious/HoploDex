// @vitest-environment node
// release.mjs checks (#485): a run during which the checkout changed leaves no
// pass record, since what it tested isn't the commit it was asked for.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";

const script = path.resolve(import.meta.dirname, "release.mjs");

describe.runIf(process.platform === "linux")("release.mjs checks", { timeout: 60_000 }, () => {
  it("records no pass when the tree changed during the run", () => {
    const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "release-drift-")));
    try {
      const write = (file: string, body: string) => {
        fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
        fs.writeFileSync(path.join(dir, file), body, { mode: 0o755 });
      };
      const git = (args: string[], input?: string) =>
        execFileSync("git", args, { cwd: dir, encoding: "utf8", input }).trim();
      // Stand-ins: every command passes, and `npm` edits a tracked file.
      write("bin/podman", "#!/bin/sh\n");
      write("bin/cargo", "#!/bin/sh\n");
      write("bin/npm", "#!/bin/sh\necho edited >> tracked.txt\n");
      write("scripts/dev-container.sh", '#!/bin/sh\n[ "$1" != --flatpak ] || shift\nexec "$@"\n');
      write("scripts/release.mjs", fs.readFileSync(script, "utf8"));
      write("tracked.txt", "as committed\n");
      git(["init", "-q"]);
      git(["add", "-A"]);
      // A raw commit object, so no git identity need be configured.
      const who = "test <test@example.com> 0 +0000";
      const head = git(
        ["hash-object", "-t", "commit", "-w", "--stdin"],
        `tree ${git(["write-tree"])}\nauthor ${who}\ncommitter ${who}\n\nA commit\n`,
      );
      git(["update-ref", "HEAD", head]);
      const r = spawnSync(
        process.execPath,
        ["scripts/release.mjs", "checks", "0.1.0", "--commit", head],
        {
          cwd: dir,
          encoding: "utf8",
          env: { ...process.env, PATH: `${dir}/bin${path.delimiter}${process.env.PATH}` },
        },
      );
      expect(r.status).not.toBe(0);
      expect(r.stderr).toContain("isn't clean");
      expect(fs.existsSync(path.join(dir, ".git/release-checks", head))).toBe(false);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});
