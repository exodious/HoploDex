# Quickstart: Niter Colors

1. `scripts/dev-container.sh npm run build && scripts/dev-container.sh npm run screenshots -- --screenshots=e2e/screenshots-out/after`, then look at the `01-collection-list`, `140-collection-sorted-by-last-verified`, `04-record` and insurance shots in light and dark: the blue bar with its bronze line, the summary bar and its legend, and, in shot 140, the clock and teal on the lines past their period.
2. `scripts/dev-container.sh npx vitest run src/styles/tokens.test.ts` (set `TOKEN_FIGURES=1` to print every ratio).
3. Sort the Collection by Make & model: no date line shows and nothing is marked.
