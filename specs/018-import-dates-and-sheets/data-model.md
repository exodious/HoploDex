# Data Model: Import Dates and Sheets

No schema change and no migration. Dates are stored as today, `YYYY-MM-DD` text. What changes is what an import reads and reports.

## Date column

The columns whose cell is read as a date (spec FR-001):

| Table | Column | Then checked by |
|---|---|---|
| Firearms | `acquisition_date` | 001 FR-003 (not in the future) |
| Firearms | `disposition_date` | 001 FR-004 (not in the future, not before the acquisition) |
| Firearms | `registration_approved` | 005 FR-010 |
| Accessories | `acquisition_date` | 006 FR-024 (as the firearm's) |
| Accessories | `disposition_date` | 006 FR-024 (as the firearm's) |

A table a later feature adds to import (the policy table, #54) reads its date columns the same way.

## Written date reading

What a date column's text reads as (research.md §3 to §5):

| Outcome | When | Effect on the row |
|---|---|---|
| A date | one real reading with a year of 1000 or more | the column takes it, written `YYYY-MM-DD`; no report line |
| Ambiguous | two different real readings (day first and month first) | the row fails: "{column}: {text} could be {day-first} or {month-first}. Write it as {ISO} or {ISO}." |
| Short year | readings exist, all with a year below 1000, and no run of digits is longer than three | the row fails: "{column}: {text} has a {one, two or three}-digit year. Write the year in full, as in 2024-03-01.", counting the year's own digits |
| Not a date | no reading | the text goes to validation unchanged, which fails it with today's message |
| Blank | the cell is empty | no date, as today |

## Skipped sheet

A workbook sheet the import read and left out (spec FR-009, FR-011). Not stored; carried in the import result.

| Field | Meaning |
|---|---|
| `file` | The file's name, as the import's other messages name it |
| `sheet` | The sheet's name, as the workbook holds it |
| `message` | Why: "Its header has neither a firearm_type nor a kind column." or "Its header has both a firearm_type and a kind column." |

Kept in the result while the import's conflicts are resolved; counted in no tally.
