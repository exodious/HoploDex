// @vitest-environment node
// Timing budgets, best of three (docs/development/ci.md, "Timing budgets").
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TRIES, expectWithinBudget } from "./budgets";

/** How many times the check measured, given each try's time, and whether it passed. */
async function tries(times: number[]): Promise<[number, boolean]> {
  let made = 0;
  const passed = await expectWithinBudget("a stand-in", 100, () => times[made++]).then(
    () => true,
    () => false,
  );
  return [made, passed];
}

describe("expectWithinBudget", () => {
  // Limits enforced, and no stand-in retry in a CI job's summary.
  beforeEach(() => {
    vi.stubEnv("GITHUB_STEP_SUMMARY", "");
    vi.stubEnv("HOPLODEX_BUDGETS", "1");
  });
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.restoreAllMocks();
  });

  it("measures a time within its budget once", async () => {
    expect(await tries([40])).toEqual([1, true]);
    expect(await tries([100])).toEqual([1, true]);
  });

  it("measures an overrun again, keeps the fastest, and logs each try", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(await tries([150, 90])).toEqual([2, true]);
    expect(await tries([150, 120, 99])).toEqual([3, true]);
    expect(warn.mock.calls.map(([line]) => line)).toEqual([
      "Timing budget re-measured: a stand-in: budget 100 ms, tries 150 ms, 90 ms, held",
      "Timing budget re-measured: a stand-in: budget 100 ms, tries 150 ms, 120 ms, 99 ms, held",
    ]);
  });

  it("adds each retried budget to the CI job's summary", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "budgets-"));
    const summary = path.join(dir, "summary.md");
    vi.stubEnv("GITHUB_STEP_SUMMARY", summary);
    try {
      await tries([150, 90]);
      await tries([40]);
      expect(fs.readFileSync(summary, "utf8")).toBe(
        "- Timing budget re-measured: a stand-in: budget 100 ms, tries 150 ms, 90 ms, held\n",
      );
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("fails only when all three tries are over", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(await tries([150, 120, 101])).toEqual([3, false]);
    await expect(expectWithinBudget("a stand-in", 100, () => 150)).rejects.toThrow(
      "a stand-in: over its 100 ms budget in all 3 tries: 150 ms, 150 ms, 150 ms",
    );
  });

  it("fails a deliberate slow path in all three tries", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    let made = 0;
    const slow = async () => {
      made += 1;
      const started = performance.now();
      await new Promise((resolve) => setTimeout(resolve, 60));
      return performance.now() - started;
    };
    await expect(expectWithinBudget("a deliberate slow path", 20, slow)).rejects.toThrow(
      "over its 20 ms budget",
    );
    expect(made).toBe(TRIES);
  });

  it("measures an overrun once, notes it as not enforced and passes without the switch", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "budgets-"));
    const log = path.join(dir, "not-enforced.log");
    vi.stubEnv("HOPLODEX_BUDGETS", "");
    vi.stubEnv("HOPLODEX_BUDGETS_LOG", log);
    try {
      expect(await tries([150, 150, 150])).toEqual([1, true]);
      const line = "Timing budget not enforced: a stand-in: budget 100 ms, took 150 ms";
      expect(warn).toHaveBeenCalledWith(line);
      expect(fs.readFileSync(log, "utf8")).toBe(`${line}\n`);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("notes in budgets-not-enforced.log at the repository root by default", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    // Nothing is written: the release run's own note is left alone.
    const append = vi.spyOn(fs, "appendFileSync").mockImplementation(() => {});
    vi.stubEnv("HOPLODEX_BUDGETS", "");
    vi.stubEnv("HOPLODEX_BUDGETS_LOG", "");
    await tries([150]);
    expect(append.mock.calls.map(([file]) => file)).toEqual([
      path.resolve(import.meta.dirname, "../..", "budgets-not-enforced.log"),
    ]);
  });

  it("notes nothing as not enforced with the switch", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "budgets-"));
    const log = path.join(dir, "not-enforced.log");
    vi.stubEnv("HOPLODEX_BUDGETS_LOG", log);
    try {
      expect(await tries([150, 120, 101])).toEqual([3, false]);
      expect(fs.existsSync(log)).toBe(false);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});
