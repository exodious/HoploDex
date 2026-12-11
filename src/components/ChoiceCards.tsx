import { useId } from "react";
import type { ReactNode } from "react";
import { ChangedMark } from "./ChangedMark";
import type { FieldChange } from "./fieldChanges";
import { keepEnterOut } from "./radioKeys";
import "./components.css";

export interface ChoiceCard<T extends string> {
  value: T;
  label: string;
  description?: string;
  art?: ReactNode;
}

export interface ChoiceCardsProps<T extends string> {
  label: string;
  value: T | "";
  onChange: (value: T) => void;
  options: ChoiceCard<T>[];
  error?: string;
  /** A note under the cards, in the hint style of the other fields. */
  hint?: string;
  /** What the question is about, in the same style, above the cards. */
  intro?: string;
  /** Marks the group while nothing is chosen: this beside its label, and
   * dashed card borders (040 FR-007). */
  unchosen?: string;
  disabled?: boolean;
  required?: boolean;
  /** Minimum card width; cards wrap onto more rows below it. */
  minCardWidth?: number;
  /** Set while it differs from what is saved: the marker and revert (014 FR-009). */
  change?: FieldChange;
}

/** A radio group of larger cards, for choices that benefit from a picture
 * or a sentence of explanation (firearm type, coverage kind, disposition). */
export function ChoiceCards<T extends string>({
  label,
  value,
  onChange,
  options,
  error,
  hint,
  intro,
  unchosen,
  disabled,
  required,
  minCardWidth = 150,
  change,
}: ChoiceCardsProps<T>) {
  const name = useId();
  const labelId = `${name}-label`;
  const errorId = `${name}-error`;
  const hintId = `${name}-hint`;
  const changedId = `${name}-changed`;
  const introId = `${name}-intro`;
  const unchosenId = `${name}-unchosen`;
  const mark = value === "" ? unchosen : undefined;
  // A labeled radiogroup rather than a <fieldset>: WebKitGTK counts a
  // fieldset's legend twice when a dialog first sizes itself, leaving the
  // dialog too tall until something else changes its layout.
  return (
    <div
      role="radiogroup"
      className={mark ? "hd-choices hd-choices--unchosen" : "hd-choices"}
      aria-labelledby={labelId}
      aria-describedby={
        [
          mark && unchosenId,
          intro && introId,
          change && changedId,
          error && errorId,
          hint && hintId,
        ]
          .filter(Boolean)
          .join(" ") || undefined
      }
      aria-invalid={error ? true : undefined}
      aria-required={required || undefined}
    >
      <span className="hd-field__label-row">
        <span id={labelId} className="hd-field__label" data-required={required || undefined}>
          {label}
        </span>
        {mark && (
          <span id={unchosenId} className="hd-badge hd-badge--info">
            {mark}
          </span>
        )}
        {change && (
          <ChangedMark
            label={label}
            change={change}
            id={changedId}
            focusTarget={() => {
              const radios = Array.from(document.getElementsByName(name)) as HTMLInputElement[];
              return radios.find((radio) => radio.checked) ?? radios[0] ?? null;
            }}
          />
        )}
      </span>
      {intro && (
        <p id={introId} className="hd-field__hint">
          {intro}
        </p>
      )}
      <div
        className={["hd-choices__grid", error && "hd-choices__grid--error"]
          .filter(Boolean)
          .join(" ")}
        style={{ gridTemplateColumns: `repeat(auto-fit, minmax(${minCardWidth}px, 1fr))` }}
      >
        {options.map((option) => (
          <label key={option.value} className="hd-choice">
            <input
              type="radio"
              name={name}
              value={option.value}
              checked={value === option.value}
              onChange={() => onChange(option.value)}
              required={required}
              disabled={disabled}
              onKeyDown={keepEnterOut}
            />
            <span className="hd-choice__face">
              {option.art && <span className="hd-choice__art">{option.art}</span>}
              <span className="hd-choice__label">{option.label}</span>
              {/* Keeps a space between label and description in the radio's
                  accessible name without relying on the column layout; the
                  flex container drops it visually. */}
              {option.description && " "}
              {option.description && (
                <span className="hd-choice__description">{option.description}</span>
              )}
            </span>
          </label>
        ))}
      </div>
      {hint && (
        <p id={hintId} className="hd-field__hint">
          {hint}
        </p>
      )}
      {error && (
        <p id={errorId} className="hd-field__error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
