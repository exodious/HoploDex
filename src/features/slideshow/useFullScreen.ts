import { useCallback, useEffect, useRef, useState } from "react";
import { isWindowFullscreen, setWindowFullscreen } from "../../services/tauriClient";

/** True full screen for the slideshow (030 FR-013). Leaving the slideshow by
 * any way ends a full screen it started, and leaves one the window already had. */
export function useFullScreen(): { fullScreen: boolean; toggle: () => void } {
  const [fullScreen, setFullScreen] = useState(false);
  const started = useRef(false);
  const left = useRef(false);

  useEffect(() => {
    left.current = false;
    // The OS can end full screen by its own means.
    function sync() {
      void isWindowFullscreen().then((now) => {
        if (left.current) return;
        if (!now) started.current = false;
        setFullScreen(now);
      });
    }
    sync();
    window.addEventListener("resize", sync);
    return () => {
      left.current = true;
      window.removeEventListener("resize", sync);
      if (started.current) void setWindowFullscreen(false);
      started.current = false;
    };
  }, []);

  const toggle = useCallback(() => {
    void (async () => {
      const next = !(await isWindowFullscreen());
      if (next && left.current) return;
      started.current = next;
      await setWindowFullscreen(next);
      // Left while the window was still changing.
      if (next && left.current) await setWindowFullscreen(false);
      else setFullScreen(next);
    })();
  }, []);

  return { fullScreen, toggle };
}
