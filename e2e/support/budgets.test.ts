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
  // No stand-in retry in a CI job's summary.
  beforeEach(() => vi.stubEnv("GITHUB_STEP_SUMMARY", ""));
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

  it("measures once and reports, without checking, when told to skip in CI", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    vi.stubEnv("CI", "true");
    let made = 0;
    const took = await expectWithinBudget("a stand-in", 100, () => (made += 1) * 0 + 150, {
      skipInCi: true,
    });
    expect([took, made]).toEqual([150, 1]);
    expect(warn).toHaveBeenCalledWith(
      "Timing budget not checked in CI: a stand-in: budget 100 ms, took 150 ms",
    );
    // Off CI, or without the option, the budget is checked as before.
    vi.stubEnv("CI", "");
    await expect(
      expectWithinBudget("a stand-in", 100, () => 150, { skipInCi: true }),
    ).rejects.toThrow("over its 100 ms budget");
    vi.stubEnv("CI", "true");
    await expect(expectWithinBudget("a stand-in", 100, () => 150)).rejects.toThrow(
      "over its 100 ms budget",
    );
  });
});
