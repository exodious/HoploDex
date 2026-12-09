import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

// 039 FR-001, FR-012 to FR-014: tokens.css states its pairs meet WCAG 2.1 AA
// (4.5:1 for text, 3:1 for control borders and the coverage summary's
// segments), in light and dark, and its three palette blocks stay identical.
// Run with TOKEN_FIGURES=1 to print every measured ratio.

const css = fs.readFileSync(path.join(__dirname, "tokens.css"), "utf8");

function block(start: string): Record<string, string> {
  const from = css.indexOf(start);
  if (from < 0) throw new Error(`tokens.css has no ${start} block`);
  const body = css.slice(css.indexOf("{", from) + 1, css.indexOf("}", from));
  return Object.fromEntries(
    [...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})\s*;/g)].map((m) => [m[1], m[2]]),
  );
}

const light = block(":root {");
const darkAuto = block(':root:not([data-theme="light"]) {');
const darkForced = block(':root[data-theme="dark"] {');

const channel = (hex: string, i: number) => parseInt(hex.slice(1 + 2 * i, 3 + 2 * i), 16) / 255;
const linear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const luminance = (hex: string) =>
  0.2126 * linear(channel(hex, 0)) +
  0.7152 * linear(channel(hex, 1)) +
  0.0722 * linear(channel(hex, 2));
export function ratio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
/** `top` over `under` at `alpha`, as the bar's translucent chips are drawn. */
function over(top: string, under: string, alpha: number): string {
  const mixed = [0, 1, 2].map((i) =>
    Math.round((channel(top, i) * alpha + channel(under, i) * (1 - alpha)) * 255),
  );
  return `#${mixed.map((n) => n.toString(16).padStart(2, "0")).join("")}`;
}

const TEXT: [string, string][] = [
  ["ink", "vellum"],
  ["ink", "sheet"],
  ["ink", "sheet-sunk"],
  ["ink-2", "vellum"],
  ["ink-2", "sheet"],
  ["ink-2", "sheet-sunk"],
  ["ink-3", "sheet"],
  ["ink-3", "vellum"],
  ["niter", "sheet"],
  ["niter", "vellum"],
  ["niter", "niter-wash"],
  ["blaze-ink", "blaze-wash"],
  ["blaze-ink", "sheet"],
  ["od", "od-wash"],
  ["od", "sheet"],
  ["danger", "danger-wash"],
  ["danger", "sheet"],
  ["on-ink", "danger"],
  ["on-ink", "blaze-ink"],
  ["bar-ink", "bar"],
  ["bar-dim", "bar"],
  ["head-ink", "head"],
  ["ink", "head"],
  ["ink-2", "head"],
  ["primary-ink", "primary"],
  ["overdue", "overdue-wash"],
  ["overdue", "sheet"],
];
const CONTROL: [string, string][] = [
  ["rule-strong", "sheet"],
  ["rule-strong", "vellum"],
  ["niter", "vellum"],
  ["niter", "sheet"],
  ["primary", "vellum"],
  ["primary", "sheet"],
  ["trim", "bar"],
  ["bar-ink", "bar"],
  ["blaze", "sheet"],
  ["blaze-ink", "sheet"],
  ["od", "sheet"],
  ["od", "od-wash"],
  ["ink-3", "sheet"],
];

describe.each([
  ["light", light],
  ["dark", darkForced],
])("tokens.css, %s", (_, palette) => {
  const figure = (fg: string, bg: string) => ratio(palette[fg], palette[bg]);

  it.each(TEXT)("text %s on %s is at least 4.5:1", (fg, bg) => {
    if (process.env.TOKEN_FIGURES)
      console.log(`text ${_} ${fg} on ${bg}: ${figure(fg, bg).toFixed(2)}`);
    expect(figure(fg, bg)).toBeGreaterThanOrEqual(4.5);
  });

  it.each(CONTROL)("control %s on %s is at least 3:1", (fg, bg) => {
    if (process.env.TOKEN_FIGURES)
      console.log(`control ${_} ${fg} on ${bg}: ${figure(fg, bg).toFixed(2)}`);
    expect(figure(fg, bg)).toBeGreaterThanOrEqual(3);
  });

  it("the bar's ink is at least 4.5:1 on a tab's count chip", () => {
    const chip = over("#ffffff", palette.bar, 0.12);
    expect(ratio(palette["bar-ink"], chip)).toBeGreaterThanOrEqual(4.5);
  });
});

describe("tokens.css, the three blocks", () => {
  it("define the same dark palette twice, as the file requires", () => {
    expect(darkAuto).toEqual(darkForced);
  });

  it("give every token of the light block a dark value", () => {
    const names = (palette: Record<string, string>) => Object.keys(palette).sort();
    expect(names(darkForced)).toEqual(names(light).filter((name) => name in darkForced));
    for (const name of ["bar", "trim", "head", "primary", "overdue", "overdue-wash"]) {
      expect(darkForced).toHaveProperty(name);
    }
  });
});
