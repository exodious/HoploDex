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
import type { FirearmSummary, ReviewLineFlags, SortBy, VisibleGroup } from "./types";
import type { RowSelection } from "./GroupedTable";

export interface BrowseTilesProps {
  groups: VisibleGroup[];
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
  return (
    <div className="hd-browse">
      {groups.map((group) => (
        <section key={group.key} className="hd-group" aria-label={grouped ? group.key : undefined}>
          {grouped && <GroupHeading group={group} />}
          <ul className="hd-tiles">
            {group.firearms.map((firearm) => (
              <li key={firearm.id}>
                {/* The card holds the tile's button and, beside it, the mount lines:
                    the host is a link, and a link cannot sit inside a button. */}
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
                    className={
                      firearm.status === "disposed" ? "hd-tile hd-tile--disposed" : "hd-tile"
                    }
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
                      <MountLines
                        mountedOn={firearm.mountedOn}
                        mountedCounts={firearm.mountedCounts}
                      />
                    </div>
                  )}
                </div>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}

/** 022 FR-011: the sorted value's line under the caliber and serial, if any;
 * phrasing content, since the tile is a button. */
export function TileSortLine({ sortBy, value }: { sortBy?: SortBy; value?: number | string }) {
  const line = sortBy ? sortLine(sortBy, value) : null;
  return line ? <span className="hd-tile__meta">{line}</span> : null;
}
