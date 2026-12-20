import { useEffect, useRef } from "react";

/** In a destructive question whose body holds a control, focus would start in
 * the body; this puts it on Cancel instead, so Enter never confirms (the one
 * Enter rule, #44). Render it inside the body. It waits a tick, since the
 * dialog places its own focus as it opens. */
export function CancelFirst() {
  const marker = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const dialog = marker.current?.closest('[role="alertdialog"]');
    const timer = setTimeout(() => dialog?.querySelector<HTMLElement>("footer button")?.focus(), 0);
    return () => clearTimeout(timer);
  }, []);
  return <span ref={marker} hidden />;
}
