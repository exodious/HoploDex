import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SortMenu } from "./SortMenu";
import { SORT_OPTIONS } from "./types";
import type { ListSort } from "./types";

function renderMenu(value: ListSort) {
  const onChange = vi.fn();
  render(<SortMenu value={value} onChange={onChange} options={SORT_OPTIONS} />);
  return onChange;
}

describe("the Sort by menu (022 contracts/ui-sort.md §2, §3; 022 FR-002, FR-008, SC-004)", () => {
  it("names the field and its order on screen and in its accessible name", () => {
    renderMenu({ by: "estimated_value", direction: "desc" });
    const trigger = screen.getByRole("button", { name: "Sort by, Est. value, highest first" });
    expect(trigger).toHaveTextContent("Sort byEst. value");
  });

  it("words Make & model's orders A to Z and Z to A", () => {
    renderMenu({ by: "make_model", direction: "asc" });
    expect(screen.getByRole("button", { name: "Sort by, Make & model, a to z" })).toBeVisible();
  });

  it("offers the fields and the chosen field's two orders, its usual one first", async () => {
    const user = userEvent.setup();
    renderMenu({ by: "estimated_value", direction: "desc" });
    await user.click(screen.getByRole("button", { name: /^Sort by/ }));
    const items = screen.getAllByRole("menuitemradio");
    expect(items.map((item) => item.textContent)).toEqual([
      ...SORT_OPTIONS.map((option) => option.label),
      "Highest first",
      "Lowest first",
    ]);
    expect(screen.getByRole("menuitemradio", { name: "Est. value" })).toBeChecked();
    expect(screen.getByRole("menuitemradio", { name: "Highest first" })).toBeChecked();
  });

  it("applies a field's usual order when it is chosen", async () => {
    const user = userEvent.setup();
    const onChange = renderMenu({ by: "estimated_value", direction: "asc" });
    await user.click(screen.getByRole("button", { name: /^Sort by/ }));
    await user.click(screen.getByRole("menuitemradio", { name: "Date acquired" }));
    expect(onChange).toHaveBeenCalledWith({ by: "acquisition_date", direction: "desc" });
  });

  it("keeps the field when an order is chosen, by keyboard too", async () => {
    const user = userEvent.setup();
    const onChange = renderMenu({ by: "estimated_value", direction: "desc" });
    screen.getByRole("button", { name: /^Sort by/ }).focus();
    await user.keyboard("{Enter}");
    await screen.findByRole("menu");
    screen.getByRole("menuitemradio", { name: "Lowest first" }).focus();
    await user.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledWith({ by: "estimated_value", direction: "asc" });
  });
});

// 023 FR-016 (023 contracts/ui-review-dates.md §6).
describe("the Sort by menu's dates (023 US2-2, FR-016)", () => {
  it("offers Value updated and Last verified after Last changed", () => {
    expect(SORT_OPTIONS.map((option) => option.label).slice(-3)).toEqual([
      "Last changed",
      "Value updated",
      "Last verified",
    ]);
  });

  it("applies Oldest first when a date is chosen, and names it", async () => {
    const user = userEvent.setup();
    const onChange = renderMenu({ by: "make_model", direction: "asc" });
    await user.click(screen.getByRole("button", { name: /^Sort by/ }));
    await user.click(screen.getByRole("menuitemradio", { name: "Last verified" }));
    expect(onChange).toHaveBeenCalledWith({ by: "verified_on", direction: "asc" });
  });

  it("words the dates' orders oldest and newest first, the usual one first", async () => {
    const user = userEvent.setup();
    renderMenu({ by: "value_updated_on", direction: "asc" });
    const trigger = screen.getByRole("button", { name: "Sort by, Value updated, oldest first" });
    await user.click(trigger);
    const items = screen.getAllByRole("menuitemradio").map((item) => item.textContent);
    expect(items.slice(-2)).toEqual(["Oldest first", "Newest first"]);
  });
});
