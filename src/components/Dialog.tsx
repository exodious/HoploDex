import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import * as RadixDialog from "@radix-ui/react-dialog";
import { CloseGuardContext } from "./closeGuard";
import type { CloseGuardContextValue } from "./closeGuard";
import { ConfirmDialog } from "./ConfirmDialog";
import { Icon } from "./Icon";
import { LOCK_SHORTCUT, useLock } from "./lock";
import { currentOpener, placeFocus } from "./placeFocus";
import { useShownOnceLoaded } from "./useShownOnceLoaded";
import "./components.css";

const FIRST_FIELD = [
  "[autofocus]",
  ".hd-dialog__body input:not([type='hidden']):not([tabindex='-1']):not(:disabled)",
  ".hd-dialog__body textarea",
  ".hd-dialog__body button:not(:disabled)",
].join(", ");

/** Rendered inside a dialog while something it shows is still being read: the
 * dialog stays unseen until then, so it appears at the size it keeps rather
 * than moving as it grows (#400, #116). After `LOAD_WAIT_MS` it shows anyway. */
export function DialogLoading({ when }: { when: boolean }) {
  const shown = useShownOnceLoaded(true, !when);
  return shown ? null : <span hidden data-dialog-loading />;
}

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: ReactNode;
  /** Pinned below the scrolling body — the dialog's actions. */
  footer?: ReactNode;
  /** `xl` is the document viewer's: 90 vw by 90 vh. */
  size?: "sm" | "md" | "lg" | "xl";
  /** For forms: children render their own `.hd-dialog__body` and
   * `.hd-dialog__footer` (inside a `.hd-dialog__form`), keeping the submit
   * button inside the <form> so Enter submits and pending state is local. */
  bare?: boolean;
  /** One height, whatever it holds (less in a shorter window), for a dialog
   * whose steps read in place, so none of them moves it (#400). `"window"`
   * makes that height all the window allows. */
  tall?: boolean | "window";
  /** `false` while something runs that must not be interrupted: no close
   * button, and Escape or a click outside do nothing. */
  dismissible?: boolean;
  /** Where focus goes when it closes, for a caller whose opening control is
   * gone by then (#315); without it, or when it returns nothing, focus goes
   * back to the control that opened the dialog. */
  returnFocusTo?: () => HTMLElement | null | undefined;
  children: ReactNode;
}

/** Shared dialog shell (focus trap, Escape-to-close, ARIA labeling via
 * Radix) — no screen builds its own modal. Header and footer stay put
 * while a long body scrolls, so a form's Save is always in reach. While a
 * database is open, the header also has a lock button beside the close
 * button, since the dialog covers the top bar's (003 contracts/ui-databases.md
 * §4); a lock keeps a form's unsaved input as pending changes (003 FR-039). */
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  footer,
  size = "md",
  bare = false,
  tall = false,
  dismissible = true,
  returnFocusTo,
  children,
}: DialogProps) {
  const contentRef = useRef<HTMLDivElement>(null);
  const lock = useLock();
  // No screen wires its opening button up as a Radix `Trigger` (each opens
  // from its own state instead), so Radix's own focus-restore never fires;
  // this captures and restores it here, once, for every dialog.
  const previouslyFocused = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (open) previouslyFocused.current = currentOpener();
  }, [open]);
  // A form inside with unsaved changes asks before Escape, the close button
  // or its Cancel closes it (014 FR-021a, research.md §4).
  const isDirty = useRef<(() => boolean) | null>(null);
  const [asking, setAsking] = useState<(() => void) | null>(null);
  const guard = useMemo<CloseGuardContextValue>(
    () => ({
      register: (dirty) => {
        isDirty.current = dirty;
        return () => {
          if (isDirty.current === dirty) isDirty.current = null;
        };
      },
      request: (close) => {
        if (isDirty.current?.()) setAsking(() => close);
        else close();
      },
    }),
    [],
  );
  useEffect(() => {
    if (!open) setAsking(null);
  }, [open]);
  return (
    <RadixDialog.Root
      open={open}
      onOpenChange={(next) => {
        if (next) onOpenChange(next);
        else if (dismissible) guard.request(() => onOpenChange(false));
      }}
    >
      <RadixDialog.Portal>
        <RadixDialog.Overlay className="hd-dialog__overlay" />
        <RadixDialog.Content
          ref={contentRef}
          className={`hd-dialog__content hd-dialog__content--${size}${tall ? " hd-dialog__content--tall" : ""}${tall === "window" ? " hd-dialog__content--window" : ""}`}
          // Radix wires aria-describedby to the Description automatically;
          // opting out explicitly when there is none silences its warning.
          {...(description ? {} : { "aria-describedby": undefined })}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            placeFocus(returnFocusTo?.() ?? previouslyFocused.current);
          }}
          onOpenAutoFocus={(event) => {
            // Start in the first field rather than on the header's close
            // button, which Radix would otherwise focus first — unless the
            // content already put focus somewhere itself (a form opened on a
            // specific field).
            const focused = document.activeElement;
            if (
              focused &&
              focused !== contentRef.current &&
              contentRef.current?.contains(focused)
            ) {
              event.preventDefault();
              return;
            }
            const first = contentRef.current?.querySelector<HTMLElement>(FIRST_FIELD);
            if (first) {
              event.preventDefault();
              placeFocus(first);
            }
          }}
        >
          <header className="hd-dialog__header">
            <div>
              <RadixDialog.Title className="hd-dialog__title">{title}</RadixDialog.Title>
              {description && (
                <RadixDialog.Description className="hd-dialog__description">
                  {description}
                </RadixDialog.Description>
              )}
            </div>
            {dismissible && (
              <div className="hd-dialog__tools">
                {lock && (
                  <button
                    type="button"
                    className="hd-dialog__tool"
                    aria-label="Lock now"
                    title={`Lock now (${LOCK_SHORTCUT})`}
                    onClick={lock}
                  >
                    <Icon name="lock" />
                  </button>
                )}
                <RadixDialog.Close className="hd-dialog__tool" aria-label="Close">
                  <Icon name="close" />
                </RadixDialog.Close>
              </div>
            )}
          </header>
          <CloseGuardContext.Provider value={guard}>
            {bare ? children : <div className="hd-dialog__body">{children}</div>}
          </CloseGuardContext.Provider>
          {footer && <footer className="hd-dialog__footer">{footer}</footer>}
          <ConfirmDialog
            open={asking != null}
            onOpenChange={(next) => !next && setAsking(null)}
            title="Discard changes?"
            description="Your unsaved changes will be lost."
            confirmLabel="Discard"
            cancelLabel="Keep editing"
            onConfirm={() => {
              const close = asking;
              setAsking(null);
              close?.();
            }}
          />
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  );
}
