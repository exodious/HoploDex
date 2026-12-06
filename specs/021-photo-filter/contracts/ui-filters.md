# Contract: The List Pages' Filters (Photo Filter)

Both list pages, the collection page and the Accessories page, share one toolbar pattern. "Records" below is "firearms" on the collection page and "accessories" on the Accessories page.

## §1 Toolbar

In order: the search box, "Group by", **Filter**, **Reset all** (only while it would do something), then at the end the List/Tiles switch. The "Show disposed" checkbox is gone; its effect is the Filter menu's "Disposed records: Show".

## §2 The Filter button and menu

- The button reads "Filter" (quiet, as "Group by") then "None", "1 on" or "2 on" (in full ink). Its accessible name is "Filter, None", "Filter, 1 on" or "Filter, 2 on". A filter is on when it differs from its default.
- The menu holds two headed radio groups, separated by a rule:
  - **Disposed firearms** (or **Disposed accessories**): Hide (default), Show.
  - **Photos**: Any (default), With photos, Without photos.
    _Amended by [spec 023](../../023-value-and-audit-dates/spec.md): two more groups follow, **Value updated** and **Last verified**, each Any (default) or "Over <period> ago" (023 contracts/ui-review-dates.md §6)._
  _Amended by [spec 034](../../034-documents-filter/contracts/ui-filters.md): a **Documents** group follows Photos (Any, With documents, Without documents), and the Insurance page has the menu with that group alone._
- It opens with focus on the checked item of the first group; arrow keys move through both groups; Enter or Space chooses; choosing an item applies it at once and closes the menu; Escape closes without change. These are the shared `Menu`'s behaviors, as "Group by"'s.

## §3 Reset all

- A ghost button with the revert icon, reading "Reset all", right after the Filter button, shown while the search box holds text or a filter is on.
- Tooltip: "Clear the search and reset the filters".
- Choosing it empties the search box and puts both filters back to Hide and Any. The grouping and the List/Tiles view stay.
- The search box's clear button, Escape in the search box, and the results line's "Clear search" clear only the search, as today.

## §4 The heading

Collection page, while the search is non-empty or Photos isn't Any:

> **4** of 9 firearms · **$6,700** of $16,735 estimated replacement value · 1 disposed

The shown count and value are in full ink, the totals quiet. Otherwise, the heading reads as today: "**9** firearms · **$16,735** estimated replacement value · 1 disposed". With one shown firearm, "**1** of 9 firearms". "· N disposed" appears as today, only when the collection has disposed firearms.

Accessories page, under the same condition: "**2** of 7 accessories · 1 disposed"; otherwise as today.

## §5 Results line and empty list

- With a search, the results line is unchanged: "2 firearms match “colt”. Clear search" (or "No firearms match “colt”.").
- With no search and filters that nothing meets, the empty list reads "No firearms match the filters." (or "No accessories match the filters."), with a "Reset filters" link that puts both filters back to their defaults, and, as today, "Include N disposed firearms" while disposed records are hidden, which chooses Disposed: Show.
- With a search and nothing matching, the existing empty text stays; "Reset filters" is added under it while a filter is on.

## §6 Export dialog

"Current results" is offered whenever the collection page's search or filters narrow its list (as today, plus Photos not Any). Its description:

| Search | Photos | Description |
|---|---|---|
| none | with | Active firearms with photos. |
| none | without | Active firearms without photos. |
| “colt” | any | Firearms matching “colt”, not counting disposed ones. (as today) |
| “colt” | with | Firearms matching “colt” with photos, not counting disposed ones. |
| “colt” | without | Firearms matching “colt” without photos, not counting disposed ones. |

With Disposed: Show, ", not counting disposed ones" is left out and "Active firearms" reads "Firearms", as today.
