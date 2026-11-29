# Research: Unvalued Items

Spec: [spec.md](spec.md). The owner's choices are in spec.md's Clarifications. The options they were chosen from, with mockups, went to the owner in one decisions document. This file records the technical decisions that follow from them.

## §1 Where the count comes from

**Decision**: The Insurance page counts and lists the records with no estimated value from the browse summaries it already holds (`useCollection().firearms` and `.accessories`), as it already does for the covered, under-insured and uninsured groups. A record counts when it is active and its `estimatedValue` is `null`. `countKinds` splits the count into firearms and accessories, and `describeCounts` writes it ("2 firearms and 1 accessory").

**Rationale**: The page's list and the overview's bar already come from these summaries. Counting from the same records keeps the line, the section and each record's own page in agreement (020 SC-002). The store reloads after every change to the collection, so the count follows it (020 FR-006). At 10,000 records the extra filter is one more pass over an array the page already filters four times (020 SC-004).

**Alternatives considered**: a count or list in the backend's `ValueSummary` (rejected: a second source that could disagree with the list the page already derives, and an IPC and contract change for nothing the page lacks).

## §2 The line in the coverage overview

**Decision**: When the overview shows its bar and at least one record has no value, a `<p class="hd-overview__unvalued">` follows the legend inside the overview's `section` ("Coverage of the collection's value"): "{counts} {has|have} no estimated value, so these totals leave {it|them} out." It uses the page's muted ink (`--ink-2`), set off from the legend by a dashed rule (`--rule-strong`) and the spacing tokens, with no warning color or icon. When no record has a positive value, the overview shows its existing note to set values in place of the bar, and the line isn't added (020 FR-002, US1-5).

**Accessibility**: the line is plain text inside the labelled overview region, so a screen reader reads it with the bar's legend. The count is written with its kinds, never as a bare number (020 FR-009). It is not a live region: it changes only when the collection changes, as the legend does, and the legend isn't one either.

**Rationale**: The owner's choice (D1 B). The fact sits beside the bar that can otherwise read as all "Covered", without treating a missing value as being as serious as being uninsured (#56's decision).

## §3 $0 is a value

**Decision**: Only `estimatedValue == null` counts as no estimated value. Where the frontend tested `!estimatedValue`, which is true for `0` too, it now tells the two apart:

- the lists' coverage cell (`CoverageCell`, shared by the Collection and Accessories lists and tiles): `null` → "No value set", `0` → "Valued at $0";
- a policy card's scheduled table (`PolicyCard`): the same two texts;
- the record's coverage (`coverageStatus`): the label is unchanged, and the detail is "Add an estimated value to check coverage." for `null`, "Valued at $0, so there's nothing to check coverage against." for `0`.

The backend is unchanged: `record_warning` gives no warning for a value that is unset or not above zero, and `get_value_summary` lists neither in `uninsured` and adds `0` for both. The browse summaries return the column as it is stored, `null` or `0`. The forms keep the two apart already (`parseDollars`: blank is `null`, "0" is `0`), and so does the spreadsheet (a blank cell is no value).

**Rationale**: The owner's choice (D2 B). A collector can record an accessory whose value is part of its firearm's as $0 and see it leave the list.

**Alternatives considered**: counting $0 with the unset ones (D2 A, rejected by the owner: the notice could never clear for such an accessory).

## §4 The list's own section

**Decision**: The list moves from under "Not covered" to a `section.hd-insurance-section` of its own, after "Not covered", labelled by its heading "No estimated value" with the count in the heading's count slot (`hd-section-title__count`), as "Policies" has. `RecordLinkList` shows the records without a title of its own, with its existing note "Coverage can't be checked until a value is set." "Not covered" is shown only when there are uninsured records, and holds only "Uninsured".

**Rationale**: The owner's choice (D3 B). A record with no value may be scheduled on a policy or under the blanket, so "Not covered" was wrong for some of them.

## §5 The seed

**Decision**: `seed_mounts` (in `src-tauri/examples/support/main_collection.rs`) adds an active "Aero Precision Factory sling" valued at $0, mounted on the "Range carbine" (Aero Precision M4E1). The seed already has active records with no value (all of `seed_mounts`' records), so the line and the section show in the seeded "Main collection". Its only $0 records were disposed. The new record shows "Valued at $0" in the Accessories list and on its record. It adds nothing to the blanket total, so the blanket's headroom check is unchanged. It adds no column, table or spreadsheet column, so the import samples don't change (CLAUDE.md's seed rule). It isn't on the "Deer rifle", whose record the screenshot walk shows.

## §6 Attack surface

**Decision**: `docs/attack-surface.md` is unchanged. No command, capability, Cargo feature, file read or write, helper or dialog changes. The page shows values the web view already receives, in React text nodes.
