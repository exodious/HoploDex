import { useCallback, useLayoutEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useFocusPin, useRowWindow } from "./useRowWindow";
import type { Measured } from "./useRowWindow";
import { rangesIn, segmentsOf, spanHeight } from "./windowFlow";

export interface TileGroup<Row> {
  key: string;
  /** The group's accessible name, when the tiles are grouped. */
  label?: string;
  /** The group's heading, when the tiles are grouped. */
  heading?: ReactNode;
  rows: Row[];
}

export interface TileGroupsProps<Row> {
  /** Keep this the same between renders unless the rows change: each new array
   * places every tile again. */
  groups: TileGroup<Row>[];
  rowKey: (row: Row) => string | number;
  /** The tile's card, which goes in its list item. */
  renderTile: (row: Row) => ReactNode;
  /** Changes when what the tiles show changes their height (the sort line, the
   * review lines), so the heights measured so far are dropped. */
  layoutKey: string;
}

/** What a row of tiles is before any has been measured (a photo and four
 * lines). */
const TILE_ROW_ESTIMATE = 300;
/** Rows of tiles the window moves by. */
const TILE_ROW_STEP = 8;

/** How many tiles fit across a grid, as the browser laid it out. */
function columnsOf(grid: Element): number {
  const tracks = getComputedStyle(grid).gridTemplateColumns.split(" ").filter(Boolean);
  return Math.max(1, tracks.length);
}

/** The tile layout of the collection and the Accessories page: a grid of tiles
 * for each group, under the group's heading.
 *
 * Only the tiles near the viewport are drawn (issue #109, `useRowWindow`), by
 * rows of the grid: how many tiles make a row follows the window's width, which
 * is read from the grid itself. A spacer, as tall as the rows it replaces, stands
 * in for each stretch of a group left out. The tile that has the keyboard focus
 * stays drawn. */
export function TileGroups<Row>({ groups, rowKey, renderTile, layoutKey }: TileGroupsProps<Row>) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(4);
  const counts = groups.map((group) => Math.ceil(group.rows.length / columns));
  const measure = useCallback((): Measured => {
    const root = rootRef.current;
    const grids = root ? Array.from(root.querySelectorAll<HTMLElement>("ul.hd-tiles")) : [];
    const gap = grids[0] ? parseFloat(getComputedStyle(grids[0]).rowGap) || 0 : 0;
    const top = root?.getBoundingClientRect().top ?? 0;
    const chrome: number[] = [];
    const slots: Measured["slots"] = [];
    let end = top;
    grids.forEach((grid, group) => {
      const box = grid.getBoundingClientRect();
      // Where the group's heading and margin end and its tiles start. The
      // flow counts a gap after the last row of tiles, which the grid hasn't.
      chrome.push(box.top - end);
      end = box.bottom + gap;
      const seen = new Set<string>();
      for (const item of Array.from(grid.children) as HTMLElement[]) {
        const slot = item.dataset.slot;
        if (slot === undefined || seen.has(slot)) continue;
        seen.add(slot);
        slots.push([group, Number(slot), item.getBoundingClientRect().height + gap]);
      }
    });
    return { origin: 0, chrome, slots };
  }, []);
  const locate = (key: string | number): [number, number] | null => {
    for (let group = 0; group < groups.length; group += 1) {
      const tile = groups[group].rows.findIndex((row) => rowKey(row) === key);
      if (tile >= 0) return [group, Math.floor(tile / columns)];
    }
    return null;
  };
  const { flow, win } = useRowWindow({
    containerRef: rootRef,
    groups,
    counts,
    keyOf: (group, slot) => rowKey(groups[group].rows[slot * columns]),
    locate,
    measure,
    estimate: TILE_ROW_ESTIMATE,
    step: TILE_ROW_STEP,
    resetKey: `${columns}:${layoutKey}`,
  });
  const [pin, focusHandlers] = useFocusPin(
    (group, slot) => rowKey(groups[group].rows[Number(slot.dataset.tile)]),
    locate,
  );

  // The window's width decides how many tiles make a row. A change in it builds
  // the flow again (`useRowWindow`), which is when this reads it.
  useLayoutEffect(() => {
    const grid = rootRef.current?.querySelector("ul.hd-tiles");
    if (grid) setColumns((was) => (was === columnsOf(grid) ? was : columnsOf(grid)));
  }, [flow]);

  return (
    <div className="hd-browse" ref={rootRef} {...focusHandlers}>
      {groups.map((group, index) => (
        <section key={group.key} className="hd-group" aria-label={group.label}>
          {group.heading}
          <ul className="hd-tiles" data-group={index}>
            {segmentsOf(counts[index], rangesIn(flow, index, win, pin)).flatMap((segment) =>
              segment.mounted
                ? group.rows.slice(segment.from * columns, segment.to * columns).map((row, i) => {
                    const tile = segment.from * columns + i;
                    return (
                      <li
                        key={rowKey(row)}
                        data-slot={Math.floor(tile / columns)}
                        data-tile={tile}
                        aria-posinset={tile + 1}
                        aria-setsize={group.rows.length}
                      >
                        {renderTile(row)}
                      </li>
                    );
                  })
                : [
                    <li
                      key={`gap-${segment.from}`}
                      className="hd-tiles__spacer"
                      aria-hidden
                      // The rows' heights each include the gap below them, which the
                      // last row of the stretch shares with the row after it.
                      style={{
                        height: `calc(${spanHeight(flow, index, segment.from, segment.to)}px - var(--hd-tiles-gap))`,
                      }}
                    />,
                  ],
            )}
          </ul>
        </section>
      ))}
    </div>
  );
}
