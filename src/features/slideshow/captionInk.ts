/** Which of two text colors the caption takes over what lies under it
 * (030 FR-019, research.md §5). */
export type Ink = "light" | "dark";

type Rgb = [number, number, number];

/** The slideshow's background, which shows beside a photo of another shape. */
export const STAGE_COLOR: Rgb = [14, 18, 24];

/** Each ink's text and the soft shade of the opposite color behind it. */
export const CAPTION_COLORS: Record<Ink, { text: Rgb; shade: Rgb; alpha: number }> = {
  light: { text: [249, 250, 247], shade: STAGE_COLOR, alpha: 0.68 },
  dark: { text: [22, 28, 36], shade: [255, 255, 255], alpha: 0.68 },
};

/** WCAG relative luminance. */
export function luminance(r: number, g: number, b: number): number {
  const [lr, lg, lb] = [r, g, b].map((value) => {
    const c = value / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * lr + 0.7152 * lg + 0.0722 * lb;
}

/** WCAG contrast of two luminances. */
export function contrast(a: number, b: number): number {
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

/** The ink that stands out more from the average of these RGBA pixels. */
export function inkFor(pixels: Uint8ClampedArray): Ink {
  let total = 0;
  for (let i = 0; i < pixels.length; i += 4) {
    total += luminance(pixels[i], pixels[i + 1], pixels[i + 2]);
  }
  const under = total / (pixels.length / 4);
  return contrast(under, luminance(...CAPTION_COLORS.dark.text)) >
    contrast(under, luminance(...CAPTION_COLORS.light.text))
    ? "dark"
    : "light";
}

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Where `object-fit: contain` puts a whole photo in a screen. */
export function containRect(
  naturalWidth: number,
  naturalHeight: number,
  width: number,
  height: number,
): Box {
  const scale = Math.min(width / naturalWidth, height / naturalHeight);
  const shown = { width: naturalWidth * scale, height: naturalHeight * scale };
  return { x: (width - shown.width) / 2, y: (height - shown.height) / 2, ...shown };
}

const SAMPLE_WIDTH = 64;
const SAMPLE_HEIGHT = 32;

/** The ink for the part of the screen `box` covers, from a small drawing of
 * the photo as it lies there. Light, as for the bare background, when the
 * photo can't be drawn. */
export function readInk(
  image: HTMLImageElement,
  screen: { width: number; height: number },
  box: Box,
): Ink {
  if (!image.naturalWidth || !box.width || !box.height) return "light";
  const canvas = document.createElement("canvas");
  canvas.width = SAMPLE_WIDTH;
  canvas.height = SAMPLE_HEIGHT;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return "light";
  context.fillStyle = `rgb(${STAGE_COLOR.join(" ")})`;
  context.fillRect(0, 0, SAMPLE_WIDTH, SAMPLE_HEIGHT);
  const photo = containRect(image.naturalWidth, image.naturalHeight, screen.width, screen.height);
  const across = SAMPLE_WIDTH / box.width;
  const down = SAMPLE_HEIGHT / box.height;
  context.drawImage(
    image,
    (photo.x - box.x) * across,
    (photo.y - box.y) * down,
    photo.width * across,
    photo.height * down,
  );
  return inkFor(context.getImageData(0, 0, SAMPLE_WIDTH, SAMPLE_HEIGHT).data);
}
