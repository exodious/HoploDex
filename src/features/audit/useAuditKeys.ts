// ← and → move between steps (036 FR-011). Esc is the app shell's, which goes
// back to the list. As the shell's Escape and the slideshow's keys, they leave
// a dialog, a menu or popover, a text field and any Ctrl, ⌘ or Alt chord alone;
// the photo viewer is a dialog, so the same check covers it.

import { useEffect } from "react";

export function useAuditKeys(onPrevious: () => void, onNext: () => void, enabled: boolean) {
  useEffect(() => {
    if (!enabled) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      if (event.defaultPrevented) return;
      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest("input, textarea, select, [contenteditable]")) return;
      if (
        document.querySelector(
          '[role="dialog"], [role="alertdialog"], [role="menu"], [data-radix-popper-content-wrapper]',
        )
      )
        return;
      event.preventDefault();
      if (event.key === "ArrowLeft") onPrevious();
      else onNext();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onPrevious, onNext, enabled]);
}
