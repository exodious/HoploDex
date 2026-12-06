import { forwardRef } from "react";
import type { ButtonProps } from "../../components";
import { Button, Icon, Menu, MenuRadioGroup, MenuRadioItem, MenuSeparator } from "../../components";
import type { ReviewPeriods } from "../review/types";
import { overAgo } from "./reviewWords";
import { NO_STORAGE_LOCATION } from "../locations/types";
import type { StorageLocation, StorageLocationFilter } from "../locations/types";
import { filtersOn } from "./types";
import type { DocumentFilter, Filters, PhotoFilter, ReviewFilter } from "./types";

export interface FilterMenuProps extends Filters {
  /** The records the page lists, for the "Disposed …" heading. */
  noun: "firearms" | "accessories";
  /** 023 FR-013: the database's periods, which word the date choices. */
  periods: ReviewPeriods;
  /** 029 FR-006: the places to choose from, by name. */
  locations?: StorageLocation[];
  onChange: (patch: Partial<Filters>) => void;
}

/** A location filter as its menu item's value. */
function locationValue(filter: StorageLocationFilter): string {
  return typeof filter === "object" ? `at:${filter.at}` : filter;
}

function locationFilter(value: string): StorageLocationFilter {
  return value.startsWith("at:") ? { at: Number(value.slice(3)) } : (value as "any" | "none");
}

/** The Filter button, saying how many filters are on (021 FR-006). It takes
 * and forwards the props the menu's trigger hands it. */
const FilterButton = forwardRef<HTMLButtonElement, ButtonProps & { on: number }>(
  function FilterButton({ on, ...trigger }, ref) {
    const state = on === 0 ? "None" : `${on} on`;
    return (
      <Button
        {...trigger}
        ref={ref}
        size="sm"
        className="hd-groupby"
        aria-label={`Filter, ${state}`}
      >
        <span className="hd-groupby__prompt">Filter</span>
        <span className="hd-groupby__value">{state}</span>
        <Icon name="chevronDown" size={16} />
      </Button>
    );
  },
);

/** The Documents group, the same on every page that has it (034 FR-001, FR-014). */
function DocumentsGroup({
  documents,
  onChange,
}: {
  documents: DocumentFilter;
  onChange: (documents: DocumentFilter) => void;
}) {
  return (
    <MenuRadioGroup
      value={documents}
      onValueChange={(value) => onChange(value as DocumentFilter)}
      label="Documents"
    >
      <MenuRadioItem value="any">Any</MenuRadioItem>
      <MenuRadioItem value="with">With documents</MenuRadioItem>
      <MenuRadioItem value="without">Without documents</MenuRadioItem>
    </MenuRadioGroup>
  );
}

/** The Insurance page's Filter control: the same button and Documents group,
 * and no other (034 FR-014). */
export function PolicyFilterMenu({
  documents,
  onChange,
}: {
  documents: DocumentFilter;
  onChange: (documents: DocumentFilter) => void;
}) {
  return (
    <Menu trigger={<FilterButton on={documents === "any" ? 0 : 1} />}>
      <DocumentsGroup documents={documents} onChange={onChange} />
    </Menu>
  );
}

/** The list pages' "Filter" control: a button saying how many filters are on
 * that opens a menu of two radio groups, built as the "Group by" menu is
 * (021 contracts/ui-filters.md §2, research.md §4). */
export function FilterMenu({
  noun,
  periods,
  includeDisposed,
  photos,
  documents,
  valueUpdated,
  lastVerified,
  storageLocation,
  locations = [],
  onChange,
}: FilterMenuProps) {
  const on = filtersOn({
    includeDisposed,
    photos,
    documents,
    valueUpdated,
    lastVerified,
    storageLocation,
  });
  return (
    <Menu trigger={<FilterButton on={on} />}>
      <MenuRadioGroup
        value={includeDisposed ? "show" : "hide"}
        onValueChange={(value) => onChange({ includeDisposed: value === "show" })}
        label={`Disposed ${noun}`}
      >
        <MenuRadioItem value="hide">Hide</MenuRadioItem>
        <MenuRadioItem value="show">Show</MenuRadioItem>
      </MenuRadioGroup>
      <MenuSeparator />
      <MenuRadioGroup
        value={photos}
        onValueChange={(value) => onChange({ photos: value as PhotoFilter })}
        label="Photos"
      >
        <MenuRadioItem value="any">Any</MenuRadioItem>
        <MenuRadioItem value="with">With photos</MenuRadioItem>
        <MenuRadioItem value="without">Without photos</MenuRadioItem>
      </MenuRadioGroup>
      <MenuSeparator />
      <DocumentsGroup documents={documents} onChange={(value) => onChange({ documents: value })} />
      {/* 023 FR-014 (023 contracts/ui-review-dates.md §6): two choices each,
          worded with the database's periods, so the menu grows by little. */}
      <MenuSeparator />
      <MenuRadioGroup
        value={valueUpdated}
        onValueChange={(value) => onChange({ valueUpdated: value as ReviewFilter })}
        label="Value updated"
      >
        <MenuRadioItem value="any">Any</MenuRadioItem>
        <MenuRadioItem value="over">{overAgo(periods.valueMonths)}</MenuRadioItem>
      </MenuRadioGroup>
      <MenuSeparator />
      <MenuRadioGroup
        value={lastVerified}
        onValueChange={(value) => onChange({ lastVerified: value as ReviewFilter })}
        label="Last verified"
      >
        <MenuRadioItem value="any">Any</MenuRadioItem>
        <MenuRadioItem value="over">{overAgo(periods.verificationMonths)}</MenuRadioItem>
      </MenuRadioGroup>
      {/* 029 FR-006: shown once there is a place to choose, and scrolling with the menu. */}
      {locations.length > 0 && (
        <>
          <MenuSeparator />
          <MenuRadioGroup
            value={locationValue(storageLocation)}
            onValueChange={(value) => onChange({ storageLocation: locationFilter(value) })}
            label="Storage location"
          >
            <MenuRadioItem value="any">Any</MenuRadioItem>
            {locations.map((location) => (
              <MenuRadioItem key={location.id} value={`at:${location.id}`}>
                {location.name}
              </MenuRadioItem>
            ))}
            <MenuRadioItem value="none">{NO_STORAGE_LOCATION}</MenuRadioItem>
          </MenuRadioGroup>
        </>
      )}
    </Menu>
  );
}

/** Clears the search and puts the filters back to their defaults in one
 * click, shown only while there is something to reset (021 FR-007,
 * contracts/ui-filters.md §3). */
export function ResetAllButton({ visible, onReset }: { visible: boolean; onReset: () => void }) {
  if (!visible) return null;
  return (
    <Button
      variant="ghost"
      size="sm"
      icon="revert"
      title="Clear the search and reset the filters"
      onClick={onReset}
    >
      Reset all
    </Button>
  );
}
