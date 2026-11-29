import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FilterMenu, ResetAllButton } from "./FilterMenu";
import { filtersOn } from "./types";
import type { Filters } from "./types";

function renderMenu(filters: Filters, noun: "firearms" | "accessories" = "firearms") {
  const onChange = vi.fn();
  render(<FilterMenu noun={noun} {...filters} onChange={onChange} />);
  return onChange;
}

describe("FilterMenu (021 contracts/ui-filters.md §2)", () => {
  // 021 FR-006, SC-004: the button says how many filters are on.
  it("names how many filters are on, on screen and in its accessible name", () => {
    renderMenu({ includeDisposed: false, photos: "any" });
    const none = screen.getByRole("button", { name: "Filter, None" });
    expect(none).toHaveTextContent("FilterNone");
  });

  it("counts a photo choice and shown disposed records each as one filter on", () => {
    expect(filtersOn({ includeDisposed: false, photos: "any" })).toBe(0);
    expect(filtersOn({ includeDisposed: false, photos: "without" })).toBe(1);
    expect(filtersOn({ includeDisposed: true, photos: "any" })).toBe(1);
    expect(filtersOn({ includeDisposed: true, photos: "with" })).toBe(2);
    renderMenu({ includeDisposed: true, photos: "with" });
    expect(screen.getByRole("button", { name: "Filter, 2 on" })).toHaveTextContent("Filter2 on");
  });

  // 021 FR-001, FR-013: two headed groups, the current choices checked.
  it("holds the disposed and photo choices with the current ones checked", async () => {
    const user = userEvent.setup();
    renderMenu({ includeDisposed: false, photos: "without" }, "accessories");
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
    const onChange = renderMenu({ includeDisposed: false, photos: "any" });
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
    const onChange = renderMenu({ includeDisposed: false, photos: "any" });
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Show" }));
    expect(onChange).toHaveBeenCalledWith({ includeDisposed: true });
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
