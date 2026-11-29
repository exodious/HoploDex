import { memo, useId } from "react";
import type { ReactNode } from "react";
import { Checkbox } from "../../components";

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
  /** Left out below 900px, heading, cells and `<col>` together
   * (`hd-col--narrow-hidden`), whatever the grouping. */
  narrowHidden?: boolean;
  /** Extra class for the column's cells. */
  cellClassName?: string;
  cell: (row: Row) => ReactNode;
}

export interface TableGroup<Row> {
  key: string;
  /** What the group's title row says, before its count. */
  title: ReactNode;
  /** Every row the group has, which may be more than `rows`, the part
   * rendered so far. */
  total: number;
  rows: Row[];
}

export interface GroupedTableProps<Row> {
  /** Keep this array and `onRowClick` the same between renders unless they
   * really change: a row re-renders only when one of them does or its own row
   * object is a new one, so a batch of rows added to the end renders only the
   * new rows (issue #51). */
  columns: TableColumn<Row>[];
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
  return [`hd-col--${column.id}`, column.narrowHidden && "hd-col--narrow-hidden", ...more]
    .filter(Boolean)
    .join(" ");
}

interface RowProps<Row> {
  row: Row;
  muted: boolean;
  columns: TableColumn<Row>[];
  onRowClick: (row: Row) => void;
  /** Set when the table has a selection column. */
  selected?: boolean;
  toggle?: (row: Row, on: boolean) => void;
  label?: (row: Row) => string;
}

/** One row. Memoised, so a batch of rows appended to the list renders only
 * the new rows, not the thousands already mounted (issue #51): a row renders
 * again only when its row object, `muted`, `columns` or `onRowClick` is a new
 * one. The list pages keep each row's object across batches and their columns
 * and callbacks across renders for this. */
const GroupedTableRow = memo(function GroupedTableRow<R>({
  row,
  muted,
  columns,
  onRowClick,
  selected,
  toggle,
  label,
}: RowProps<R>) {
  return (
    <tr className={muted ? "hd-row hd-row--disposed" : "hd-row"} onClick={() => onRowClick(row)}>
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

/** The list layout of the collection and the Accessories page (issue #51): one
 * table for the whole page, so every group's columns line up. Its heading row
 * sticks below the top bar, and the current group's title row sticks under it,
 * until the next group's title takes its place (`collection.css`, "List
 * view"). Each group is its own labelled `<tbody>` (a row group) that opens
 * with its title row. */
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
  const hiddenCount = columns.filter((column) => column.narrowHidden).length;
  const selectable = selection !== undefined;
  return (
    <div className="hd-browse">
      <table className={className ? `hd-table ${className}` : "hd-table"}>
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
          <tr>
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
          return (
            <tbody key={group.key} aria-labelledby={grouped ? titleId : undefined}>
              {grouped && (
                <tr className="hd-group-row">
                  <td colSpan={columns.length - hiddenCount + (selectable ? 1 : 0)}>
                    <h2 className="hd-group__title">
                      <span id={titleId}>{group.title}</span>
                      <span className="hd-group__count hd-num">{group.total}</span>
                    </h2>
                  </td>
                  {hiddenCount > 0 && (
                    // Covers the narrow-hidden columns while they show; below
                    // 900px it goes with them. A title cell spanning them all
                    // would make the table grow a column of its own there.
                    <td colSpan={hiddenCount} className="hd-col--narrow-hidden" aria-hidden />
                  )}
                </tr>
              )}
              {group.rows.map((row) => (
                <GroupedTableRow
                  key={rowKey(row)}
                  row={row}
                  muted={isMuted?.(row) === true}
                  columns={columns}
                  onRowClick={onRowClick}
                  selected={selection?.isSelected(row)}
                  toggle={selection?.toggle}
                  label={selection?.label}
                />
              ))}
            </tbody>
          );
        })}
      </table>
    </div>
  );
}
