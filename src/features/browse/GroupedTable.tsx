import { memo, useCallback, useId, useRef } from "react";
import type { ReactNode } from "react";
import { Checkbox } from "../../components";
import { useFocusPin, useRowWindow } from "./useRowWindow";
import type { Measured } from "./useRowWindow";
import { rangesIn, segmentsOf, spanHeight } from "./windowFlow";

/** One column of a {@link GroupedTable}. The page chooses the columns, so it
 * drops the ones a grouping makes redundant; the table lays out whatever it
 * is given, the same for every group. */
export interface TableColumn<Row> {
  /** Names the column; the column's cells and heading carry `hd-col--{id}`. */
  id: string;
  header: ReactNode;
  /** The column's CSS width in every group. A column without one takes the
   * width the others leave over (`table-layout: fixed`). */
  width?: string;
  /** Right-aligned figures (`hd-table__num`). */
  numeric?: boolean;
  /** Left out below 56.25em (900px at the default text size), heading, cells and `<col>` together
   * (`hd-col--narrow-hidden`), whatever the grouping. */
  narrowHidden?: boolean;
  /** Left out below 50em (`hd-col--narrowest-hidden`), as `narrowHidden` is
   * below 56.25em: below 800 CSS px the list keeps the record's name and its
   * value (033 FR-008). */
  narrowestHidden?: boolean;
  /** Extra class for the column's cells. */
  cellClassName?: string;
  cell: (row: Row) => ReactNode;
}

export interface TableGroup<Row> {
  key: string;
  /** What the group's title row says, before its count. */
  title: ReactNode;
  /** Every row the group has. Only those near the viewport are drawn. */
  rows: Row[];
}

export interface GroupedTableProps<Row> {
  /** Keep this array and `onRowClick` the same between renders unless they
   * really change: a row re-renders only when one of them does or its own row
   * object is a new one, so the rows that scroll into view render and the ones
   * already drawn don't (issue #51). */
  columns: TableColumn<Row>[];
  /** Keep this the same between renders unless the rows change: each new array
   * places every row again. */
  groups: TableGroup<Row>[];
  /** Whether to give each group a title row. Ungrouped, there is one group
   * and no title. */
  grouped: boolean;
  rowKey: (row: Row) => string | number;
  /** Rows that are muted, as a disposed record is. */
  isMuted?: (row: Row) => boolean;
  onRowClick: (row: Row) => void;
  className?: string;
  /** 023 FR-007: a first column of boxes that select rows. Keep `toggle` and
   * `label` the same between renders, as `columns`, so a row renders again
   * only when its own box changes. */
  selection?: RowSelection<Row>;
}

/** What the selection column needs (023 research.md §7). */
export interface RowSelection<Row> {
  isSelected: (row: Row) => boolean;
  toggle: (row: Row, on: boolean) => void;
  /** The box's accessible name: "Select <record name>". */
  label: (row: Row) => string;
}

/** A column's class names, for its heading, cells and `<col>`. */
function cls<Row>(column: TableColumn<Row>, ...more: (string | false | undefined)[]): string {
  return [
    `hd-col--${column.id}`,
    column.narrowHidden && "hd-col--narrow-hidden",
    !column.narrowHidden && column.narrowestHidden && "hd-col--narrowest-hidden",
    ...more,
  ]
    .filter(Boolean)
    .join(" ");
}

interface RowProps<Row> {
  row: Row;
  muted: boolean;
  columns: TableColumn<Row>[];
  onRowClick: (row: Row) => void;
  /** The row's place in its group, which a measurement and the focus go by. */
  slot: number;
  /** The row's number in the whole table, of all that `aria-rowcount` says. */
  rowIndex: number;
  /** Set when the table has a selection column. */
  selected?: boolean;
  toggle?: (row: Row, on: boolean) => void;
  label?: (row: Row) => string;
}

/** One row. Memoized, so a window that moves renders only the rows that come
 * into it, not all of those already drawn (issue #51): a row renders again only
 * when its row object, `muted`, `columns` or `onRowClick` is a new one. The list
 * pages keep each row's object and their columns and callbacks across renders
 * for this. */
const GroupedTableRow = memo(function GroupedTableRow<R>({
  row,
  muted,
  columns,
  onRowClick,
  slot,
  rowIndex,
  selected,
  toggle,
  label,
}: RowProps<R>) {
  return (
    <tr
      className={muted ? "hd-row hd-row--disposed" : "hd-row"}
      data-slot={slot}
      aria-rowindex={rowIndex}
      onClick={() => onRowClick(row)}
    >
      {toggle && label && (
        // The box selects without opening the record.
        <td className="hd-col--select" onClick={(e) => e.stopPropagation()}>
          <Checkbox
            label={label(row)}
            hideLabel
            checked={selected === true}
            onCheckedChange={(on) => toggle(row, on)}
          />
        </td>
      )}
      {columns.map((column) => (
        <td
          key={column.id}
          className={cls(column, column.numeric && "hd-table__num hd-num", column.cellClassName)}
        >
          {column.cell(row)}
        </td>
      ))}
    </tr>
  );
}) as <R>(props: RowProps<R>) => ReactNode;

/** What a row is before any has been measured: the usual row, with its photo. */
const ROW_ESTIMATE = 64;
/** Rows the window moves by. */
const ROW_STEP = 30;

/** The list layout of the collection and the Accessories page (issue #51): one
 * table for the whole page, so every group's columns line up. Its heading row
 * sticks below the top bar, and the current group's title row sticks under it,
 * until the next group's title takes its place (`collection.css`, "List
 * view"). Each group is its own labeled `<tbody>` (a row group) that opens
 * with its title row.
 *
 * Only the rows near the viewport are drawn (issue #109, `useRowWindow`): a
 * blank spacer row stands in for each stretch of a group left out, as tall as
 * the rows it replaces, so the table is as tall as the whole list and the
 * sticky rows work throughout. Every row says its place in the table
 * (`aria-rowindex`, with the table's `aria-rowcount`), so a reader hears it as
 * row 4,512 of 10,000. The row that has the keyboard focus stays drawn. */
export function GroupedTable<Row>({
  columns,
  groups,
  grouped,
  rowKey,
  isMuted,
  onRowClick,
  className,
  selection,
}: GroupedTableProps<Row>) {
  const idPrefix = useId();
  const tableRef = useRef<HTMLTableElement>(null);
  const counts = groups.map((group) => group.rows.length);
  const measure = useCallback((): Measured => {
    const table = tableRef.current;
    const bodies = table ? Array.from(table.tBodies) : [];
    const slots: Measured["slots"] = [];
    const chrome: number[] = [];
    bodies.forEach((body, group) => {
      chrome.push(grouped ? (body.rows[0]?.getBoundingClientRect().height ?? 0) : 0);
      for (const row of Array.from(body.rows)) {
        if (row.dataset.slot !== undefined) {
          slots.push([group, Number(row.dataset.slot), row.getBoundingClientRect().height]);
        }
      }
    });
    const top = table?.getBoundingClientRect().top ?? 0;
    const origin = bodies[0] ? bodies[0].getBoundingClientRect().top - top : 0;
    return { origin, chrome, slots };
  }, [grouped]);
  // The columns change with whatever changes a row's height (the grouping, the
  // sort line, the review lines), so the heights measured under the old ones go.
  const layout = useRef({ columns, id: 0 });
  if (layout.current.columns !== columns) {
    layout.current = { columns, id: layout.current.id + 1 };
  }
  const locate = (key: string | number): [number, number] | null => {
    for (let group = 0; group < groups.length; group += 1) {
      const slot = groups[group].rows.findIndex((row) => rowKey(row) === key);
      if (slot >= 0) return [group, slot];
    }
    return null;
  };
  const { flow, win } = useRowWindow({
    containerRef: tableRef,
    groups,
    counts,
    keyOf: (group, slot) => rowKey(groups[group].rows[slot]),
    locate,
    measure,
    estimate: ROW_ESTIMATE,
    step: ROW_STEP,
    resetKey: layout.current.id,
  });
  const [pin, focusHandlers] = useFocusPin(
    (group, slot) => rowKey(groups[group].rows[Number(slot.dataset.slot)]),
    locate,
  );
  const hiddenCount = columns.filter((column) => column.narrowHidden).length;
  const narrowestCount = columns.filter(
    (column) => !column.narrowHidden && column.narrowestHidden,
  ).length;
  const selectable = selection !== undefined;
  const colSpan = columns.length - hiddenCount - narrowestCount + (selectable ? 1 : 0);
  // The heading row is row 1; a group's title row, when there are titles, and
  // its rows follow the rows and titles of the groups before it.
  const rowCount = 1 + (grouped ? groups.length : 0) + flow.total;
  return (
    <div className="hd-browse" {...focusHandlers}>
      <table
        ref={tableRef}
        className={className ? `hd-table ${className}` : "hd-table"}
        aria-rowcount={rowCount}
      >
        <colgroup>
          {selectable && <col className="hd-col--select" />}
          {columns.map((column) => (
            <col
              key={column.id}
              className={cls(column)}
              style={column.width ? { width: column.width } : undefined}
            />
          ))}
        </colgroup>
        <thead>
          <tr aria-rowindex={1}>
            {selectable && (
              <th scope="col" className="hd-col--select">
                <span className="hd-sr-only">Select</span>
              </th>
            )}
            {columns.map((column) => (
              <th
                key={column.id}
                scope="col"
                className={cls(column, column.numeric && "hd-table__num")}
              >
                {column.header}
              </th>
            ))}
          </tr>
        </thead>
        {groups.map((group, index) => {
          const titleId = `${idPrefix}-group-${index}`;
          const before = 1 + (grouped ? index : 0) + flow.starts[index];
          return (
            <tbody
              key={group.key}
              aria-labelledby={grouped ? titleId : undefined}
              data-group={index}
            >
              {grouped && (
                <tr className="hd-group-row" aria-rowindex={before + 1}>
                  <td colSpan={colSpan}>
                    <h2 className="hd-group__title">
                      <span id={titleId}>{group.title}</span>
                      <span className="hd-group__count hd-num">{group.rows.length}</span>
                    </h2>
                  </td>
                  {hiddenCount > 0 && (
                    // Covers the narrow-hidden columns while they show; in a narrow
                    // window it goes with them. A title cell spanning them all
                    // would make the table grow a column of its own there.
                    <td colSpan={hiddenCount} className="hd-col--narrow-hidden" aria-hidden />
                  )}
                  {narrowestCount > 0 && (
                    <td colSpan={narrowestCount} className="hd-col--narrowest-hidden" aria-hidden />
                  )}
                </tr>
              )}
              {segmentsOf(group.rows.length, rangesIn(flow, index, win, pin)).flatMap((segment) =>
                segment.mounted
                  ? group.rows
                      .slice(segment.from, segment.to)
                      .map((row, i) => (
                        <GroupedTableRow
                          key={rowKey(row)}
                          row={row}
                          muted={isMuted?.(row) === true}
                          columns={columns}
                          onRowClick={onRowClick}
                          slot={segment.from + i}
                          rowIndex={before + (grouped ? 2 : 1) + segment.from + i}
                          selected={selection?.isSelected(row)}
                          toggle={selection?.toggle}
                          label={selection?.label}
                        />
                      ))
                  : [
                      <tr key={`gap-${segment.from}`} className="hd-spacer" aria-hidden>
                        <td
                          colSpan={colSpan}
                          style={{ height: spanHeight(flow, index, segment.from, segment.to) }}
                        />
                        {hiddenCount > 0 && (
                          <td colSpan={hiddenCount} className="hd-col--narrow-hidden" />
                        )}
                        {narrowestCount > 0 && (
                          <td colSpan={narrowestCount} className="hd-col--narrowest-hidden" />
                        )}
                      </tr>,
                    ],
              )}
            </tbody>
          );
        })}
      </table>
    </div>
  );
}
