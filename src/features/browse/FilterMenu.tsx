import { Button, Icon, Menu, MenuRadioGroup, MenuRadioItem, MenuSeparator } from "../../components";
import { filtersOn } from "./types";
import type { Filters, PhotoFilter } from "./types";

export interface FilterMenuProps extends Filters {
  /** The records the page lists, for the "Disposed …" heading. */
  noun: "firearms" | "accessories";
  onChange: (patch: Partial<Filters>) => void;
}

/** The list pages' "Filter" control: a button saying how many filters are on
 * that opens a menu of two radio groups, built as the "Group by" menu is
 * (021 contracts/ui-filters.md §2, research.md §4). */
export function FilterMenu({ noun, includeDisposed, photos, onChange }: FilterMenuProps) {
  const on = filtersOn({ includeDisposed, photos });
  const state = on === 0 ? "None" : `${on} on`;
  return (
    <Menu
      trigger={
        <Button size="sm" className="hd-groupby" aria-label={`Filter, ${state}`}>
          <span className="hd-groupby__prompt">Filter</span>
          <span className="hd-groupby__value">{state}</span>
          <Icon name="chevronDown" size={16} />
        </Button>
      }
    >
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
