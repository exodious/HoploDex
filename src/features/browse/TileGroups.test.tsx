import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import { TileGroups } from "./TileGroups";
import type { TileGroup } from "./TileGroups";

// Issue #109: only the rows of tiles near the viewport are drawn. jsdom has no
// layout, so these tests give the grid one: four tiles across, each row of
// tiles TILE px tall with a GAP between rows, and the page scrolled to `scrolled`.

const TILE = 300;
const GAP = 16;
const COLUMNS = 4;
const VIEWPORT = 768; // jsdom's window.innerHeight

interface Item {
  id: number;
}

const items = (from: number, to: number): Item[] =>
  Array.from({ length: to - from }, (_, i) => ({ id: from + i }));

let scrolled = 0;

beforeEach(() => {
  scrolled = 0;
  // The grid's own style says what the browser would; every other element's is jsdom's.
  const real = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((el, pseudo) => {
    const style = real(el, pseudo);
    if (el.classList.contains("hd-tiles")) {
      Object.defineProperty(style, "gridTemplateColumns", {
        value: Array(COLUMNS).fill("220px").join(" "),
      });
      Object.defineProperty(style, "rowGap", { value: `${GAP}px` });
    }
    return style;
  });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const el = this as HTMLElement;
    const top = el.classList.contains("hd-browse") || el.tagName === "UL" ? -scrolled : 0;
    const height = el.tagName === "LI" && el.dataset.slot !== undefined ? TILE : 0;
    return {
      top,
      height,
      bottom: top + height,
      left: 0,
      right: 0,
      width: 0,
      x: 0,
      y: top,
    } as DOMRect;
  });
});

afterEach(() => {
  vi.restoreAllMocks();
});

async function scrollTo(y: number) {
  scrolled = y;
  await act(async () => {
    window.dispatchEvent(new Event("scroll"));
    await new Promise((resolve) => requestAnimationFrame(() => resolve(null)));
  });
}

function tiles(groups: TileGroup<Item>[]) {
  return (
    <TileGroups<Item>
      groups={groups}
      rowKey={(item) => item.id}
      layoutKey=""
      renderTile={(item) => <button type="button">{`Tile ${item.id}`}</button>}
    />
  );
}

const drawn = () => document.querySelectorAll("li[data-slot]").length;

describe("TileGroups (issue #109)", () => {
  it("draws a few rows of tiles of a thousand, and one spacer for the rest", async () => {
    render(tiles([{ key: "All", rows: items(0, 1000) }]));

    await waitFor(() => expect(drawn()).toBeGreaterThan(0));
    expect(drawn()).toBeLessThanOrEqual(80);
    expect(drawn() % COLUMNS).toBe(0);
    expect(screen.getByRole("button", { name: "Tile 0" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tile 999" })).not.toBeInTheDocument();
    const spacers = document.querySelectorAll<HTMLElement>(".hd-tiles__spacer");
    expect(spacers).toHaveLength(1);
    expect(spacers[0]).toHaveAttribute("aria-hidden", "true");
  });

  it("makes the spacer as tall as the rows of tiles it stands for, less the grid's gap", async () => {
    render(tiles([{ key: "All", rows: items(0, 1000) }]));
    await waitFor(() => expect(drawn()).toBeGreaterThan(0));

    const rowsDrawn = drawn() / COLUMNS;
    const rows = 250;
    const spacer = document.querySelector<HTMLElement>(".hd-tiles__spacer")!;
    const pitch = TILE + GAP;
    expect(spacer.style.height).toBe(`calc(${(rows - rowsDrawn) * pitch}px - var(--hd-tiles-gap))`);
  });

  it("tells each tile its place in the group", async () => {
    render(tiles([{ key: "All", rows: items(0, 12) }]));
    await waitFor(() => expect(drawn()).toBe(12));

    const third = screen.getByRole("button", { name: "Tile 2" }).closest("li")!;
    expect(third).toHaveAttribute("aria-posinset", "3");
    expect(third).toHaveAttribute("aria-setsize", "12");
    expect(third).toHaveAttribute("data-slot", "0");
    expect(screen.getByRole("button", { name: "Tile 4" }).closest("li")).toHaveAttribute(
      "data-slot",
      "1",
    );
  });

  it("draws the end of the list when it is scrolled to", async () => {
    render(tiles([{ key: "All", rows: items(0, 1000) }]));
    await waitFor(() => expect(drawn()).toBeGreaterThan(0));

    await scrollTo(250 * (TILE + GAP) - VIEWPORT);

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Tile 999" })).toBeInTheDocument(),
    );
    expect(screen.queryByRole("button", { name: "Tile 0" })).not.toBeInTheDocument();
    expect(drawn()).toBeLessThanOrEqual(100);
  });

  it("keeps the tile that has the focus drawn when the window moves on", async () => {
    render(tiles([{ key: "All", rows: items(0, 1000) }]));
    await waitFor(() => expect(drawn()).toBeGreaterThan(0));

    const tile = screen.getByRole("button", { name: "Tile 5" });
    act(() => tile.focus());
    await scrollTo(200 * (TILE + GAP));

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Tile 800" })).toBeInTheDocument(),
    );
    expect(screen.getByRole("button", { name: "Tile 5" })).toHaveFocus();
  });

  it("keeps each group's heading and its name, drawn or not", () => {
    render(
      tiles([
        { key: "a", label: "Alpha", heading: <h2>Alpha</h2>, rows: items(0, 400) },
        { key: "b", label: "Beta", heading: <h2>Beta</h2>, rows: items(400, 800) },
      ]),
    );

    expect(screen.getByRole("region", { name: "Alpha" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Beta" })).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 })).toHaveLength(2);
  });
});
