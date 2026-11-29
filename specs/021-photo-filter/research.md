# Research: Photo Filter

## §1 What "has photos" is tested by

**Decision**: an `EXISTS (SELECT 1 FROM photos p WHERE p.firearm_id = f.id)` term in `list_firearms`'s one statement (`p.accessory_id = a.id` in `list_accessories`), bound to the photo choice like `:include_disposed` is: `(:photos = 'any' OR (:photos = 'with') = EXISTS (…))`.

**Rationale**: `photos.firearm_id` and `photos.accessory_id` are indexed (`idx_photos_firearm`, `idx_photos_accessory`, 0001_initial.sql), so the test is one index probe per row the other terms leave. It reads the photos themselves (FR-002: at least one photo on the record's own row), so it is right whatever the thumbnail column holds.

**Alternatives considered**: `thumbnail_photo_id IS NOT NULL`, which needs no subquery. Rejected: the column is a designation (001 FR-008) set by `ON DELETE SET NULL` and by the photo commands, not a statement that photos exist, and the filter's correctness would rest on every past and future path keeping the two in step. A `photo_count` column kept by triggers: a schema step (CLAUDE.md: a new migration and its upgrade test) for a lookup the index already makes cheap.

## §2 The wire shape of the photo choice

**Decision**: `ListFirearmsInput` and `ListAccessoriesInput` gain `photos: PhotoFilter`, an enum serialized `"any" | "with" | "without"`, `#[serde(default)]` to `Any`. Both pages' browse state gains `photos` with the same three values. The export's `filter` is a `ListFirearmsInput`, so it carries the choice with no change of its own (§7).

**Rationale**: the shape of `includeDisposed` and `groupBy`: a closed set that serde refuses outside it (`VALIDATION_ERROR`, as any malformed input), defaulted so that every existing caller, test and the export keep their meaning.

**Alternatives considered**: `hasPhotos?: boolean` (absent = any). Rejected: three states in an optional boolean read worse at every call site and in the contract.

## §3 The shown value (FR-010, owner's 3c A)

**Decision**: `ListFirearmsOutput` gains `shownValue: number`, computed in `ops::list_firearms` by one function, `shown_value`: the estimated values of the set made of the active firearms the response lists and every active record below each of them in the mount graph (`MountGraph::below`; `list_firearms` already loads the graph for `mountedCounts`), each record counted once, since a record below one shown firearm may be another shown firearm. The values of the accessories below are read in one query of active accessories' ids and values. The heading's "of" figure is `get_value_summary`'s `collectionTotal`, which the page already has. The shown count is the number of active firearms in the returned groups, counted on the page.

**Rationale**: the owner's answer ("1 recommended"): the shown part of the collection's value is what "Current results" would export of active records, so an optic or suppressor counts with the firearm it is on, and "of" is the same total the heading shows the rest of the time, which already holds every active accessory, mounted or not (006 FR-008). The page has neither the graph nor the values below a firearm, so the sum is the backend's. A record below that is disposed adds nothing, as it adds nothing to the collection total (001 FR-025).

**Alternatives considered**: the shown firearms' own values out of the firearms' total (3c B), which matches the list's value column; the owner chose A. Summing on the page from `FirearmSummary.estimatedValue`: possible only for B.

## §4 The Filter menu

**Decision**: one shared component, `src/features/browse/FilterMenu.tsx`, used by both list pages, built like `GroupByMenu` from the shared `Menu`, `MenuRadioGroup` and `MenuRadioItem`: a `Button size="sm"` reading "Filter" then "None" or "N on" (the `hd-groupby` prompt and value styles), with the accessible name "Filter, None" or "Filter, 1 on", and a menu of two headed radio groups, "Disposed firearms" (or "Disposed accessories"): Hide, Show; and "Photos": Any, With photos, Without photos. A filter is "on" when it differs from its default.

**Rationale**: the menu, its keyboard handling, focus on the checked item and the radio roles are the shared ones `GroupByMenu` uses (constitution III), so the one new component is a composition with no new primitive. A disposed choice as a Hide/Show radio pair needs no checkbox menu item, which the shared `Menu` doesn't have. The Enter rule (#44) is the menu's own: Enter on a radio item chooses it.

**Alternatives considered**: a checkbox menu item for "Show disposed": a new shared primitive for one item. Rejected for that reason; the owner chose the mockup with Hide/Show.

## §5 Reset all

**Decision**: a ghost `Button size="sm" icon="revert"` reading "Reset all", right after the Filter button in the toolbar, rendered only while the page's search box holds text or a filter is on; it sets the search to empty and both filters to their defaults in one browse-state update, and leaves the grouping and the view. Its tooltip says what it does ("Clear the search and reset the filters"). Both pages render it from `FilterMenu.tsx` (`ResetAllButton`). When nothing matches and there is no search, the empty state offers "Reset filters" (filters only, since there is no search to clear).

**Rationale**: the owner's 3a C. It is not rendered while it would do nothing, as "Clear search" isn't. The search's own clear button and "Clear search" are unchanged (FR-007). The search box keeps no focus when Reset all empties it, as "Clear search" doesn't.

## §6 Browse state, "narrowed", and the heading

**Decision**: `BrowseState` and `AccessoryBrowseState` gain `photos`. The heading shows "N of M" while the fetched list's search is non-empty or its photo choice isn't Any, and reads from the result of that fetch, not from the controls' current values, so the heading never pairs a new filter with the previous list. `M` is the page's existing active count; on the collection page "$X of $Y" is `shownValue` of the same response and the summary's total (§3). The disposed count and the tab counts are unchanged.

**Rationale**: FR-009 counts active records; "Disposed firearms: Show" widens the list without narrowing the active records, so alone it leaves the heading as today. The state is `AppShell`'s, made afresh for each open of a database (`src/App.tsx` mounts the shell anew for each open), so FR-008 holds with no code.

## §7 Export's "Current results"

**Decision**: `ExportDialog`'s `exportFilter` passes `photos` and counts it as narrowing; the "Current results" description names the photo choice: "Active firearms with photos." / "Active firearms without photos." without a search, and "Firearms matching “colt” with photos, not counting disposed ones." with one ("…without photos…"; the existing wording when the choice is Any). `get_export_scope` and `export_collection` pass the filter to `list_firearms`, so they follow it with no backend change.

**Rationale**: 001's contract makes the export take "the currently-active `list_firearms` filter explicitly"; this keeps that true.

## §8 Performance

**Decision**: the release-only rows of `tests/performance_test.rs` gain `list_firearms` and `list_accessories` with each photo choice at 10,000 records of which 5,000 have one photo, with and without a search and grouped, held to the 500 ms budget (SC-002). Timings are recorded here and in the pull request.

**Measured** (release build, the Linux dev container, 10,000 firearms and 10,000 accessories with their mounts, half of each with one photo, `the_photo_filter_lists_within_budget_at_10k_plus_10k_records`):

| Choice | `list_firearms` alone / search / two-character search / grouped | `list_accessories` alone / search / two-character search / grouped |
|---|---|---|
| With photos | 63 / 49 / 50 / 55 ms | 54 / 34 / 36 / 50 ms |
| Without photos | 56 / 54 / 56 / 65 ms | 51 / 40 / 36 / 81 ms |

Every row is far inside the 500 ms budget; `shownValue`'s walk of the mounts below 5,000 listed firearms is included in the firearm rows.

## §9 Attack surface

**Decision**: unchanged. The change adds an enum field to the input of two existing session-scoped read commands, deserialized by serde and bound as an SQL parameter, and a number to one's output. No command, path, file access, capability, IPC origin or **Accepted** risk is added or changed, and no photo bytes are read by the new term (it tests a row's existence). The per-PR AI review confirms this.

## §10 Tests that change

**Decision**: `e2e/specs/record-firearm.e2e.ts` and `e2e/specs/accessories-dispose.e2e.ts` reach disposed records through `toggle("Show disposed")`; they move to a new `e2e/support/ui.ts` helper, `filter(choice)`, which opens the Filter menu and chooses a radio item by its text, as `groupBy` does. Vitest tests that find the "Show disposed" checkbox (`AccessoriesPage.test.tsx`, `CollectionPage.test.tsx`) move to the menu. The screenshot walk gains the open Filter menu and a filtered list on both pages.
