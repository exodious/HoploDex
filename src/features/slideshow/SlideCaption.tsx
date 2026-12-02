import { useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { CAPTION_COLORS, readInk } from "./captionInk";
import type { Ink } from "./captionInk";
import type { Slide } from "./useSlides";

export interface CaptionText {
  name: string;
  disposed: boolean;
  /** Blank ones already left out (030 FR-020). */
  lines: string[];
}

const rgb = (c: number[], alpha = 1) => `rgb(${c.join(" ")} / ${alpha})`;

/** The details drawn over the photo in a corner, like a music video's credit
 * (030 FR-018). Its text color follows what is under it (030 FR-019). */
export function SlideCaption({
  text,
  slide,
  onOpenRecord,
}: {
  text: CaptionText;
  slide: Slide;
  onOpenRecord: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [ink, setInk] = useState<Ink>("light");

  useLayoutEffect(() => {
    function read() {
      const element = box.current;
      const screen = element?.offsetParent?.getBoundingClientRect();
      if (!element || !screen || !slide.image) {
        setInk("light");
        return;
      }
      const rect = element.getBoundingClientRect();
      setInk(
        readInk(slide.image, screen, {
          x: rect.x - screen.x,
          y: rect.y - screen.y,
          width: rect.width,
          height: rect.height,
        }),
      );
    }
    read();
    window.addEventListener("resize", read);
    return () => window.removeEventListener("resize", read);
  }, [slide, text]);

  const { text: color, shade, alpha } = CAPTION_COLORS[ink];
  return (
    <div
      ref={box}
      className="hd-show__caption"
      role="group"
      aria-label="Details"
      data-ink={ink}
      style={
        {
          "--caption-ink": rgb(color),
          "--caption-shade": rgb(shade, alpha),
          "--caption-edge": rgb(shade),
        } as CSSProperties
      }
    >
      <p className="hd-show__caption-name">{text.name}</p>
      {text.disposed && <p>Disposed</p>}
      {text.lines.map((line) => (
        <p key={line}>{line}</p>
      ))}
      <button type="button" className="hd-show__open" onClick={onOpenRecord}>
        Open record
      </button>
    </div>
  );
}
