import { describe, expect, it } from "vitest";
import {
  markedOneText,
  markedText,
  overAgo,
  periodWords,
  staleValuesText,
  valueLine,
  valueNote,
  verifiedLine,
  verifiedValue,
} from "./reviewWords";

describe("review words (023 contracts/ui-review-dates.md §1)", () => {
  it("words each period", () => {
    expect([3, 6, 12, 24, 36, 60].map(periodWords)).toEqual([
      "3 months",
      "6 months",
      "a year",
      "2 years",
      "3 years",
      "5 years",
    ]);
    expect(overAgo(12)).toBe("Over a year ago");
    expect(overAgo(6)).toBe("Over 6 months ago");
  });

  it("words the dates and their absence (023 contracts/ui-review-dates.md §2, §5)", () => {
    expect(valueNote("2025-03-03")).toBe("Updated Mar 3, 2025");
    expect(valueNote(null)).toBe("Date not recorded");
    expect(valueLine("2025-03-03")).toBe("Value updated Mar 3, 2025");
    expect(valueLine(null)).toBe("Value date not recorded");
    expect(verifiedLine("2025-08-14")).toBe("Verified Aug 14, 2025");
    expect(verifiedLine(null)).toBe("Never verified");
    expect(verifiedValue("2025-08-14")).toBe("Aug 14, 2025");
    expect(verifiedValue(null)).toBe("Never");
  });

  it("says what Mark verified did, with mounted and disposed records (023 contracts/ui-review-dates.md §2, §4; 023 US3-4, US3-5)", () => {
    const out = { verifiedOn: "2026-11-29", changes: [] };
    expect(markedText({ ...out, markedCount: 3, mountedCount: 0, disposedLeftOut: 0 })).toBe(
      "Marked 3 verified.",
    );
    expect(markedText({ ...out, markedCount: 3, mountedCount: 2, disposedLeftOut: 1 })).toBe(
      "Marked 3 verified, with 2 records mounted on them. 1 disposed record was left out.",
    );
    expect(markedText({ ...out, markedCount: 1, mountedCount: 1, disposedLeftOut: 2 })).toBe(
      "Marked 1 verified, with 1 record mounted on it. 2 disposed records were left out.",
    );
    expect(markedOneText("Colt Python", 0)).toBe("Marked Colt Python verified.");
    expect(markedOneText("Colt Python", 2)).toBe(
      "Marked Colt Python verified, with 2 records mounted on it.",
    );
  });

  it("words the Insurance page's line by kind and number (023 contracts/ui-review-dates.md §8; 023 US2-3)", () => {
    expect(staleValuesText({ firearms: 12, accessories: 3 }, 12)).toBe(
      "12 firearms and 3 accessories have values not updated in over a year, so these totals may be out of date.",
    );
    expect(staleValuesText({ firearms: 1, accessories: 0 }, 24)).toBe(
      "1 firearm has a value not updated in over 2 years, so these totals may be out of date.",
    );
  });
});
