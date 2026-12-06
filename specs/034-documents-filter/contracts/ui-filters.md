# Contract: Documents Filter UI

"Records" is firearms on the collection page, accessories on the Accessories page, policies on the Insurance page.

## §1 The Filter menu (collection and Accessories)

A **Documents** group follows **Photos**, separated by a rule as the groups are: Any (default), With documents, Without documents. Everything in 021 contracts/ui-filters.md §2 holds: the button's "None" / "N on" and accessible name count it, arrow keys cross groups, choosing applies at once and closes the menu.

## §2 Reset all, heading, empty list, Export

Exactly 021 contracts/ui-filters.md §3 to §6 with "the filters" including Documents:

- Reset all shows while a search or any filter is on and puts Documents back to Any with the rest.
- The heading's "N of M …" (and the collection's shown value) shows while Documents is not Any.
- "No firearms match the filters." (or accessories) with "Reset filters" when nothing meets the filters and there is no search.
- Export's "Current results" is offered, and its description gains the words after the photos words:

| Search | Photos | Documents | Description |
|---|---|---|---|
| none | any | with | Active firearms with documents. |
| none | any | without | Active firearms without documents. |
| none | with | without | Active firearms with photos without documents. |
| “colt” | any | with | Firearms matching “colt” with documents, not counting disposed ones. |

(Two choices read one after the other, "with photos without documents", as photos and the date words already do.)

## §3 The Insurance page

Below the "Policies" heading, in the toolbar: the search box, then the **Filter** button, then **Reset all** while something is on. The toolbar shows while there are policies, as the search does.

- **Filter** reads "Filter" then "None" or "1 on"; accessible name "Filter, None" / "Filter, 1 on". Its menu holds one headed radio group, **Documents**: Any, With documents, Without documents. Same button, menu and keyboard behavior as §1.
- **Reset all** (ghost button, revert icon, tooltip "Clear the search and reset the filter") shows while the search box holds text or Documents is not Any, and clears both.
- The "Policies" heading's count reads "3 of 7" while the search or the filter narrows the cards; otherwise "7".
- With a search, the results line is as today ("2 policies match “heritage”. Clear search"). With the filter and nothing matching, no search: an empty block, "No policies match the filter." with a "Reset filters" link that puts Documents back to Any. With a search and nothing matching: today's text, with "Reset filters" under it while the filter is on.
- The coverage overview, "Not covered" and "No estimated value" never change with either.
