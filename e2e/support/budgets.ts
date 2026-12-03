import fs from "node:fs";

/** How many times a budget is measured at most: once, and twice more when over. */
export const TRIES = 3;

/**
 * Checks a timing budget (docs/development/ci.md, "Timing budgets").
 * `measure` does the timed work and returns how long it took, in ms; `attempt`
 * is 0 the first time. A time over `budgetMs` is measured again, up to twice
 * more, and the fastest kept, so a burst of load on a shared machine doesn't
 * fail a budget the app meets: it fails only when all three tries are over.
 * So `measure` must be able to run again from the same start. A budget that
 * needed a retry is logged with each try's time. The same rule as
 * `assert_budget` in `src-tauri/tests/support/budget.rs`. Returns the fastest
 * time.
 */
export async function expectWithinBudget(
  what: string,
  budgetMs: number,
  measure: (attempt: number) => number | Promise<number>,
  options: { skipInCi?: boolean } = {},
): Promise<number> {
  if (options.skipInCi && process.env.CI) {
    // Measured once and reported, not checked: a runner's speed isn't the app's.
    const took = await measure(0);
    note(
      `Timing budget not checked in CI: ${what}: budget ${budgetMs} ms, took ${Math.round(took)} ms`,
    );
    return took;
  }
  const tries = [await measure(0)];
  while (tries.length < TRIES && Math.min(...tries) > budgetMs) {
    tries.push(await measure(tries.length));
  }
  const fastest = Math.min(...tries);
  if (tries.length > 1) logRetries(what, budgetMs, tries, fastest <= budgetMs);
  if (!(fastest <= budgetMs)) {
    throw new Error(
      `${what}: over its ${budgetMs} ms budget in all ${TRIES} tries: ${times(tries)}`,
    );
  }
  return fastest;
}

const times = (tries: number[]) => tries.map((ms) => `${Math.round(ms)} ms`).join(", ");

/**
 * Logs a budget that needed a retry, so one that keeps needing them shows up:
 * on the console, which Vitest and WebdriverIO show, and in the CI job's
 * summary, the file GitHub Actions names in `GITHUB_STEP_SUMMARY`.
 */
function logRetries(what: string, budgetMs: number, tries: number[], held: boolean) {
  const line =
    `Timing budget re-measured: ${what}: budget ${budgetMs} ms, tries ${times(tries)}, ` +
    (held ? "held" : "over in every try");
  note(line);
}

/** One line on the console and, under GitHub Actions, in the job's summary. */
function note(line: string) {
  console.warn(line);
  const summary = process.env.GITHUB_STEP_SUMMARY;
  if (!summary) return;
  try {
    fs.appendFileSync(summary, `- ${line}\n`);
  } catch {
    // Only the note is lost if the summary can't be written.
  }
}
