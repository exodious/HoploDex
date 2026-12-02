import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FilterMenu, ResetAllButton } from "./FilterMenu";
import { filtersOn } from "./types";
import type { Filters } from "./types";

const PERIODS = { valueMonths: 12, verificationMonths: 6 };

function renderMenu(filters: Filters, noun: "firearms" | "accessories" = "firearms") {
  const onChange = vi.fn();
  render(<FilterMenu noun={noun} periods={PERIODS} {...filters} onChange={onChange} />);
  return onChange;
}

describe("FilterMenu (021 contracts/ui-filters.md §2)", () => {
  // 021 FR-006, SC-004: the button says how many filters are on.
  it("names how many filters are on, on screen and in its accessible name", () => {
    renderMenu({
      includeDisposed: false,
      photos: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
    });
    const none = screen.getByRole("button", { name: "Filter, None" });
    expect(none).toHaveTextContent("FilterNone");
  });

  it("counts a photo choice and shown disposed records each as one filter on", () => {
    expect(
      filtersOn({
        includeDisposed: false,
        photos: "any",
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      }),
    ).toBe(0);
    expect(
      filtersOn({
        includeDisposed: false,
        photos: "without",
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      }),
    ).toBe(1);
    expect(
      filtersOn({
        includeDisposed: true,
        photos: "any",
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      }),
    ).toBe(1);
    expect(
      filtersOn({
        includeDisposed: true,
        photos: "with",
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      }),
    ).toBe(2);
    renderMenu({
      includeDisposed: true,
      photos: "with",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
    });
    expect(screen.getByRole("button", { name: "Filter, 2 on" })).toHaveTextContent("Filter2 on");
  });

  // 021 FR-001, FR-013: two headed groups, the current choices checked.
  it("holds the disposed and photo choices with the current ones checked", async () => {
    const user = userEvent.setup();
    renderMenu(
      {
        includeDisposed: false,
        photos: "without",
        valueUpdated: "any",
        lastVerified: "any",
        storageLocation: "any",
      },
      "accessories",
    );
    await user.click(screen.getByRole("button", { name: "Filter, 1 on" }));

    const disposed = await screen.findByRole("group", { name: "Disposed accessories" });
    const photos = screen.getByRole("group", { name: "Photos" });
    const names = (group: HTMLElement) =>
      within(group)
        .getAllByRole("menuitemradio")
        .map((item) => [item.textContent, item.getAttribute("aria-checked")]);
    expect(names(disposed)).toEqual([
      ["Hide", "true"],
      ["Show", "false"],
    ]);
    expect(names(photos)).toEqual([
      ["Any", "false"],
      ["With photos", "false"],
      ["Without photos", "true"],
    ]);
  });

  // 021 FR-006, SC-004: operable by keyboard alone.
  it("chooses a photo filter by keyboard", async () => {
    const user = userEvent.setup();
    const onChange = renderMenu({
      includeDisposed: false,
      photos: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
    });
    screen.getByRole("button", { name: "Filter, None" }).focus();
    await user.keyboard("{Enter}");
    // The menu opens on the checked item, Hide; then Show, Any, With photos.
    const hide = await screen.findByRole("menuitemradio", { name: "Hide" });
    await waitFor(() => expect(hide).toHaveFocus());
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(screen.getByRole("menuitemradio", { name: "With photos" })).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledWith({ photos: "with" });
  });

  it("shows disposed records when Show is chosen", async () => {
    const user = userEvent.setup();
    const onChange = renderMenu({
      includeDisposed: false,
      photos: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
    });
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Show" }));
    expect(onChange).toHaveBeenCalledWith({ includeDisposed: true });
  });
});

// 023 FR-014 (023 contracts/ui-review-dates.md §6).
describe("FilterMenu's date choices (023 US2-1, US4-2)", () => {
  const none = {
    includeDisposed: false,
    photos: "any",
    valueUpdated: "any",
    lastVerified: "any",
    storageLocation: "any",
  } as const;

  it("offers each date's Any and Over <period> ago, worded with the database's periods", async () => {
    const user = userEvent.setup();
    renderMenu({ ...none, lastVerified: "over" });
    await user.click(screen.getByRole("button", { name: "Filter, 1 on" }));
    const names = (group: string) =>
      within(screen.getByRole("group", { name: group }))
        .getAllByRole("menuitemradio")
        .map((item) => [item.textContent, item.getAttribute("aria-checked")]);
    expect(await screen.findByRole("group", { name: "Value updated" })).toBeInTheDocument();
    expect(names("Value updated")).toEqual([
      ["Any", "true"],
      ["Over a year ago", "false"],
    ]);
    expect(names("Last verified")).toEqual([
      ["Any", "false"],
      ["Over 6 months ago", "true"],
    ]);
  });

  it("counts each date filter as one on, and chooses one", async () => {
    expect(filtersOn({ ...none, valueUpdated: "over", lastVerified: "over" })).toBe(2);
    const user = userEvent.setup();
    const onChange = renderMenu({ ...none });
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Over a year ago" }));
    expect(onChange).toHaveBeenCalledWith({ valueUpdated: "over" });
  });
});

describe("ResetAllButton (021 contracts/ui-filters.md §3)", () => {
  it("is shown only while there is something to reset, and resets on a click", async () => {
    const user = userEvent.setup();
    const onReset = vi.fn();
    const { rerender } = render(<ResetAllButton visible={false} onReset={onReset} />);
    expect(screen.queryByRole("button", { name: "Reset all" })).not.toBeInTheDocument();

    rerender(<ResetAllButton visible onReset={onReset} />);
    const button = screen.getByRole("button", { name: "Reset all" });
    expect(button).toHaveAttribute("title", "Clear the search and reset the filters");
    await user.click(button);
    expect(onReset).toHaveBeenCalledTimes(1);
  });
});

// 029 FR-006: the storage location choice.
describe("FilterMenu's storage location group (029 FR-006)", () => {
  const none = {
    includeDisposed: false,
    photos: "any",
    valueUpdated: "any",
    lastVerified: "any",
    storageLocation: "any",
  } as const;
  const locations = [
    { id: 1, name: "Cabin", notes: null },
    { id: 2, name: "Home", notes: null },
  ];

  it("offers Any, each location and No storage location, with the current choice checked", async () => {
    const user = userEvent.setup();
    render(
      <FilterMenu
        noun="firearms"
        periods={PERIODS}
        {...none}
        storageLocation={{ at: 2 }}
        locations={locations}
        onChange={vi.fn()}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Filter, 1 on" }));
    const group = await screen.findByRole("group", { name: "Storage location" });
    expect(
      within(group)
        .getAllByRole("menuitemradio")
        .map((item) => [item.textContent, item.getAttribute("aria-checked")]),
    ).toEqual([
      ["Any", "false"],
      ["Cabin", "false"],
      ["Home", "true"],
      ["No storage location", "false"],
    ]);
  });

  it("reports the choice as a filter, and counts it as one on", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(
      <FilterMenu
        noun="accessories"
        periods={PERIODS}
        {...none}
        locations={locations}
        onChange={onChange}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Cabin" }));
    expect(onChange).toHaveBeenLastCalledWith({ storageLocation: { at: 1 } });
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "No storage location" }));
    expect(onChange).toHaveBeenLastCalledWith({ storageLocation: "none" });
    expect(filtersOn({ ...none, storageLocation: "none" })).toBe(1);
  });

  it("leaves the group out until there is a location to choose", async () => {
    const user = userEvent.setup();
    renderMenu({ ...none });
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await screen.findByRole("group", { name: "Photos" });
    expect(screen.queryByRole("group", { name: "Storage location" })).not.toBeInTheDocument();
  });
});
