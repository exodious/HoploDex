import { readFileSync } from "node:fs";
import postcss from "postcss";
import { describe, expect, it } from "vitest";

// 039 FR-001, US1-2: the Insurance page's titles and table header are in the
// heading blue, the header looking like the Collection table's. jsdom applies
// no stylesheets, so this reads the rules.

const insurance = postcss.parse(readFileSync("src/features/insurance/insurance.css", "utf8"));
const collection = postcss.parse(readFileSync("src/features/browse/collection.css", "utf8"));

/** What the rules naming exactly `selector` declare, the last one winning. */
function declared(css: postcss.Root, selector: string): Record<string, string> {
  const found: Record<string, string> = {};
  css.walkRules((rule) => {
    if (rule.selectors.includes(selector)) {
      rule.walkDecls((decl) => void (found[decl.prop] = decl.value));
    }
  });
  return found;
}

/** Every left and right padding any rule gives the policy table's `tag` cells. */
function sidePaddings(tag: "th" | "td"): string[] {
  const sides = new Set<string>();
  insurance.walkRules((rule) => {
    const cell = new RegExp(`^\\.hd-mini-table\\b.*\\b${tag}$`);
    if (!rule.selectors.some((s) => cell.test(s))) return;
    rule.walkDecls(/^padding/, (decl) => {
      const [top, right = top, , left = right] = decl.value.split(/\s+/);
      if (decl.prop === "padding") sides.add(right).add(left);
      if (decl.prop === "padding-left" || decl.prop === "padding-right") sides.add(decl.value);
    });
  });
  return [...sides];
}

describe("the Insurance page's headings (039 FR-001)", () => {
  it.each([".hd-section-title", ".hd-linklist__title", ".hd-policy__name", ".hd-mini-table th"])(
    "puts %s in the heading blue",
    (selector) => {
      expect(declared(insurance, selector).color).toBe("var(--head-ink)");
    },
  );

  it("gives the policy table's header the blue ground and the bronze line", () => {
    const th = declared(insurance, ".hd-mini-table th");
    expect(th.background).toBe("var(--head)");
    expect(th["border-bottom"]).toMatch(/var\(--trim\)$/);
  });

  it("gives the header the Collection header's side padding, matched in the cells", () => {
    const [, side] = declared(collection, ".hd-table :where(thead) th").padding.split(/\s+/);
    expect(sidePaddings("th")).toEqual([side]);
    expect(sidePaddings("td")).toEqual([side]);
  });
});
