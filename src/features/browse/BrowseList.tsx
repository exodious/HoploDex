import { useCallback, useMemo } from "react";
import { formatDollars } from "../../lib/money";
import { FirearmName } from "../app/FirearmName";
import { CoverageCell } from "./CoverageCell";
import { FirearmThumbnail } from "./FirearmThumbnail";
import { GroupedTable } from "./GroupedTable";
import type { RowSelection, TableColumn } from "./GroupedTable";
import { MountLines } from "./MountLines";
import { ReviewLines } from "./ReviewLines";
import { sortLine } from "./sortLine";
import { caliberText } from "./types";
import type { FirearmGroup, FirearmSummary, GroupBy, ReviewLineFlags, SortBy } from "./types";

export interface BrowseListProps {
  groups: FirearmGroup[];
  groupBy: GroupBy | undefined;
  /** 022 FR-011: what the rows were sorted by, for the line under each. */
  sortBy?: SortBy;
  onSelect: (id: number) => void;
  /** 023 FR-007: the rows' selection boxes. */
  selection?: RowSelection<FirearmSummary>;
  /** 023 FR-012: the date lines the list's filters call for. Keep it the
   * same between renders unless it changes, as `onSelect`. */
  reviewLines?: ReviewLineFlags;
}

/** Row/list layout for browsing the collection (001 US2-1): one
 * table for every group, with the serial number under each name so firearms
 * sharing a make and model stay distinguishable. */
export function BrowseList({
  groups,
  groupBy,
  sortBy,
  onSelect,
  selection,
  reviewLines,
}: BrowseListProps) {
  // The columns and the click handler stay the same while the grouping and
  // `onSelect` do, so rows already mounted are not rendered again when the
  // window of rows moves (GroupedTable, issue #51).
  const columns = useMemo(
    () => firearmColumns(groupBy, sortBy, onSelect, reviewLines),
    [groupBy, sortBy, onSelect, reviewLines],
  );
  const onRowClick = useCallback((firearm: FirearmSummary) => onSelect(firearm.id), [onSelect]);
  const tableGroups = useMemo(
    () => groups.map((group) => ({ key: group.key, title: group.key, rows: group.firearms })),
    [groups],
  );
  return (
    <GroupedTable
      columns={columns}
      groups={tableGroups}
      grouped={groupBy !== undefined}
      rowKey={firearmKey}
      isMuted={isDisposed}
      onRowClick={onRowClick}
      selection={selection}
    />
  );
}

const firearmKey = (firearm: FirearmSummary) => firearm.id;
const isDisposed = (firearm: FirearmSummary) => firearm.status === "disposed";

/** The columns, in order, less the ones the grouping repeats in its titles.
 * Widths are shares of the table, so they are the same in every group. The
 * Caliber cell carries the cartridge too, so it goes for either grouping
 * (004 FR-027). Type is what a narrow window drops. */
function firearmColumns(
  groupBy: GroupBy | undefined,
  sortBy: SortBy | undefined,
  onSelect: (id: number) => void,
  reviewLines: ReviewLineFlags | undefined,
): TableColumn<FirearmSummary>[] {
  const columns: (TableColumn<FirearmSummary> | false)[] = [
    {
      id: "firearm",
      header: "Firearm",
      cell: (firearm) => (
        <div className="hd-row__identity">
          <FirearmThumbnail
            className="hd-row__thumb"
            thumbnailPhotoId={firearm.thumbnailPhotoId}
            genericThumbnailKey={firearm.genericThumbnailKey}
          />
          <div className="hd-row__names">
            <button
              type="button"
              className="hd-row__name"
              onClick={(e) => {
                e.stopPropagation();
                onSelect(firearm.id);
              }}
            >
              <FirearmName firearm={firearm} />
            </button>
            <span className="hd-row__serial">
              {firearm.serialNumber ? (
                <span className="hd-serial">{firearm.serialNumber}</span>
              ) : (
                "No serial number"
              )}
            </span>
            <SortLine sortBy={sortBy} value={firearm.sortValue} />
            <ReviewLines show={reviewLines} record={firearm} />
            <MountLines mountedOn={firearm.mountedOn} mountedCounts={firearm.mountedCounts} />
          </div>
        </div>
      ),
    },
    groupBy !== "caliber" &&
      groupBy !== "cartridge" && {
        id: "caliber",
        header: "Caliber",
        width: "15%",
        cellClassName: "hd-table__caliber",
        cell: (firearm) => (
          // Truncated to fit; the full text stays in the row's name.
          <span className="hd-cell-truncate" title={caliberText(firearm)}>
            {caliberText(firearm)}
          </span>
        ),
      },
    groupBy !== "type" && {
      id: "type",
      header: "Type",
      width: "11%",
      narrowHidden: true,
      cell: (firearm) => firearm.firearmTypeName,
    },
    groupBy !== "action_type" && {
      id: "action",
      header: "Action",
      width: "13%",
      cell: (firearm) => firearm.actionTypeName,
    },
    {
      id: "value",
      header: "Est. value",
      width: "14%",
      numeric: true,
      cell: (firearm) => formatDollars(firearm.estimatedValue),
    },
    {
      id: "coverage",
      header: "Coverage",
      width: "14%",
      cell: (firearm) => <CoverageCell firearm={firearm} />,
    },
  ];
  return columns.filter((column) => column !== false);
}

/** 022 FR-011: the sorted value's line under the serial number, if any. */
export function SortLine({ sortBy, value }: { sortBy?: SortBy; value?: number | string }) {
  const line = sortBy ? sortLine(sortBy, value) : null;
  return line ? <p className="hd-mountline">{line}</p> : null;
}

export function GroupHeading({ group }: { group: FirearmGroup }) {
  return (
    <h2 className="hd-group__title">
      {group.key}
      <span className="hd-group__count hd-num">{group.firearms.length}</span>
    </h2>
  );
}
