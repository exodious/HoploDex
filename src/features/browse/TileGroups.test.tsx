import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import { captureAnchor, restoreAnchor } from "./scrollAnchor";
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
/** How many tiles across the grid is: COLUMNS unless a test says otherwise. */
let columns = COLUMNS;
/** What a row of tiles is tall, by its slot: TILE unless a test says otherwise. */
let tileHeight: (slot: number) => number = () => TILE;

/** Where a tile's row is in the page, from the rows and spacers before it. */
function docTop(li: HTMLElement): number {
  let y = 0;
  const counted = new Set<string>();
  for (const item of Array.from(li.parentElement!.children) as HTMLElement[]) {
    const slot = item.dataset.slot;
    if (slot === li.dataset.slot) return y;
    if (slot === undefined) {
      y += parseFloat(/calc\(([\d.]+)px/.exec(item.style.height)?.[1] ?? "0");
    } else if (!counted.has(slot)) {
      counted.add(slot);
      y += tileHeight(Number(slot)) + GAP;
    }
  }
  return y;
}

beforeEach(() => {
  scrolled = 0;
  columns = COLUMNS;
  tileHeight = () => TILE;
  Object.defineProperty(window, "scrollY", { get: () => scrolled, configurable: true });
  vi.spyOn(window, "scrollTo").mockImplementation(((_x: number, y: number) => {
    scrolled = y;
  }) as typeof window.scrollTo);
  // The grid's own style says what the browser would; every other element's is jsdom's.
  const real = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((el, pseudo) => {
    const style = real(el, pseudo);
    if (el.classList.contains("hd-tiles")) {
      Object.defineProperty(style, "gridTemplateColumns", {
        value: Array(columns).fill("220px").join(" "),
      });
      Object.defineProperty(style, "rowGap", { value: `${GAP}px` });
    }
    return style;
  });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const el = this as HTMLElement;
    const slotted = el.tagName === "LI" && el.dataset.slot !== undefined;
    const top = slotted
      ? docTop(el) - scrolled
      : el.classList.contains("hd-browse") || el.tagName === "UL"
        ? -scrolled
        : 0;
    const height = slotted ? tileHeight(Number(el.dataset.slot)) : 0;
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

function tiles(groups: TileGroup<Item>[], layoutKey = "") {
  return (
    <TileGroups<Item>
      groups={groups}
      rowKey={(item) => item.id}
      layoutKey={layoutKey}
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

  it("keeps the tile at the top of the view in place when the tiles take fewer columns", async () => {
    const groups = [{ key: "All", rows: items(0, 4000) }];
    const { rerender } = render(tiles(groups, "wide"));
    // Row 500 of four tiles at the top of the view: tiles 2,000 to 2,003.
    await scrollTo(500 * (TILE + GAP));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Tile 2000" })).toBeInTheDocument(),
    );

    // The window narrows to three tiles across, so tile 2,000 is in row 666.
    columns = 3;
    rerender(tiles(groups, "narrow"));

    await waitFor(() => expect(scrolled).toBe(666 * (TILE + GAP)));
    const tile = screen.getByRole("button", { name: "Tile 2000" }).closest("li")!;
    expect(tile.getBoundingClientRect().top).toBe(0);
  });

  it("keeps the tile that has the focus drawn when the tiles take fewer columns", async () => {
    const groups = [{ key: "All", rows: items(0, 4000) }];
    const { rerender } = render(tiles(groups, "wide"));
    // Tile 402 is in row 100 of four tiles across.
    await scrollTo(100 * (TILE + GAP));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Tile 402" })).toBeInTheDocument(),
    );
    act(() => screen.getByRole("button", { name: "Tile 402" }).focus());
    await scrollTo(900 * (TILE + GAP));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Tile 3600" })).toBeInTheDocument(),
    );

    // Three tiles across put tile 402 in row 134, where rows 97 to 103 hold tiles 291 to 311.
    columns = 3;
    rerender(tiles(groups, "narrow"));

    await waitFor(() => expect(scrolled).toBe(1200 * (TILE + GAP)));
    const tile = screen.getByRole("button", { name: "Tile 402" });
    expect(tile).toHaveFocus();
    expect(tile.closest("li")).toHaveAttribute("data-slot", "134");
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

  describe("measured heights", () => {
    // The first 100 rows of tiles are 400px tall, the rest 150: both unlike the
    // 300px a row is taken to be before it is measured.
    const high = (slot: number) => (slot < 100 ? 400 : 150);
    const grid = (seen?: Set<number>) => (
      <TileGroups<Item>
        groups={[{ key: "All", rows: items(0, 4000) }]}
        rowKey={(item) => item.id}
        layoutKey=""
        renderTile={(item) => {
          seen?.add(item.id);
          return <button type="button">{`Tile ${item.id}`}</button>;
        }}
      />
    );
    const topOf = (id: number) =>
      screen
        .getByRole("button", { name: `Tile ${id}` })
        .closest("li")!
        .getBoundingClientRect().top;

    it("moves the page by what the rows measured above the view change, so the row at the top stays", async () => {
      tileHeight = high;
      render(grid());
      await waitFor(() => expect(drawn()).toBeGreaterThan(0));
      await scrollTo(500 * (400 + GAP));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Tile 2000" })).toBeInTheDocument(),
      );

      expect(scrolled).toBeLessThan(500 * (400 + GAP));
      expect(topOf(2000)).toBeCloseTo(0, 0);
    });

    it("keeps the heights of rows that were drawn once they are not", async () => {
      tileHeight = high;
      const seen = new Set<number>();
      render(grid(seen));
      await waitFor(() => expect(drawn()).toBeGreaterThan(0));
      await scrollTo(300 * (400 + GAP));
      await waitFor(() => expect(drawn()).toBeGreaterThan(0));
      await waitFor(() => expect(document.querySelector("li[data-slot='300']")).not.toBeNull());
      expect(screen.queryByRole("button", { name: "Tile 0" })).not.toBeInTheDocument();

      const first = Number(document.querySelector<HTMLElement>("li[data-slot]")!.dataset.slot);
      const slots = new Set([...seen].map((id) => Math.floor(id / COLUMNS)));
      const mean = [...slots].reduce((sum, slot) => sum + high(slot) + GAP, 0) / slots.size;
      const known = [...slots].filter((slot) => slot < first);
      const spacer = document.querySelector<HTMLElement>(".hd-tiles__spacer")!;
      // The spacer is as tall as the rows it stands for, less the grid's gap.
      const height = parseFloat(/calc\(([\d.]+)px/.exec(spacer.style.height)![1]);
      const rest =
        (height - known.reduce((sum, slot) => sum + high(slot) + GAP, 0)) / (first - known.length);
      expect(Math.abs(rest - mean)).toBeLessThanOrEqual(1);
    });

    it("goes back to the row of tiles that was at the top of the view when the grid is drawn again", async () => {
      tileHeight = high;
      const before = render(grid());
      await waitFor(() => expect(drawn()).toBeGreaterThan(0));
      await scrollTo(500 * (400 + GAP) + 50);
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Tile 2000" })).toBeInTheDocument(),
      );
      const anchor = captureAnchor();
      expect(anchor?.key).toBe(2000);
      expect(anchor?.offset).toBeCloseTo(-50, 0);
      before.unmount();
      expect(captureAnchor()).toBeNull();

      scrolled = 0;
      render(grid());
      await waitFor(() => expect(drawn()).toBeGreaterThan(0));
      await act(async () => {
        expect(restoreAnchor(anchor!)).toBe(true);
      });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Tile 2000" })).toBeInTheDocument(),
      );
      expect(topOf(2000)).toBeCloseTo(-50, 0);
    });
  });
});
