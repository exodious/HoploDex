# Contract: Spreadsheet Format (delta)

A delta against [the 016 contract](../../016-policy-import-export/contracts/spreadsheet-format.md)'s policy table.

## Columns

016's `blanket_coverage_limit` is renamed `unscheduled_coverage_limit`; no released version writes a policy table, so no released spreadsheet has the old name. A file that still uses it has an unknown column, which import ignores.

Three columns follow it:

| Column | Export | Import rule |
|---|---|---|
| `limit_per_firearm_or_accessory` | whole dollars; blank without unscheduled coverage, or when not recorded | **required** with an `unscheduled_coverage_limit`; 0 or more, not above that limit; must be blank without it |
| `mounted_accessories_share_limit` | `TRUE` (Together) or `FALSE` (Separate); blank without unscheduled coverage, or when not recorded | **required** with unscheduled coverage; must be blank without it |
| `covers_unattached_accessories` | `TRUE` or `FALSE`; blank without unscheduled coverage | **required** with unscheduled coverage; must be blank without it |

`TRUE`/`FALSE` are read in any letter case; anything else is a row error: `covers_unattached_accessories: "yes" is neither TRUE nor FALSE`.

A policy exported with its limit not recorded fails on import until the cell is filled (research.md §3). A "Replace existing" decision takes every field from the row, as before.

## Header notes (blank spreadsheet)

| Column | Note |
|---|---|
| `unscheduled_coverage_limit` | Optional. The unscheduled coverage limit. Leave blank for a policy that covers only what is scheduled under it. (then the dollars sentence) |
| `limit_per_firearm_or_accessory` | Required with unscheduled coverage; otherwise blank. The most the policy pays for each unscheduled firearm or accessory. (then the dollars sentence) |
| `mounted_accessories_share_limit` | Required with unscheduled coverage; otherwise blank. TRUE when a firearm and its mounted accessories share one limit; FALSE when each has its own. |
| `covers_unattached_accessories` | Required with unscheduled coverage; otherwise blank. TRUE when the policy covers accessories not mounted on a firearm; otherwise FALSE. |
