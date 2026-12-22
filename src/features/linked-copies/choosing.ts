import type { Choice, Conflict } from "./types";

/** `to` for each row that offers it, so a bulk button never marks a row with a
 * choice no radio shows (a refused save offers only "Keep mine"). */
export function choosing(to: Choice, of: Conflict[]): Record<string, Choice> {
  return Object.fromEntries(
    of.filter((row) => row.choices.some((c) => c.value === to)).map((row) => [row.key, to]),
  );
}

const shown = (row: Conflict) => JSON.stringify([row.mine, row.theirs, row.refusal]);

/** The choices that still stand once rows are listed again: those on rows that
 * read as they did (042 FR-005, FR-025). */
export function kept(
  chosen: Record<string, Choice>,
  before: Conflict[],
  after: Conflict[],
): Record<string, Choice> {
  const were = new Map(before.map((row) => [row.key, shown(row)]));
  return Object.fromEntries(
    after
      .filter((row) => chosen[row.key] && were.get(row.key) === shown(row))
      .map((row) => [row.key, chosen[row.key]]),
  );
}
