# Research: Niter Colors

## 1. The palette

**Decision**: Niter, as one set of values in the three blocks of `tokens.css`: ground `#e7ecf4` / `#0b1224`, sheet `#fdfdfb` / `#141d36`, ink `#121a2e` / `#e9edf7`, accent (focus, selection) `#2344be` / `#9db1ff`, bar `#1b2f7d` / `#16245c` with `#ffffff` ink and `#c3cdf3` / `#b9c4ee` dimmed, bronze trim `#d8a657`, heading ink `#1b2f7d` / `#c4d0ff` on `#dde4fb` / `#1c2850`, primary button `#2344be` / `#9db1ff`. The warning, all-clear and destructive colors are as before. Eight new tokens (`--bar`, `--bar-ink`, `--bar-dim`, `--trim`, `--head`, `--head-ink`, `--primary`, `--primary-ink`) and two for the highlight (`--overdue`, `--overdue-wash`: teal `#0a6470` on `#d8eef0`, `#78d0d8` on `#0f3137`).

**Why**: Niter is the owner's choice and the app's own blue and bronze; its blue is far from the blaze orange, olive and red, so a warning can't be taken for decoration.

**Applied**: the top bar redefines `--ink`, `--ink-2`, `--sheet-sunk`, `--rule-strong` and `--niter` for what it holds (tabs, brand, tools, the theme control and the focus ring), so those components keep their rules. Menus open outside the bar and keep the page's. The slideshow repeats the dark values (030) and gains the primary pair.

## 2. Contrast

**Decision**: `tokens.test.ts` parses the three blocks, requires the two dark ones to be identical, and measures 27 text and 12 control pairs in each theme (WCAG 2.1 relative luminance). The lowest text pair is 5.30:1 (light `--ink-3` on `--vellum`), the lowest control pair 3.28:1 (light `--rule-strong` on `--vellum`; it was 2.98:1 before, below the 3:1 `tokens.css` claims, FR-013).

**Focus on the bar**: the accent is 1.5 to 1.6:1 on the bar, so the bar sets `--niter` to its own ink for what it holds (FR-014).

## 3. The summary

**Decision**: a component of its own, `CoverageSummary.tsx`, built from the collection store's firearm and accessory summaries with the Insurance page's rule (a valued active record, its `insuranceWarning`), not a change to the Insurance page's `CoverageOverview`, whose figures and legend are unchanged (FR-010); only its bar and swatches take the same styles (FR-016). The unconfirmed kinds (`limit_not_recorded`, `locations_not_recorded`) are one segment, since the banner said them as one.

**Shapes**: covered is a flat wash of the Covered badge's green with an olive outline (filled, so a bar that is nearly all covered does not read as empty), under-insured striped, uninsured solid, unconfirmed hatched in ink, each with an outline in its own color so the segment is bounded 3:1 against the card, and each named in the legend.

**Color-blind check**: the figures come from the token values run through the Machado et al. (2009) protanopia, deuteranopia and tritanopia matrices (research §5).

## 4. The highlight

**Decision**: `ReviewLines` takes `valueOverdue` and `verificationDue` from the summary and marks a line with `.hd-mountline--overdue`: a clock icon (`Icon` gains `clock`), the teal ground, and screen-reader text. `valueOverdue` already reaches both lists; `verificationDue` is new (data-model.md). A line is judged by the backend's flag, so the highlight, the filter and the Insurance page's line agree on the cutoff (023 research.md §5).

**Why not a date comparison in the page**: the cutoff and its month arithmetic live once, in `review_dates.rs`.

## 5. Measured color-blind figures

See the pull request: the lowest distance between two segments' base colors under each simulation, and the segments' shapes.
