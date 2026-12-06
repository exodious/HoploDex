import { describe, expect, it } from "vitest";
import type { BulkEditCounts } from "./types";
import { changedText, countLine, dialogTitle, fieldApplies } from "./words";

const none: BulkEditCounts = {
  changing: 0,
  unchanged: 0,
  leftOut: [],
  notApplicable: [],
  clearing: [],
};

describe("bulk edit words (035 FR-007, FR-008)", () => {
  it("counts what changes and what is left out", () => {
    const counts: BulkEditCounts = {
      ...none,
      changing: 2,
      unchanged: 1,
      leftOut: [
        { kind: "disposed", reason: null, count: 1 },
        { kind: "refused", reason: "Pump action doesn't apply to a Handgun.", count: 1 },
      ],
    };
    expect(countLine(counts, 5)).toEqual([
      "2 of the 5 selected records change. Unchanged: 1. Left out: 1 disposed and 1 refused (Pump action doesn't apply to a Handgun).",
    ]);
  });

  it("says what a clear removes and which records lack a field", () => {
    const counts: BulkEditCounts = {
      ...none,
      changing: 1,
      notApplicable: [
        { field: "condition", count: 1 },
        { field: "accessoryKindId", count: 2 },
        { field: "condition", count: 2 },
      ],
      clearing: [{ field: "finish", count: 1 }],
    };
    expect(countLine(counts, 2).slice(1)).toEqual([
      "Condition applies to firearms only; 1 accessory is left out.",
      "Kind applies to accessories only; 2 firearms are left out.",
      "Condition applies to firearms only; 2 accessories are left out.",
      "Clears Finish on 1 record that has one.",
    ]);
  });

  it("names the result and the title", () => {
    expect(changedText(["finish", "condition"], { ...none, changing: 3 })).toBe(
      "Changed Finish and 1 other field on 3 records.",
    );
    expect(dialogTitle(1, 0)).toBe("Edit 1 firearm");
    expect(dialogTitle(0, 2)).toBe("Edit 2 accessories");
    expect(dialogTitle(1, 1)).toBe("Edit 2 records");
  });

  it("knows which kind has a field", () => {
    expect(fieldApplies("condition", "accessory")).toBe(false);
    expect(fieldApplies("accessoryKindId", "firearm")).toBe(false);
    expect(fieldApplies("make", "accessory")).toBe(true);
  });
});
