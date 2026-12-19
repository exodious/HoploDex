import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { ConflictRows } from "./ConflictRows";
import { conflict } from "./testData";

// 042 FR-008: each row is named by the words the backend sends for its field
// group, which are the ones the rest of the app uses (031).

describe("042 US3 - Settle a Conflict", () => {
  it("names a row and its choices by the field group's words", () => {
    render(
      <ConflictRows
        rows={[conflict({ fieldGroup: "value", groupLabel: "Estimated value" })]}
        chosen={{}}
        onChoose={vi.fn()}
        otherName={(row) => row.from}
      />,
    );
    expect(screen.getByRole("rowheader", { name: "Estimated value" })).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Glock 19: Estimated value" })).toBeVisible();
  });
});
