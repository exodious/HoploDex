import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button, Checkbox, Icon, SegmentedControl } from "../../components";
import { formatDollars } from "../../lib/money";
import { CommandFailure } from "../../services/tauriClient";
import { useCollection, useStorageLocations } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { CoverageCell } from "../browse/CoverageCell";
import { FirearmThumbnail } from "../browse/FirearmThumbnail";
import { SortLine } from "../browse/BrowseList";
import { TileSortLine } from "../browse/BrowseTiles";
import { MountLines } from "../browse/MountLines";
import { ReviewLines } from "../browse/ReviewLines";
import { FilterMenu, ResetAllButton } from "../browse/FilterMenu";
import { GroupByMenu } from "../browse/GroupByMenu";
import { GroupedTable } from "../browse/GroupedTable";
import type { RowSelection, TableColumn } from "../browse/GroupedTable";
import { SelectionBar } from "../browse/SelectionBar";
import { useSelection } from "../browse/selection";
import type { GroupByOption } from "../browse/GroupByMenu";
import { useRenderLimit } from "../browse/renderLimit";
import { filtersOn } from "../browse/types";
import { DEFAULT_PERIODS, NO_FILTERS, narrows, reviewLinesFor } from "../browse/types";
import type { Filters, PhotoFilter, ReviewFilter, ReviewLineFlags } from "../browse/types";
import { SearchBar } from "../browse/SearchBar";
import { SEARCH_DEBOUNCE_MS, useDebounced, useSearchShortcut } from "../browse/searchHooks";
import { SortMenu } from "../browse/SortMenu";
import { ACCESSORY_SORT_OPTIONS } from "../browse/types";
import type { ListSort, SortBy } from "../browse/types";
import type { StorageLocationFilter } from "../locations/types";
import { hasAny } from "../mounts/recordCounts";
import { RecordName } from "../mounts/RecordName";
import type { RecordRef } from "../mounts/types";
import { accessoryNameText, recordNameText } from "../mounts/recordNames";
import { useSessionScope } from "../session/sessionScope";
import * as accessoriesService from "./accessoriesService";
import type { AccessoryGroup, AccessoryGroupBy, AccessorySummary } from "./types";
import "../browse/collection.css";
import "./accessories.css";

/** What the Accessories page remembers for the session, held by the app
 * shell as the collection page's is (006 contracts/ui-accessories.md §2). */
export interface AccessoryBrowseState {
  query: string;
  groupBy: AccessoryGroupBy | undefined;
  includeDisposed: boolean;
  photos: PhotoFilter;
  /** 023 FR-014. */
  valueUpdated: ReviewFilter;
  lastVerified: ReviewFilter;
  storageLocation: StorageLocationFilter;
  view: "list" | "tile";
  sort: ListSort;
}

export interface AccessoriesPageProps {
  browse: AccessoryBrowseState;
  onBrowseChange: (next: AccessoryBrowseState) => void;
}

/** Rows rendered per step; more mount as the end of the list nears, so
 * 10,000 accessories stay responsive as the collection page's firearms do
 * (constitution Principle IV; 006 research.md §22). */
const RENDER_STEP = 150;

/** A group as rendered: possibly only its first rows (progressive
 * rendering), with `total` still counting all of them. */
interface VisibleGroup extends AccessoryGroup {
  total: number;
}

/** The first `limit` rows across the groups, in order. */
function truncateGroups(groups: AccessoryGroup[], limit: number): VisibleGroup[] {
  const out: VisibleGroup[] = [];
  let remaining = limit;
  for (const group of groups) {
    if (remaining <= 0) break;
    out.push({
      ...group,
      accessories: group.accessories.slice(0, remaining),
      total: group.accessories.length,
    });
    remaining -= group.accessories.length;
  }
  return out;
}

/** The grouping menu's choices (006 FR-017), in order. */
const GROUP_BY_OPTIONS: GroupByOption<AccessoryGroupBy>[] = [
  { value: "kind", label: "Kind" },
  { value: "make", label: "Make" },
  { value: "caliber", label: "Caliber" },
  { value: "cartridge", label: "Cartridge" },
  { value: "acquisition_type", label: "How acquired" },
  { value: "acquisition_source", label: "Acquired from" },
  { value: "mounted_on", label: "Mounted on" },
  { value: "storage_location", label: "Storage location" },
];

/** An accessory's name (006 FR-005) as one string. */
function nameOf(accessory: AccessorySummary): string {
  return accessoryNameText(accessory.make, accessory.model, accessory.kindName);
}

/** Browse, search and group the accessories, as a list or tiles
 * (006 US1 and US4, FR-016 to FR-018;
 * 006 contracts/ui-accessories.md §2), laid out as the collection page. */
export function AccessoriesPage({ browse, onBrowseChange }: AccessoriesPageProps) {
  const scope = useSessionScope();
  const { accessories, loaded, revision, refresh, reviewPeriods } = useCollection();
  const storageLocations = useStorageLocations();
  const { open, openDialog } = useNavigation();
  // The list as fetched, with whether its search or photo choice narrowed it
  // (021 FR-009, FR-013: the heading follows the list it describes).
  const [listing, setListing] = useState<{ groups: AccessoryGroup[]; narrowed: boolean } | null>(
    null,
  );
  const groups = listing?.groups ?? null;
  // What the shown groups were sorted by (022 research.md §5).
  const [sortedBy, setSortedBy] = useState<SortBy>(browse.sort.by);
  const [fetching, setFetching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const sentinelRef = useRef<HTMLDivElement>(null);

  const query = useDebounced(browse.query.trim(), SEARCH_DEBOUNCE_MS);
  const [renderLimit, setRenderLimit] = useRenderLimit(
    RENDER_STEP,
    JSON.stringify([
      query,
      browse.groupBy,
      browse.includeDisposed,
      browse.photos,
      browse.sort,
      browse.valueUpdated,
      browse.lastVerified,
      browse.storageLocation,
    ]),
  );

  function update(patch: Partial<AccessoryBrowseState>) {
    onBrowseChange({ ...browse, ...patch });
  }

  // 029 FR-006: a filtered location that is deleted goes back to "Any".
  const filteredLocation =
    typeof browse.storageLocation === "object" ? browse.storageLocation.at : undefined;
  useEffect(() => {
    if (
      loaded &&
      filteredLocation !== undefined &&
      !storageLocations.locations.some((l) => l.id === filteredLocation)
    ) {
      onBrowseChange({ ...browse, storageLocation: "any" });
    }
    // `browse` and `onBrowseChange` change with every choice; only a deleted location matters.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loaded, filteredLocation, storageLocations]);

  useEffect(() => {
    let cancelled = false;
    setFetching(true);
    accessoriesService
      .listAccessories(scope, {
        query: query || undefined,
        groupBy: browse.groupBy,
        includeDisposed: browse.includeDisposed,
        photos: browse.photos,
        sort: browse.sort,
        valueUpdated: browse.valueUpdated,
        lastVerified: browse.lastVerified,
        storageLocation: browse.storageLocation,
      })
      .then((result) => {
        if (cancelled) return;
        setListing({
          groups: result.groups,
          narrowed: narrows(query, {
            includeDisposed: browse.includeDisposed,
            photos: browse.photos,
            valueUpdated: browse.valueUpdated,
            lastVerified: browse.lastVerified,
            storageLocation: browse.storageLocation,
          }),
        });
        setSortedBy(browse.sort.by);
        setError(null);
      })
      .catch((e) => {
        if (!cancelled) {
          setError(e instanceof CommandFailure ? e.message : "The accessories couldn't be loaded.");
        }
      })
      .finally(() => {
        if (!cancelled) setFetching(false);
      });
    return () => {
      cancelled = true;
    };
  }, [
    scope,
    query,
    browse.groupBy,
    browse.includeDisposed,
    browse.photos,
    browse.sort,
    browse.valueUpdated,
    browse.lastVerified,
    browse.storageLocation,
    revision,
  ]);

  useSearchShortcut(searchRef);

  const activeCount = accessories.filter((a) => a.status === "active").length;
  const disposedCount = accessories.length - activeCount;
  const shown = useMemo(() => groups?.flatMap((group) => group.accessories) ?? [], [groups]);
  const filters: Filters = {
    includeDisposed: browse.includeDisposed,
    photos: browse.photos,
    valueUpdated: browse.valueUpdated,
    lastVerified: browse.lastVerified,
    storageLocation: browse.storageLocation,
  };
  const anyFilterOn = filtersOn(filters) > 0;
  const reviewLines = useMemo(
    () =>
      reviewLinesFor(
        { valueUpdated: browse.valueUpdated, lastVerified: browse.lastVerified },
        sortedBy,
      ),
    [browse.valueUpdated, browse.lastVerified, sortedBy],
  );
  const shownCount = listing?.narrowed
    ? shown.filter((a) => a.status === "active").length
    : undefined;
  const visibleGroups = useMemo(
    () => truncateGroups(groups ?? [], renderLimit),
    [groups, renderLimit],
  );

  // 023 FR-007: every accessory the list holds, drawn or not, once each.
  const listed = useMemo<RecordRef[]>(
    () => [...new Set(shown.map((a) => a.id))].map((id) => ({ kind: "accessory", id })),
    [shown],
  );
  const disposedIds = useMemo(
    () => new Set(shown.filter((a) => a.status === "disposed").map((a) => a.id)),
    [shown],
  );
  const selection = useSelection(listed);
  const { isSelected, toggle } = selection;
  const rowToggle = useMemo<Omit<RowSelection<AccessorySummary>, "isSelected">>(
    () => ({
      toggle: (a, on) => toggle({ kind: "accessory", id: a.id }, on),
      label: (a) => `Select ${nameOf(a)}`,
    }),
    [toggle],
  );
  const rowSelection = useMemo<RowSelection<AccessorySummary>>(
    () => ({ ...rowToggle, isSelected: (a) => isSelected({ kind: "accessory", id: a.id }) }),
    [rowToggle, isSelected],
  );

  // Mount the next batch of rows as the end of the list scrolls into view.
  const total = shown.length;
  useEffect(() => {
    const sentinel = sentinelRef.current;
    if (!sentinel || renderLimit >= total || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setRenderLimit((limit) => limit + RENDER_STEP);
        }
      },
      { rootMargin: "600px" },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [renderLimit, total, setRenderLimit]);

  const grouped = browse.groupBy !== undefined;
  const openRecord = useCallback(
    (id: number) => open({ page: "accessory", id, from: "accessories" }),
    [open],
  );

  const addButton = (
    <Button variant="primary" icon="plus" onClick={() => openDialog("addAccessory")}>
      Add accessory
    </Button>
  );

  if (loaded && accessories.length === 0) {
    return (
      <>
        <PageHeader activeCount={0} disposedCount={0} />
        <div className="hd-empty">
          <p className="hd-empty__text">No accessories recorded yet.</p>
          <div className="hd-empty__actions">{addButton}</div>
        </div>
      </>
    );
  }

  return (
    <>
      <PageHeader activeCount={activeCount} disposedCount={disposedCount} shownCount={shownCount}>
        {addButton}
      </PageHeader>

      <div className="hd-toolbar" role="search">
        <SearchBar
          ref={searchRef}
          value={browse.query}
          onChange={(value) => update({ query: value })}
          busy={fetching}
          label="Search accessories"
          placeholder="Search accessories…"
        />
        <GroupByMenu<AccessoryGroupBy>
          value={browse.groupBy}
          onChange={(groupBy) => update({ groupBy })}
          options={GROUP_BY_OPTIONS}
          noneLabel="No grouping"
        />
        <SortMenu
          value={browse.sort}
          onChange={(sort) => update({ sort })}
          options={ACCESSORY_SORT_OPTIONS}
        />
        <FilterMenu
          noun="accessories"
          periods={reviewPeriods ?? DEFAULT_PERIODS}
          {...filters}
          locations={storageLocations.locations}
          onChange={update}
        />
        <ResetAllButton
          visible={browse.query.trim() !== "" || anyFilterOn}
          onReset={() => update({ query: "", ...NO_FILTERS })}
        />
        <div className="hd-toolbar__end">
          <SegmentedControl<AccessoryBrowseState["view"]>
            label="View"
            hideLabel
            size="sm"
            value={browse.view}
            onChange={(view) => update({ view })}
            options={[
              { value: "list", label: "List", icon: "list" },
              { value: "tile", label: "Tiles", icon: "tiles" },
            ]}
          />
        </div>
      </div>

      <SelectionBar
        selection={selection}
        listed={listed}
        isDisposed={(record) => disposedIds.has(record.id)}
        onChanged={refresh}
      />

      {error && (
        <p className="hd-banner hd-banner--error" role="alert">
          <Icon name="alert" />
          <span className="hd-banner__text">{error}</span>
        </p>
      )}

      {query && groups && (
        <p className="hd-results-note" aria-live="polite">
          {shown.length === 0
            ? "No accessories match"
            : `${shown.length} ${shown.length === 1 ? "accessory matches" : "accessories match"}`}{" "}
          “{query}”.{" "}
          <button type="button" className="hd-link" onClick={() => update({ query: "" })}>
            Clear search
          </button>
        </p>
      )}

      {groups && shown.length === 0 && (
        <div className="hd-empty hd-empty--compact">
          <p className="hd-empty__text">
            {query
              ? "Search looks through every field, including notes and serial numbers. Try a shorter or different term."
              : anyFilterOn
                ? "No accessories match the filters."
                : "No accessories to show."}
          </p>
          {anyFilterOn && (
            <button type="button" className="hd-link" onClick={() => update({ ...NO_FILTERS })}>
              Reset filters
            </button>
          )}
          {!browse.includeDisposed && disposedCount > 0 && (
            <button
              type="button"
              className="hd-link"
              onClick={() => update({ includeDisposed: true })}
            >
              Include {disposedCount} disposed {disposedCount === 1 ? "accessory" : "accessories"}
            </button>
          )}
        </div>
      )}

      {shown.length > 0 &&
        (browse.view === "list" ? (
          <AccessoryList
            groups={visibleGroups}
            groupBy={browse.groupBy}
            sortBy={sortedBy}
            onSelect={openRecord}
            selection={rowSelection}
            reviewLines={reviewLines}
          />
        ) : (
          <AccessoryTiles
            groups={visibleGroups}
            grouped={grouped}
            sortBy={sortedBy}
            onSelect={openRecord}
            selection={rowSelection}
            reviewLines={reviewLines}
          />
        ))}
      {renderLimit < total && <div ref={sentinelRef} className="hd-browse__more" />}
    </>
  );
}

function PageHeader({
  activeCount,
  disposedCount,
  children,
  shownCount,
}: {
  /** While a search or the photo filter narrows the list: the active
   * accessories it shows (021 FR-013). */
  shownCount?: number;
  activeCount: number;
  disposedCount: number;
  children?: React.ReactNode;
}) {
  return (
    <header className="hd-page-head">
      <div>
        <h1 className="hd-page-title">Accessories</h1>
        <p className="hd-page-sub">
          {activeCount + disposedCount === 0 ? null : (
            <>
              {shownCount === undefined ? (
                <strong className="hd-num">{activeCount}</strong>
              ) : (
                <>
                  <strong className="hd-num">{shownCount}</strong> of{" "}
                  <span className="hd-num">{activeCount}</span>
                </>
              )}{" "}
              {activeCount === 1 ? "accessory" : "accessories"}
              {disposedCount > 0 && (
                <>
                  {" "}
                  · <span className="hd-num">{disposedCount}</span> disposed
                </>
              )}
            </>
          )}
        </p>
      </div>
      {children}
    </header>
  );
}

interface LayoutProps {
  groups: VisibleGroup[];
  /** 022 FR-011, FR-013: what the records were sorted by, for their line. */
  sortBy: SortBy;
  onSelect: (id: number) => void;
  /** 023 FR-007: each record's selection box. */
  selection?: RowSelection<AccessorySummary>;
  /** 023 FR-012: the date lines the list's filters call for. */
  reviewLines?: ReviewLineFlags;
}

/** A group's identity: a host's group by its record (two hosts can share a
 * name), any other by its heading. */
function groupKey(group: AccessoryGroup): string {
  return group.host ? `${group.host.record.kind}:${group.host.record.id}` : group.key;
}

/** The names that more than one group's host carries, so those groups say
 * which host they mean by its serial number (006 contracts/ui-accessories.md §2). */
function sharedHostNames(groups: AccessoryGroup[]): Set<string> {
  const seen = new Set<string>();
  const shared = new Set<string>();
  for (const { host } of groups) {
    if (!host) continue;
    const name = recordNameText(host);
    if (seen.has(name)) shared.add(name);
    seen.add(name);
  }
  return shared;
}

/** A group's title. Grouped by Mounted on, a host's title is its name as a
 * link, with its serial number in muted text when another host has the same
 * name. */
function AccessoryGroupTitle({ group, shared }: { group: VisibleGroup; shared: Set<string> }) {
  const { host } = group;
  return (
    <>
      {host ? <RecordName label={host} link /> : group.key}
      {host?.serialNumber && shared.has(recordNameText(host)) && (
        <span className="hd-group__serial">
          <span className="hd-serial">{host.serialNumber}</span>
        </span>
      )}
    </>
  );
}

/** A group's heading and its count, over its tiles. */
function AccessoryGroupHeading({ group, shared }: { group: VisibleGroup; shared: Set<string> }) {
  return (
    <h2 className="hd-group__title">
      <AccessoryGroupTitle group={group} shared={shared} />
      <span className="hd-group__count hd-num">{group.total}</span>
    </h2>
  );
}

function AccessoryList({
  groups,
  groupBy,
  sortBy,
  onSelect,
  selection,
  reviewLines,
}: LayoutProps & { groupBy: AccessoryGroupBy | undefined }) {
  const shared = sharedHostNames(groups);
  // The columns and the click handler stay the same while the grouping and
  // `onSelect` do, so rows already mounted are not rendered again when more
  // rows are added (GroupedTable, issue #51).
  const columns = useMemo(
    () => accessoryColumns(groupBy, sortBy, onSelect, reviewLines),
    [groupBy, sortBy, onSelect, reviewLines],
  );
  const onRowClick = useCallback(
    (accessory: AccessorySummary) => onSelect(accessory.id),
    [onSelect],
  );
  return (
    <GroupedTable
      columns={columns}
      groups={groups
        .filter((group) => group.accessories.length > 0)
        .map((group) => ({
          key: groupKey(group),
          title: <AccessoryGroupTitle group={group} shared={shared} />,
          total: group.total,
          rows: group.accessories,
        }))}
      grouped={groupBy !== undefined}
      rowKey={accessoryKey}
      isMuted={isDisposed}
      onRowClick={onRowClick}
      selection={selection}
    />
  );
}

const accessoryKey = (accessory: AccessorySummary) => accessory.id;
const isDisposed = (accessory: AccessorySummary) => accessory.status === "disposed";

/** The columns, in order. A column whose value is the group's title is left
 * out: the host's name is the title when grouped by Mounted on. Coverage is
 * what a narrow window drops. */
function accessoryColumns(
  groupBy: AccessoryGroupBy | undefined,
  sortBy: SortBy,
  onSelect: (id: number) => void,
  reviewLines: ReviewLineFlags | undefined,
): TableColumn<AccessorySummary>[] {
  const columns: (TableColumn<AccessorySummary> | false)[] = [
    {
      id: "accessory",
      header: "Accessory",
      cell: (accessory) => (
        <div className="hd-row__identity">
          <FirearmThumbnail
            className="hd-row__thumb"
            thumbnailPhotoId={accessory.thumbnailPhotoId}
            genericThumbnailKey={accessory.genericThumbnailKey}
          />
          <div className="hd-row__names">
            <button
              type="button"
              className="hd-row__name"
              onClick={(e) => {
                e.stopPropagation();
                onSelect(accessory.id);
              }}
            >
              {nameOf(accessory)}
            </button>
            {accessory.serialNumber && (
              <span className="hd-row__serial">
                <span className="hd-serial">{accessory.serialNumber}</span>
              </span>
            )}
            <SortLine sortBy={sortBy} value={accessory.sortValue} />
            <ReviewLines show={reviewLines} record={accessory} />
            {/* 006 FR-016: what is mounted on it, counted as the collection's rows
                count it; its own host has the Mounted on column. */}
            <MountLines mountedOn={null} mountedCounts={accessory.mountedCounts} />
          </div>
        </div>
      ),
    },
    groupBy !== "mounted_on" && {
      id: "mounted-on",
      header: "Mounted on",
      width: "28%",
      cell: (accessory) =>
        // 006 FR-013: the direct host only.
        accessory.mountedOn ? (
          <RecordName label={accessory.mountedOn} link />
        ) : (
          <>
            <span aria-hidden>—</span>
            <span className="hd-sr-only">Not mounted</span>
          </>
        ),
    },
    {
      id: "value",
      header: "Value",
      width: "12%",
      numeric: true,
      cell: (accessory) => formatDollars(accessory.estimatedValue),
    },
    {
      id: "coverage",
      header: "Coverage",
      width: "16%",
      narrowHidden: true,
      cell: (accessory) => <CoverageCell firearm={accessory} />,
    },
  ];
  return columns.filter((column) => column !== false);
}

function AccessoryTiles({
  groups,
  grouped,
  sortBy,
  onSelect,
  selection,
  reviewLines,
}: LayoutProps & { grouped: boolean }) {
  const shared = sharedHostNames(groups);
  return (
    <div className="hd-browse">
      {groups
        .filter((group) => group.accessories.length > 0)
        .map((group) => (
          <section
            key={groupKey(group)}
            className="hd-group"
            aria-label={grouped ? group.key : undefined}
          >
            {grouped && <AccessoryGroupHeading group={group} shared={shared} />}
            <ul className="hd-tiles">
              {group.accessories.map((accessory) => (
                <li key={accessory.id}>
                  {/* As the collection's tiles: the host is a link, which cannot
                      sit inside the tile's button. */}
                  <div className="hd-tile-card">
                    {selection && (
                      <span className="hd-tile__select">
                        <Checkbox
                          label={selection.label(accessory)}
                          hideLabel
                          checked={selection.isSelected(accessory)}
                          onCheckedChange={(on) => selection.toggle(accessory, on)}
                        />
                      </span>
                    )}
                    <button
                      type="button"
                      className={
                        accessory.status === "disposed" ? "hd-tile hd-tile--disposed" : "hd-tile"
                      }
                      onClick={() => onSelect(accessory.id)}
                    >
                      <FirearmThumbnail
                        className="hd-tile__image"
                        thumbnailPhotoId={accessory.thumbnailPhotoId}
                        genericThumbnailKey={accessory.genericThumbnailKey}
                      />
                      <span className="hd-tile__body">
                        <span className="hd-tile__name">{nameOf(accessory)}</span>
                        {accessory.serialNumber && (
                          <span className="hd-tile__meta">
                            <span className="hd-serial">{accessory.serialNumber}</span>
                          </span>
                        )}
                        <TileSortLine sortBy={sortBy} value={accessory.sortValue} />
                        <ReviewLines show={reviewLines} record={accessory} inline />
                        <span className="hd-tile__foot">
                          <span className="hd-tile__value hd-num">
                            {formatDollars(accessory.estimatedValue)}
                          </span>
                          <CoverageCell firearm={accessory} />
                        </span>
                      </span>
                    </button>
                    {(accessory.mountedOn || hasAny(accessory.mountedCounts)) && (
                      <div className="hd-tile__mounts">
                        <MountLines
                          mountedOn={accessory.mountedOn}
                          mountedCounts={accessory.mountedCounts}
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
