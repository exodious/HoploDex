import { Button, Icon, Menu, MenuRadioGroup, MenuRadioItem, MenuSeparator } from "../../components";
import type { ListSort, SortDirection, SortOption } from "./types";

export interface SortMenuProps {
  value: ListSort;
  onChange: (next: ListSort) => void;
  /** The page's choices, in the menu's order. */
  options: SortOption[];
}

/** The "Sort by" control of the collection and Accessories pages: a button
 * naming the field and its order that opens a menu of what to sort by and
 * the order, worded for the field (022 contracts/ui-sort.md §2, §3;
 * 022 research.md §4). */
export function SortMenu({ value, onChange, options }: SortMenuProps) {
  const option = options.find((candidate) => candidate.value === value.by) ?? options[0];
  const words = option[value.direction];
  const orders: SortDirection[] = option.usual === "asc" ? ["asc", "desc"] : ["desc", "asc"];
  const chooseField = (by: string) => {
    const chosen = options.find((candidate) => candidate.value === by);
    if (chosen) onChange({ by: chosen.value, direction: chosen.usual });
  };
  return (
    <Menu
      trigger={
        <Button
          size="sm"
          className="hd-groupby"
          aria-label={`Sort by, ${option.label}, ${words.toLowerCase()}`}
        >
          <span className="hd-groupby__prompt">Sort by</span>
          <span className="hd-groupby__value">{option.label}</span>
          {/* Down for highest, newest and Z-to-A first: every "desc". */}
          <Icon name={value.direction === "desc" ? "arrowDown" : "arrowUp"} size={16} />
          <Icon name="chevronDown" size={16} />
        </Button>
      }
    >
      <MenuRadioGroup value={option.value} onValueChange={chooseField} label="Sort by">
        {options.map((candidate) => (
          <MenuRadioItem key={candidate.value} value={candidate.value}>
            {candidate.label}
          </MenuRadioItem>
        ))}
      </MenuRadioGroup>
      <MenuSeparator />
      <MenuRadioGroup
        value={value.direction}
        onValueChange={(direction) =>
          onChange({ by: option.value, direction: direction as SortDirection })
        }
        label="Order"
      >
        {orders.map((direction) => (
          <MenuRadioItem key={direction} value={direction}>
            {option[direction]}
          </MenuRadioItem>
        ))}
      </MenuRadioGroup>
    </Menu>
  );
}
