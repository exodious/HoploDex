// The forms' Value updated and Last verified fields (023 FR-004, FR-009,
// FR-010; 023 research.md §9), shared by FirearmForm and AccessoryForm.

import { futureDateError, parseDateInput, todayIso } from "../../lib/dates";
import { parseDollars } from "../../lib/money";

function amountOf(text: string): number | null | "unreadable" {
  const parsed = parseDollars(text);
  return parsed.ok ? parsed.dollars : "unreadable";
}

/** What Value updated shows while the user hasn't edited it: nothing with no
 * amount, the saved day while the amount is the saved one, otherwise today. */
export function valueDateFor(amount: string, savedAmount: string, savedDate: string): string {
  const now = amountOf(amount);
  if (now === null) return "";
  return now === amountOf(savedAmount) ? savedDate : todayIso();
}

/** The two fields' errors, keyed as the forms' fields are. */
export function reviewDateErrors(
  form: { estimatedValue: string; valueUpdatedOn: string; verifiedOn: string },
  saved: { estimatedValue: string; valueUpdatedOn: string },
): Partial<Record<"valueUpdatedOn" | "verifiedOn", string>> {
  const errors: Partial<Record<"valueUpdatedOn" | "verifiedOn", string>> = {};
  for (const [field, label] of [
    ["valueUpdatedOn", "Value updated"],
    ["verifiedOn", "Last verified"],
  ] as const) {
    const parsed = parseDateInput(form[field]);
    if (!parsed.ok) errors[field] = parsed.error;
    else if (parsed.iso) {
      const future = futureDateError(parsed.iso, label);
      if (future) errors[field] = future;
    }
  }
  if (form.valueUpdatedOn.trim() === "") {
    // The save fills a blank with a day wherever the form would have (023 FR-002).
    if (valueDateFor(form.estimatedValue, saved.estimatedValue, saved.valueUpdatedOn) !== "") {
      errors.valueUpdatedOn = "Value updated needs a date while there is an estimated value.";
    }
  } else if (!errors.valueUpdatedOn && amountOf(form.estimatedValue) === null) {
    errors.valueUpdatedOn = "Value updated needs an estimated value.";
  }
  return errors;
}
