import { formatDate } from "../../lib/dates";
import { formatDollars } from "../../lib/money";
import type { SortBy } from "./types";

/** The quiet line a record shows while the list is sorted by a field the
 * list doesn't show (022 FR-011, contracts/ui-sort.md §4): `null` for make
 * and model, the estimated value, and a record with nothing recorded. Dates
 * added and changed show the stored moment's day, as the record page's
 * "Record added · last changed" does. */
export function sortLine(by: SortBy, value: number | string | undefined): string | null {
  if (value === undefined) return null;
  switch (by) {
    case "acquisition_price":
      return `Paid ${formatDollars(Number(value))}`;
    case "acquisition_date":
      return `Acquired ${formatDate(String(value))}`;
    case "year_of_manufacture":
      return `Made in ${value}`;
    case "created_at":
      return `Added ${formatDate(String(value).slice(0, 10))}`;
    case "updated_at":
      return `Changed ${formatDate(String(value).slice(0, 10))}`;
    default:
      return null;
  }
}
