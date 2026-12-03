import { useMemo } from "react";
import { Checkbox } from "../../components";
import { formatDollars } from "../../lib/money";
import { FirearmName } from "../app/FirearmName";
import { GroupHeading } from "./BrowseList";
import { CoverageCell } from "./CoverageCell";
import { FirearmThumbnail } from "./FirearmThumbnail";
import { hasAny } from "../mounts/recordCounts";
import { MountLines } from "./MountLines";
import { ReviewLines } from "./ReviewLines";
import { sortLine } from "./sortLine";
import { caliberText } from "./types";
import { TileGroups } from "./TileGroups";
import type { FirearmGroup, FirearmSummary, ReviewLineFlags, SortBy } from "./types";
import type { RowSelection } from "./GroupedTable";

export interface BrowseTilesProps {
  /** Keep it the same between renders unless the firearms change. */
  groups: FirearmGroup[];
  grouped: boolean;
  /** 022 FR-011: what the tiles were sorted by, for the line on each. */
  sortBy?: SortBy;
  onSelect: (id: number) => void;
  /** 023 FR-007: each tile's selection box. */
  selection?: RowSelection<FirearmSummary>;
  /** 023 FR-012: the date lines the list's filters call for. */
  reviewLines?: ReviewLineFlags;
}

/** Tile/thumbnail layout for browsing the collection (001 US2-1).
 * Shows a firearm's own photo thumbnail, or its type's generic drawing when
 * it has none (001 FR-009, US4-3). */
export function BrowseTiles({
  groups,
  grouped,
  sortBy,
  onSelect,
  selection,
  reviewLines,
}: BrowseTilesProps) {
  const tileGroups = useMemo(
    () =>
      groups.map((group) => ({
        key: group.key,
        label: grouped ? group.key : undefined,
        heading: grouped ? <GroupHeading group={group} /> : undefined,
        rows: group.firearms,
      })),
    [groups, grouped],
  );
  return (
    <TileGroups
      groups={tileGroups}
      rowKey={firearmKey}
      layoutKey={`${sortBy ?? ""}:${JSON.stringify(reviewLines ?? null)}`}
      renderTile={(firearm) => (
        <div className="hd-tile-card">
          {selection && (
            <span className="hd-tile__select">
              <Checkbox
                label={selection.label(firearm)}
                hideLabel
                checked={selection.isSelected(firearm)}
                onCheckedChange={(on) => selection.toggle(firearm, on)}
              />
            </span>
          )}
          <button
            type="button"
            className={firearm.status === "disposed" ? "hd-tile hd-tile--disposed" : "hd-tile"}
            onClick={() => onSelect(firearm.id)}
          >
            <FirearmThumbnail
              className="hd-tile__image"
              thumbnailPhotoId={firearm.thumbnailPhotoId}
              genericThumbnailKey={firearm.genericThumbnailKey}
            />
            <span className="hd-tile__body">
              <span className="hd-tile__name">
                <FirearmName firearm={firearm} />
              </span>
              <span className="hd-tile__meta">
                <span>{caliberText(firearm)}</span>
                <span aria-hidden> · </span>
                {firearm.serialNumber ? (
                  <span className="hd-serial">{firearm.serialNumber}</span>
                ) : (
                  "No serial"
                )}
              </span>
              <TileSortLine sortBy={sortBy} value={firearm.sortValue} />
              <ReviewLines show={reviewLines} record={firearm} inline />
              <span className="hd-tile__foot">
                <span className="hd-tile__value hd-num">
                  {formatDollars(firearm.estimatedValue)}
                </span>
                <CoverageCell firearm={firearm} />
              </span>
            </span>
          </button>
          {(firearm.mountedOn || hasAny(firearm.mountedCounts)) && (
            <div className="hd-tile__mounts">
              <MountLines mountedOn={firearm.mountedOn} mountedCounts={firearm.mountedCounts} />
            </div>
          )}
        </div>
      )}
    />
  );
}

const firearmKey = (firearm: FirearmSummary) => firearm.id;

/** 022 FR-011: the sorted value's line under the caliber and serial, if any;
 * phrasing content, since the tile is a button. */
export function TileSortLine({ sortBy, value }: { sortBy?: SortBy; value?: number | string }) {
  const line = sortBy ? sortLine(sortBy, value) : null;
  return line ? <span className="hd-tile__meta">{line}</span> : null;
}
