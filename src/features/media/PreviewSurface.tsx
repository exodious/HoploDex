// The viewer's PDF page area: the placeholder region the PDF surface (a child
// web view the backend places over the window) is laid over. Contract:
// 007 contracts/ui-document-preview.md §2 ("Page area"), 007 research.md §3 and §15.
import { useCallback, useEffect, useRef, useState } from "react";
import { useSessionScope } from "../session/sessionScope";
import { onPdfReady, setPreviewBounds } from "./mediaService";

/** Anything drawn above the viewer hides the surface, which is a separate
 * web view and would otherwise cover it: the delete ConfirmDialog, a Menu, a
 * toast. The page is asked, so no screen has to say so. */
const COVERS = '[role="alertdialog"], [role="menu"], .hd-toast';

export interface PreviewSurfaceProps {
  previewId: number;
  /** The document's name, for the label and the progress line. */
  name: string;
  /** Hold the surface hidden while the native confirmation is up. */
  hidden?: boolean;
}

export function PreviewSurface({ previewId, name, hidden = false }: PreviewSurfaceProps) {
  const scope = useSessionScope();
  const region = useRef<HTMLDivElement>(null);
  const [ready, setReady] = useState(false);
  const sent = useRef("");

  const sendBounds = useCallback(() => {
    const element = region.current;
    if (!element) return;
    const area = element.getBoundingClientRect();
    // The backend refuses a size under 1 px; a collapsed area has nothing to show.
    if (!(area.width >= 1) || !(area.height >= 1)) return;
    // Where it is in the window's view of the page, which a pinch magnifies
    // and moves over the page (033 FR-011).
    const view = window.visualViewport;
    const left = area.left - (view?.offsetLeft ?? 0);
    const top = area.top - (view?.offsetTop ?? 0);
    // The part inside the window: in a short window the viewer scrolls, which
    // can take the area past an edge, where the surface can't go (033 FR-008).
    const x = Math.max(0, left);
    const y = Math.max(0, top);
    const inside = {
      width: Math.min(left + area.width, view?.width ?? window.innerWidth) - x,
      height: Math.min(top + area.height, view?.height ?? window.innerHeight) - y,
    };
    const shown = inside.width >= 1 && inside.height >= 1;
    // Scrolled out of view, it is hidden, at a place the backend accepts.
    const { width, height } = shown ? inside : { width: 1, height: 1 };
    const visible = shown && !hidden && document.querySelector(COVERS) === null;
    // The rectangle is in CSS px; a page zoom (an OS text size) makes those
    // larger than the window's logical px, which the backend works out from this.
    // A pinch makes them larger still. WebKitGTK and WKWebView put it in the
    // ratio, and the window's width (`innerWidth`) shrinks with the view while
    // the layout viewport's (`clientWidth`) stays; WebView2 keeps it apart, in
    // `visualViewport.scale`, with the window's width as it was, so it is
    // multiplied in.
    const scale = view?.scale ?? 1;
    const layout = document.documentElement.clientWidth;
    const inRatio =
      Math.abs(window.innerWidth * scale - layout) < Math.abs(window.innerWidth - layout);
    const ratio = window.devicePixelRatio * (scale > 1 && !inRatio ? scale : 1);
    const key = `${previewId}|${x}|${y}|${width}|${height}|${ratio}|${visible}`;
    if (key === sent.current) return;
    sent.current = key;
    setPreviewBounds(scope, previewId, { x, y, width, height }, ratio, visible).catch(() => {
      // PREVIEW_CLOSED: the viewer is going away, or the lock closed it.
    });
  }, [scope, previewId, hidden]);

  useEffect(() => {
    setReady(false);
    return onPdfReady(previewId, () => {
      setReady(true);
      // The backend keeps the surface hidden until the document is ready,
      // whatever the bounds said: ask again, so that it is shown now.
      sent.current = "";
      sendBounds();
    });
  }, [previewId, sendBounds]);

  useEffect(() => {
    sent.current = "";
    sendBounds();
    const observer = new ResizeObserver(sendBounds);
    if (region.current) observer.observe(region.current);
    const covers = new MutationObserver(sendBounds);
    covers.observe(document.body, { childList: true, subtree: true });
    window.addEventListener("resize", sendBounds);
    // The dialog this sits in animates in, moving the area without resizing it.
    document.addEventListener("animationend", sendBounds, true);
    document.addEventListener("transitionend", sendBounds, true);
    // The viewer, scrolling in a short window, moves the area (033 FR-008).
    document.addEventListener("scroll", sendBounds, true);
    // A pinch magnifies and moves the view of the page (033 FR-011).
    window.visualViewport?.addEventListener("resize", sendBounds);
    window.visualViewport?.addEventListener("scroll", sendBounds);
    return () => {
      window.visualViewport?.removeEventListener("resize", sendBounds);
      window.visualViewport?.removeEventListener("scroll", sendBounds);
      observer.disconnect();
      covers.disconnect();
      window.removeEventListener("resize", sendBounds);
      document.removeEventListener("animationend", sendBounds, true);
      document.removeEventListener("transitionend", sendBounds, true);
      document.removeEventListener("scroll", sendBounds, true);
    };
  }, [sendBounds]);

  return (
    <div ref={region} className="hd-preview__surface" role="region" aria-label={`${name}, PDF`}>
      <span className="hd-sr-only">
        Press F6 to move into the document, and F6 again to come back.
      </span>
      <div className="hd-preview__preparing" aria-live="polite">
        {!ready && (
          <>
            <span className="hd-spinner" aria-hidden />
            <span>{`Preparing ${name}…`}</span>
          </>
        )}
      </div>
    </div>
  );
}
