import { describe, expect, it } from "vitest";
import { CAPTION_COLORS, containRect, contrast, inkFor, luminance, readInk } from "./captionInk";

/** RGBA pixels of the given colors, one each. */
function pixels(...colors: [number, number, number][]): Uint8ClampedArray {
  return new Uint8ClampedArray(colors.flatMap((c) => [...c, 255]));
}

const WHITE: [number, number, number] = [255, 255, 255];
const BLACK: [number, number, number] = [0, 0, 0];

describe("the caption's text color (030 FR-019, research.md §5)", () => {
  // 030 US3-8.
  it("is dark over a light photo and light over a dark one", () => {
    expect(inkFor(pixels(WHITE, [230, 225, 220]))).toBe("dark");
    expect(inkFor(pixels(BLACK, [30, 34, 40]))).toBe("light");
  });

  it("follows the average over a photo that is part light, part dark", () => {
    expect(inkFor(pixels(WHITE, WHITE, WHITE, BLACK))).toBe("dark");
    expect(inkFor(pixels(WHITE, BLACK, BLACK, BLACK, BLACK, BLACK, BLACK, BLACK))).toBe("light");
  });

  // 030 SC-004: whatever is under it, the text stands out from its shade.
  it.each(["light", "dark"] as const)(
    "keeps 4.5:1 against its shade over black and white (%s text)",
    (ink) => {
      const { text, shade, alpha } = CAPTION_COLORS[ink];
      for (const under of [BLACK, WHITE]) {
        const seen = shade.map((c, i) => c * alpha + under[i] * (1 - alpha)) as [
          number,
          number,
          number,
        ];
        expect(contrast(luminance(...text), luminance(...seen))).toBeGreaterThanOrEqual(4.5);
      }
    },
  );

  it("knows where a whole photo lies in the screen, with the dark border beside or above it", () => {
    expect(containRect(400, 200, 1000, 1000)).toEqual({ x: 0, y: 250, width: 1000, height: 500 });
    expect(containRect(200, 400, 1000, 1000)).toEqual({ x: 250, y: 0, width: 500, height: 1000 });
  });

  it("is light, the dark screen's own, where the photo can't be read", () => {
    const image = { naturalWidth: 0, naturalHeight: 0 } as HTMLImageElement;
    const box = { x: 0, y: 0, width: 100, height: 100 };
    expect(readInk(image, { width: 800, height: 600 }, box)).toBe("light");
  });
});
