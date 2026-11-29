import { describe, expect, it } from "vitest";
import { sortLine } from "./sortLine";

describe("sortLine (022 FR-011, contracts/ui-sort.md §4)", () => {
  it("words each field the list doesn't show", () => {
    expect(sortLine("acquisition_price", 1100)).toBe("Paid $1,100");
    expect(sortLine("acquisition_price", 0)).toBe("Paid $0");
    expect(sortLine("acquisition_date", "2024-11-15")).toBe("Acquired Nov 15, 2024");
    expect(sortLine("year_of_manufacture", 1978)).toBe("Made in 1978");
    expect(sortLine("created_at", "2026-11-16 12:00:51")).toBe("Added Nov 16, 2026");
    expect(sortLine("updated_at", "2026-11-28 08:15:30")).toBe("Changed Nov 28, 2026");
  });

  it("has no line for what the list shows, or for nothing recorded", () => {
    expect(sortLine("make_model", undefined)).toBeNull();
    expect(sortLine("estimated_value", undefined)).toBeNull();
    expect(sortLine("acquisition_date", undefined)).toBeNull();
  });
});
