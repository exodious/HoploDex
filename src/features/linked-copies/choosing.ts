import type { Choice, Conflict } from "./types";

/** `to` for each row that offers it, so a bulk button never marks a row with a
 * choice no radio shows (a refused save offers only "Keep mine"). */
export function choosing(to: Choice, of: Conflict[]): Record<string, Choice> {
  return Object.fromEntries(
    of.filter((row) => row.choices.some((c) => c.value === to)).map((row) => [row.key, to]),
  );
}
