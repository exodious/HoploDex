import fs from "node:fs";
import path from "node:path";

/** How many times a budget is measured at most: once, and twice more when over. */
export const TRIES = 3;

/**
 * Checks a timing budget (docs/development/ci.md, "Timing budgets").
 * `measure` does the timed work and returns how long it took, in ms; `attempt`
 * is 0 the first time. A limit is enforced only with `HOPLODEX_BUDGETS=1`, the
 * run before a release; otherwise `measure` runs once and a time over
 * `budgetMs` is only noted. Enforced, a time over is measured again, up to
 * twice more, and the fastest kept, so a burst of load on a shared machine
 * doesn't fail a budget the app meets: it fails only when all three tries are
 * over. So `measure` must be able to run again from the same start. A budget
 * that needed a retry is logged with each try's time. The same rule as
 * `assert_budget` in `src-tauri/tests/support/budget.rs`. Returns the fastest
 * time.
 */
export async function expectWithinBudget(
  what: string,
  budgetMs: number,
  measure: (attempt: number) => number | Promise<number>,
): Promise<number> {
  if (process.env.HOPLODEX_BUDGETS !== "1") {
    const took = await measure(0);
    if (took > budgetMs) noteNotEnforced(what, budgetMs, took);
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

/**
 * Notes a limit that was only logged, also in the file the release run looks
 * for: `HOPLODEX_BUDGETS_LOG`, or `budgets-not-enforced.log` at the repository
 * root.
 */
function noteNotEnforced(what: string, budgetMs: number, took: number) {
  const line = `Timing budget not enforced: ${what}: budget ${budgetMs} ms, took ${Math.round(took)} ms`;
  note(line);
  append(
    process.env.HOPLODEX_BUDGETS_LOG ||
      path.resolve(import.meta.dirname, "../..", "budgets-not-enforced.log"),
    line,
  );
}

/** One line on the console and, under GitHub Actions, in the job's summary. */
function note(line: string) {
  console.warn(line);
  const summary = process.env.GITHUB_STEP_SUMMARY;
  if (summary) append(summary, `- ${line}`);
}

/** Only the note is lost if the file can't be written. */
function append(file: string, line: string) {
  try {
    fs.appendFileSync(file, `${line}\n`);
  } catch {
    // Nothing to do about it.
  }
}
