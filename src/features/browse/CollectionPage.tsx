import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button, Icon, SegmentedControl } from "../../components";
import { daysUntil } from "../../lib/dates";
import { formatDollars } from "../../lib/money";
import { CommandFailure } from "../../services/tauriClient";
import { firearmName, useCollection, useStorageLocations } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { useSessionScope } from "../session/sessionScope";
import { BrowseList } from "./BrowseList";
import { BrowseTiles } from "./BrowseTiles";
import * as browseService from "./browseService";
import { FilterMenu, ResetAllButton } from "./FilterMenu";
import { GroupByMenu } from "./GroupByMenu";
import type { RowSelection } from "./GroupedTable";
import type { RecordRef } from "../mounts/types";
import { useRenderLimit } from "./renderLimit";
import { SearchBar } from "./SearchBar";
import { SelectionBar } from "./SelectionBar";
import { useSelection } from "./selection";
import { SortMenu } from "./SortMenu";
import { SEARCH_DEBOUNCE_MS, useDebounced, useSearchShortcut } from "./searchHooks";
import {
  DEFAULT_PERIODS,
  GROUP_BY_OPTIONS,
  GROUP_BY_SECTIONS,
  NO_FILTERS,
  SORT_OPTIONS,
  filtersOn,
  narrows,
  reviewLinesFor,
} from "./types";
import type {
  BrowseState,
  FirearmGroup,
  FirearmSummary,
  Filters,
  SortBy,
  VisibleGroup,
} from "./types";
import "./collection.css";

/** Rows rendered per step; more mount as the end of the list nears, so a
 * 10,000-firearm collection stays responsive (constitution Principle IV). */
const RENDER_STEP = 150;

export interface CollectionPageProps {
  browse: BrowseState;
  onBrowseChange: (next: BrowseState) => void;
}

/** A list as fetched, with the search and photo choice it was fetched for,
 * so the heading never pairs a newer filter with an older list (021
 * research.md §6). */
interface Listing {
  groups: FirearmGroup[];
  shownValue: number;
  narrowed: boolean;
}

/** Browse, search, and group the collection (001 US2). */
export function CollectionPage({ browse, onBrowseChange }: CollectionPageProps) {
  const scope = useSessionScope();
  const { firearms, summary, loaded, revision, refresh, reviewPeriods } = useCollection();
  const storageLocations = useStorageLocations();
  const { open, openDialog } = useNavigation();
  const [listing, setListing] = useState<Listing | null>(null);
  const groups = listing?.groups ?? null;
  // What the shown groups were sorted by, so their lines never name the next
  // sort while it is being fetched (022 research.md §5).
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

  function update(patch: Partial<BrowseState>) {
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
    browseService
      .listFirearms(scope, {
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
          shownValue: result.shownValue,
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
          setError(e instanceof CommandFailure ? e.message : "The collection couldn't be loaded.");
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

  const total = groups?.reduce((n, g) => n + g.firearms.length, 0) ?? 0;
  const visibleGroups = useMemo(
    () => truncateGroups(groups ?? [], renderLimit),
    [groups, renderLimit],
  );

  // 023 FR-007: every firearm the list holds, drawn or not, can be selected.
  const listed = useMemo<RecordRef[]>(
    () => (groups ?? []).flatMap((g) => g.firearms.map((f) => ({ kind: "firearm", id: f.id }))),
    [groups],
  );
  const disposedIds = useMemo(
    () =>
      new Set(
        (groups ?? []).flatMap((g) =>
          g.firearms.filter((f) => f.status === "disposed").map((f) => f.id),
        ),
      ),
    [groups],
  );
  const selection = useSelection(listed);
  const { isSelected, toggle } = selection;
  const rowToggle = useMemo<Omit<RowSelection<FirearmSummary>, "isSelected">>(
    () => ({
      toggle: (f, on) => toggle({ kind: "firearm", id: f.id }, on),
      label: (f) => `Select ${firearmName(f)}`,
    }),
    [toggle],
  );
  const rowSelection = useMemo<RowSelection<FirearmSummary>>(
    () => ({ ...rowToggle, isSelected: (f) => isSelected({ kind: "firearm", id: f.id }) }),
    [rowToggle, isSelected],
  );

  // Mount the next batch of rows as the end of the list scrolls into view.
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

  const activeCount = firearms.filter((f) => f.status === "active").length;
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
  // 021 FR-009: the active firearms the fetched list holds, while it is narrowed.
  const shown =
    listing?.narrowed === true
      ? {
          count: listing.groups.reduce(
            (n, g) => n + g.firearms.filter((f) => f.status === "active").length,
            0,
          ),
          value: listing.shownValue,
        }
      : undefined;
  const resetFilters = () => update({ ...NO_FILTERS });
  const disposedCount = firearms.length - activeCount;
  const grouped = browse.groupBy !== undefined;
  const openRecord = useCallback(
    (id: number) => open({ page: "firearm", id, from: "collection" }),
    [open],
  );

  if (loaded && firearms.length === 0) {
    return (
      <>
        <PageHeader activeCount={0} valueDollars={0} disposedCount={0} />
        <div className="hd-empty">
          <h2 className="hd-empty__title">Start the record</h2>
          <p className="hd-empty__text">
            Add each firearm with its make, model, and serial number, then fill in value, insurance,
            photos, and receipts as you go. Everything stays on this computer, in an encrypted
            database.
          </p>
          <div className="hd-empty__actions">
            <Button variant="primary" icon="plus" onClick={() => openDialog("addFirearm")}>
              Add firearm
            </Button>
            <Button variant="secondary" icon="download" onClick={() => openDialog("import")}>
              Import a spreadsheet
            </Button>
          </div>
        </div>
      </>
    );
  }

  return (
    <>
      <PageHeader
        activeCount={activeCount}
        valueDollars={summary?.collectionTotal ?? 0}
        disposedCount={disposedCount}
        shown={shown}
      />

      <AttentionBanner />

      <div className="hd-toolbar" role="search">
        <SearchBar
          ref={searchRef}
          value={browse.query}
          onChange={(value) => update({ query: value })}
          busy={fetching}
        />
        <GroupByMenu
          value={browse.groupBy}
          onChange={(groupBy) => update({ groupBy })}
          options={GROUP_BY_OPTIONS}
          sections={GROUP_BY_SECTIONS}
        />
        <SortMenu
          value={browse.sort}
          onChange={(sort) => update({ sort })}
          options={SORT_OPTIONS}
        />
        <FilterMenu
          noun="firearms"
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
          {/* 030 FR-001: it starts playing at once, whatever the search and
              filters. */}
          <Button size="sm" icon="play" onClick={() => open({ page: "slideshow" })}>
            Slideshow
          </Button>
          <SegmentedControl<BrowseState["view"]>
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
          {total === 0
            ? "No firearms match"
            : `${total} ${total === 1 ? "firearm matches" : "firearms match"}`}{" "}
          “{query}”.{" "}
          <button type="button" className="hd-link" onClick={() => update({ query: "" })}>
            Clear search
          </button>
        </p>
      )}

      {groups && total === 0 && (
        <div className="hd-empty hd-empty--compact">
          <p className="hd-empty__text">
            {query
              ? "Search looks through every field, including notes and accessories. Try a shorter or different term."
              : anyFilterOn
                ? "No firearms match the filters."
                : "No firearms to show."}
          </p>
          {anyFilterOn && (
            <button type="button" className="hd-link" onClick={resetFilters}>
              Reset filters
            </button>
          )}
          {!browse.includeDisposed && disposedCount > 0 && (
            <button
              type="button"
              className="hd-link"
              onClick={() => update({ includeDisposed: true })}
            >
              Include {disposedCount} disposed {disposedCount === 1 ? "firearm" : "firearms"}
            </button>
          )}
        </div>
      )}

      {total > 0 &&
        (browse.view === "list" ? (
          <BrowseList
            groups={visibleGroups}
            groupBy={browse.groupBy}
            sortBy={sortedBy}
            onSelect={openRecord}
            selection={rowSelection}
            reviewLines={reviewLines}
          />
        ) : (
          <BrowseTiles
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
  valueDollars,
  disposedCount,
  shown,
}: {
  activeCount: number;
  valueDollars: number;
  disposedCount: number;
  /** While a search or the photo filter narrows the list: what it shows
   * (021 FR-009). */
  shown?: { count: number; value: number };
}) {
  const { openDialog } = useNavigation();
  return (
    <header className="hd-page-head">
      <div>
        <h1 className="hd-page-title">Collection</h1>
        <p className="hd-page-sub">
          {activeCount + disposedCount === 0 ? (
            "No firearms recorded yet."
          ) : shown ? (
            <>
              <strong className="hd-num">{shown.count}</strong> of{" "}
              <span className="hd-num">{activeCount}</span>{" "}
              {activeCount === 1 ? "firearm" : "firearms"} ·{" "}
              <strong className="hd-num">{formatDollars(shown.value)}</strong> of{" "}
              <span className="hd-num">{formatDollars(valueDollars)}</span> estimated replacement
              value
              {disposedCount > 0 && (
                <>
                  {" "}
                  · <span className="hd-num">{disposedCount}</span> disposed
                </>
              )}
            </>
          ) : (
            <>
              <strong className="hd-num">{activeCount}</strong>{" "}
              {activeCount === 1 ? "firearm" : "firearms"} ·{" "}
              <strong className="hd-num">{formatDollars(valueDollars)}</strong> estimated
              replacement value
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
      {activeCount + disposedCount > 0 && (
        <Button
          variant="primary"
          icon="plus"
          onClick={() => openDialog("addFirearm")}
          title="Add firearm (Ctrl+N)"
          aria-keyshortcuts="Control+N"
        >
          Add firearm
        </Button>
      )}
    </header>
  );
}

/** Summarizes what needs attention on the Insurance page, so problems are
 * visible from the collection without opening it. */
function AttentionBanner() {
  const { firearms, policies } = useCollection();
  const { open } = useNavigation();

  const warned = firearms.filter((f) => f.status === "active" && f.insuranceWarning !== "none");
  // 026 FR-018: neither covered nor known to be short, so counted apart.
  // 029 FR-014: so is coverage that doesn't say where it applies.
  const unconfirmed = warned.filter(
    (f) =>
      f.insuranceWarning === "limit_not_recorded" ||
      f.insuranceWarning === "locations_not_recorded",
  ).length;
  const flagged = warned.length - unconfirmed;
  // The backend's warning flags, which already leave out a blanket policy
  // that has been renewed or replaced (001 FR-028).
  const lapsing = policies.filter((policy) => policy.expiredWarning || policy.expiringWarning);
  if (warned.length === 0 && lapsing.length === 0) return null;

  const parts: string[] = [];
  if (flagged > 0) {
    parts.push(
      `${flagged} ${flagged === 1 ? "firearm is" : "firearms are"} uninsured or under-insured`,
    );
  }
  if (unconfirmed > 0) {
    parts.push(
      `${unconfirmed} ${unconfirmed === 1 ? "firearm has" : "firearms have"} coverage that can’t be confirmed`,
    );
  }
  for (const policy of lapsing) {
    const daysLeft = daysUntil(policy.effectiveEndDate);
    parts.push(
      policy.expiredWarning
        ? `“${policy.name}” has expired`
        : `“${policy.name}” expires in ${daysLeft} ${daysLeft === 1 ? "day" : "days"}`,
    );
  }

  return (
    <div className="hd-banner hd-attention">
      <Icon name="alert" />
      <p className="hd-banner__text">{sentence(parts)}.</p>
      <Button variant="secondary" size="sm" onClick={() => open({ page: "insurance" })}>
        Review insurance
      </Button>
    </div>
  );
}

function sentence(parts: string[]): string {
  const text =
    parts.length <= 2
      ? parts.join(" and ")
      : `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function truncateGroups(groups: FirearmGroup[], limit: number): VisibleGroup[] {
  const out: VisibleGroup[] = [];
  let remaining = limit;
  for (const group of groups) {
    if (remaining <= 0) break;
    out.push({
      ...group,
      firearms: group.firearms.slice(0, remaining),
      total: group.firearms.length,
    });
    remaining -= group.firearms.length;
  }
  return out;
}
