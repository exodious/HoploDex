# Contract: the Insurance page's search (spec 024)

## Where

Inside the "Policies" section, between its heading and the cards, in the `hd-toolbar` with `role="search"` the other pages use. Shown only when the database has a policy.

## The box

The shared `SearchBar`: accessible name "Search policies", placeholder "Search policies…". `useSearchShortcut` ("/" and Ctrl/⌘+F), `SEARCH_DEBOUNCE_MS`, Escape and the clear button, `aria-busy` while fetching.

## While a search is on

| Part | Shows |
|---|---|
| Heading count | "2 of 5": cards listed of all policies |
| Results line (`hd-results-note`, `aria-live="polite"`) | "1 policy matches “text”." / "2 policies match “text”." / "No policies match “text”.", then "Clear search" |
| No match | `hd-empty hd-empty--compact`: "Search looks through every policy detail and the names of its documents. Try a shorter or different term." |
| Cards | the matching `PolicyCard`s, unchanged, in the usual order |
| Totals, coverage bar, "Not covered", "No estimated value" | unchanged |

A failed fetch shows the other pages' error banner (`hd-banner hd-banner--error`, `role="alert"`).
