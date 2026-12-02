import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { useRef } from "react";
import type { ReactNode } from "react";
import { FieldFrame } from "./Field";
import { useFieldIds } from "./fieldIds";
import type { FieldChange } from "./fieldChanges";
import { Icon } from "./Icon";
import { placeFocus } from "./placeFocus";
import "./components.css";

/** The most characters of names the closed control lists before it counts them. */
const MAX_LISTED = 40;

export interface MultiSelectOption {
  value: string;
  label: string;
}

export interface MultiSelectProps {
  label: string;
  /** The checked options' values. */
  values: string[];
  onValuesChange: (values: string[]) => void;
  options: MultiSelectOption[];
  /** Shown while nothing is checked. */
  placeholder?: string;
  /** Shown when `options` is empty. */
  emptyText?: string;
  error?: string;
  hint?: ReactNode;
  required?: boolean;
  id?: string;
  disabled?: boolean;
  fieldClassName?: string;
  /** Set while it differs from what is saved: the marker and revert (014 FR-006). */
  change?: FieldChange;
  /** A row after the options that runs an action and closes the list, such as
   * "New storage location…". */
  action?: { label: string; onSelect: () => void };
  /** What the choices are called, in plural, for the closed control's count
   * ("3 locations") when their names are too many to read on its one line. */
  noun?: string;
}

/** A labeled dropdown of checkable choices (029 research.md §6): the closed
 * control is one line naming the checked ones, and a choice toggles without
 * closing the list, so several can be picked in one visit. Enter or Space
 * toggles the focused choice and nothing else (#44); Escape closes the list. */
export function MultiSelect({
  label,
  values,
  onValuesChange,
  options,
  placeholder = "Choose…",
  emptyText = "Nothing to choose from.",
  error,
  hint,
  required,
  id,
  disabled,
  fieldClassName,
  change,
  action,
  noun = "choices",
}: MultiSelectProps) {
  const { inputId, hintId, errorId, changedId, describedBy } = useFieldIds(
    id,
    hint,
    error,
    change != null,
  );
  const labelId = `${inputId}-label`;
  const triggerRef = useRef<HTMLButtonElement>(null);
  const checked = new Set(values);
  const names = options.filter((o) => checked.has(o.value)).map((o) => o.label);
  // One line: the names while they fit, else how many there are.
  const joined = names.join(", ");
  const closedText =
    names.length > 1 && joined.length > MAX_LISTED ? `${names.length} ${noun}` : joined;

  function toggle(value: string, on: boolean) {
    // Keep the options' order, not the order they were checked in.
    onValuesChange(
      options.filter((o) => (o.value === value ? on : checked.has(o.value))).map((o) => o.value),
    );
  }

  return (
    <FieldFrame
      inputId={inputId}
      label={label}
      labelId={labelId}
      required={required}
      hint={hint}
      hintId={hintId}
      error={error}
      errorId={errorId}
      change={change}
      changedId={changedId}
      className={fieldClassName}
      disabled={disabled}
    >
      <DropdownMenu.Root>
        <DropdownMenu.Trigger
          ref={triggerRef}
          id={inputId}
          type="button"
          disabled={disabled}
          className={["hd-select__trigger", error && "hd-input--error"].filter(Boolean).join(" ")}
          aria-labelledby={labelId}
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
          data-placeholder={names.length === 0 ? "" : undefined}
        >
          <span className="hd-multiselect__value">
            {names.length === 0 ? placeholder : closedText}
          </span>
          <span className="hd-select__icon">
            <Icon name="chevronRight" size={16} style={{ transform: "rotate(90deg)" }} />
          </span>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            className="hd-menu hd-multiselect__content"
            align="start"
            sideOffset={4}
            loop
            aria-labelledby={labelId}
            // Radix focuses the trigger with a plain `focus()`; the ring
            // follows the last input instead (#114).
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              placeFocus(triggerRef.current);
            }}
          >
            {options.length === 0 && <p className="hd-multiselect__empty">{emptyText}</p>}
            {options.map((option) => (
              <DropdownMenu.CheckboxItem
                key={option.value}
                className="hd-menu__item hd-multiselect__item"
                checked={checked.has(option.value)}
                onCheckedChange={(on) => toggle(option.value, on)}
                // Stay open, so several can be checked in one visit.
                onSelect={(event) => event.preventDefault()}
              >
                <span className="hd-multiselect__box" aria-hidden>
                  <DropdownMenu.ItemIndicator>
                    <Icon name="check" size={14} />
                  </DropdownMenu.ItemIndicator>
                </span>
                <span className="hd-menu__label">{option.label}</span>
              </DropdownMenu.CheckboxItem>
            ))}
            {action && (
              <>
                <DropdownMenu.Separator className="hd-menu__separator" />
                <DropdownMenu.Item className="hd-menu__item" onSelect={action.onSelect}>
                  <span className="hd-menu__label">{action.label}</span>
                </DropdownMenu.Item>
              </>
            )}
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </FieldFrame>
  );
}
