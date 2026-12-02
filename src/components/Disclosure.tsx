import { useId } from "react";
import type { ReactNode } from "react";
import { Icon } from "./Icon";
import "./components.css";

export interface DisclosureProps {
  /** Plain text, or the warning badge that heads a folded list (026 FR-011). */
  title: ReactNode;
  /** One line under the title saying what the group holds. While closed it
   * should read back what is recorded, so closing never hides a value. */
  summary?: ReactNode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Heading level of the title, to sit correctly under its section. */
  headingLevel?: 3 | 4;
  /** A field inside differs from what is saved: the closed summary says so
   * (014 FR-007). */
  changed?: boolean;
  children: ReactNode;
}

/** A group of optional fields a form can fold away (WAI-ARIA disclosure:
 * a heading holding a button with `aria-expanded`). Controlled, so the form
 * decides when it opens: on a recorded value, or on an error inside it.
 * Closed, its fields are not rendered, so they are never focusable; open,
 * they form a group named by the title. */
export function Disclosure({
  title,
  summary,
  open,
  onOpenChange,
  headingLevel = 4,
  changed = false,
  children,
}: DisclosureProps) {
  const folded = changed && !open;
  const id = useId();
  const panelId = `${id}-panel`;
  const titleId = `${id}-title`;
  const Heading = `h${headingLevel}` as const;
  return (
    <div className="hd-disclosure" data-open={open || undefined}>
      <Heading className="hd-disclosure__heading">
        <button
          type="button"
          className="hd-disclosure__trigger"
          aria-expanded={open}
          aria-controls={panelId}
          onClick={() => onOpenChange(!open)}
        >
          <Icon name="chevronRight" className="hd-disclosure__chevron" />
          <span className="hd-disclosure__text">
            <span className="hd-disclosure__title" id={titleId}>
              {title}
            </span>
            {/* Keeps a space between title and summary in the button's
                accessible name without relying on the column layout; the
                flex container drops it visually. */}
            {(summary || folded) && " "}
            {(summary || folded) && (
              <span className="hd-disclosure__summary">
                {summary}
                {folded && (summary ? " · Changed" : "Changed")}
              </span>
            )}
          </span>
        </button>
      </Heading>
      {open && (
        <div id={panelId} className="hd-disclosure__panel" role="group" aria-labelledby={titleId}>
          {children}
        </div>
      )}
    </div>
  );
}
