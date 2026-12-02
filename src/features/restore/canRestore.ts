import type { RestoreAnswers, RestoreComparison } from "./types";

/** Whether the choices and answers are enough to restore (031 FR-011, FR-021). */
export function canRestore(
  comparison: RestoreComparison,
  chosen: ReadonlySet<string>,
  answers: RestoreAnswers,
): boolean {
  if (comparison.refusal || !comparison.heldInBackup) return false;
  if (comparison.mode === "changed" && chosen.size === 0) return false;
  if (comparison.insuranceQuestion && asksAboutPolicy(comparison, chosen) && !answers.insurance) {
    return false;
  }
  return true;
}

export function asksAboutPolicy(
  comparison: RestoreComparison,
  chosen: ReadonlySet<string>,
): boolean {
  return comparison.mode === "deleted" || chosen.has("coverage");
}
