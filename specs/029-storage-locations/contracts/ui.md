# Contract: UI

Mockups shown to the owner are not committed; this is what they settled.

## Top bar and Storage locations page

A "Locations" tab between Accessories and Insurance, with the number of locations. The page is headed "Storage locations", with "Add storage location" as its primary action. One table: name (notes under it), what is kept there, value, unscheduled coverage (the covering policy's name, linking to its page, or a "No unscheduled coverage" warning badge; a "Locations not recorded" badge beside the name when that policy has no choice), and per row "Add firearms and accessories…", Edit and Delete. A "No storage location" row, without actions, appears when active records have none. Empty state: what storage locations are for, with the same primary action.

## Dialogs

- **Add / Edit storage location**: Name (required), Notes.
- **Delete**: says what is kept there; with records, a choice of "Move to another location" (a `LocationSelect` without the deleted one) or "Leave with no location". When it is the only location of a policy, the dialog names the policy, offers no delete, and says to edit the policy first.
- **Add to {location}**: a search field, "Select all shown", and a checklist of active records, those with no storage location first and then the rest. Records already there, and mounted ones ("Mounted on …"), are disabled with that as their hint. At most 200 rows are drawn, with a line saying to search to see the rest. The primary button counts what will move and is disabled at none.
- **Move to location** (selection bar, "Move to location…"): `LocationSelect`, how many will move, and how many mounted or disposed records are left out. The bar then shows the result with Undo, as for Mark verified.

## Records and lists

- Firearm and accessory forms: a "Storage location" `LocationSelect`. While "Mounted on" is set it is disabled, shows the host's location, and its hint names the host.
- Record pages: "Storage location", or "No storage location".
- Both list pages: "Storage location" in Group by; a "Storage location" radio group in Filter ("Any", each location, "No storage location"), counted by the filter button, cleared by Reset all, and part of "N of M". The menu scrolls when long. A filtered location that is deleted goes back to "Any".

## Insurance

- **Policy form**, under unscheduled coverage: "Where it applies" choice cards, "Every location" ("Records with no storage location too.") and "Only chosen locations" ("Only what is kept there."), required with nothing preselected. With the second, "Locations": a `MultiSelect`, one line closed (the chosen names, or "N locations" when they don't fit), checkmarked rows open, ending in "New storage location…".
- **Policy card**: "Applies at: every location" or the names. Not recorded: "Where this policy's unscheduled coverage applies isn't recorded, so coverage can't be confirmed. Edit the policy to choose.", with no "to spare".
- **Overview**: its own "Locations not recorded" segment.
- **Coverage status and dialog** speak of the policy covering the record's location. Uninsured reasons: "No unscheduled coverage is in force, …" (as today); "It has no storage location, and the unscheduled coverage in force applies only at chosen locations."; "No unscheduled coverage in force applies at {location}."
- **"Locations not recorded"** status: "{policy} doesn't say where its unscheduled coverage applies, so coverage can't be confirmed. Edit the policy to choose."
