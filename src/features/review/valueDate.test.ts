import { describe, expect, it } from "vitest";
import { todayIso } from "../../lib/dates";
import { reviewDateErrors, valueDateFor } from "./valueDate";

describe("the forms' review dates (023 FR-004, FR-009, FR-010; 023 research.md §9)", () => {
  it("follows the amount: today when it changes, the saved day when it goes back, none without one", () => {
    expect(valueDateFor("2100", "1900", "2025-03-03")).toBe(todayIso());
    expect(valueDateFor("$1,900", "1900", "2025-03-03")).toBe("2025-03-03");
    expect(valueDateFor("", "1900", "2025-03-03")).toBe("");
    expect(valueDateFor("0", "", "")).toBe(todayIso());
  });

  const none = { estimatedValue: "", valueUpdatedOn: "" };

  it("refuses a blank value date only where the save would fill one in", () => {
    const blank = { estimatedValue: "5", valueUpdatedOn: " ", verifiedOn: "" };
    const refused = {
      valueUpdatedOn: "Value updated needs a date while there is an estimated value.",
    };
    expect(reviewDateErrors(blank, { estimatedValue: "5", valueUpdatedOn: "2025-03-03" })).toEqual(
      refused,
    );
    expect(reviewDateErrors(blank, { estimatedValue: "4", valueUpdatedOn: "" })).toEqual(refused);
    expect(reviewDateErrors(blank, none)).toEqual(refused);
    expect(reviewDateErrors(blank, { estimatedValue: "5", valueUpdatedOn: "" })).toEqual({});
    expect(reviewDateErrors({ ...blank, estimatedValue: "" }, none)).toEqual({});
  });

  it("refuses a future day, a non-date, and a value date without a value", () => {
    expect(
      reviewDateErrors({ estimatedValue: "5", valueUpdatedOn: "2999-01-01", verifiedOn: "" }, none),
    ).toEqual({
      valueUpdatedOn: "Value updated can't be in the future.",
    });
    expect(
      reviewDateErrors(
        { estimatedValue: "5", valueUpdatedOn: "", verifiedOn: "soon" },
        { estimatedValue: "5", valueUpdatedOn: "" },
      ),
    ).toEqual({
      verifiedOn: "Enter a date like 2024-03-14.",
    });
    expect(
      reviewDateErrors({ estimatedValue: "", valueUpdatedOn: "2025-01-01", verifiedOn: "" }, none),
    ).toEqual({
      valueUpdatedOn: "Value updated needs an estimated value.",
    });
    expect(
      reviewDateErrors(
        { estimatedValue: "0", valueUpdatedOn: "2025-01-01", verifiedOn: "2025-01-02" },
        none,
      ),
    ).toEqual({});
  });
});
