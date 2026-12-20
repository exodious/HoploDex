# Data Model: Value and Verification Dates

The decisions behind the layout are in research.md §1, and the rules in spec.md.

## Firearm and Accessory (extended)

| Column | Type | Rule |
|---|---|---|
| `value_updated_on` | `TEXT`, `YYYY-MM-DD` or NULL | The day the estimated value was last set, changed or confirmed (spec FR-001 to FR-004). NULL means "not recorded": a record from before the upgrade, or one with no value. `CHECK (value_updated_on IS NULL OR (length(value_updated_on) = 10 AND value_updated_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'))` and `CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL)`. |
| `verified_on` | `TEXT`, `YYYY-MM-DD` or NULL | The day the item was last physically verified (spec FR-005 to FR-009). NULL means never verified. The same shape `CHECK`. |

**How the value date changes** (research.md §2), when `today` is the local day:

| Save | Amount | Date sent | Stored value date |
|---|---|---|---|
| create | none | none | none |
| create | none | a date | refused: "Value updated needs an estimated value." |
| create | set | none | today |
| create | set | a date | that date |
| update | cleared | any | none (a date sent is refused) |
| update | unchanged | none | the stored date |
| update | changed | none | today |
| update | set or unchanged | a date | that date |
| `confirm_value` | set, record active | — | today |

The verification date is what the save sends (blank: none), or today from `mark_verified`, or the previous date from `restore_verified`. Neither date is changed by disposing of a record, restoring it, editing its mounts, photos, documents or coverage, or moving its policy.

## Collection settings (extended)

| Column | Type | Rule |
|---|---|---|
| `value_review_months` | `INTEGER NOT NULL DEFAULT 12` | `CHECK (value_review_months IN (3, 6, 12, 24, 36, 60))`. "A value is out of date after" (spec FR-013). |
| `verification_review_months` | `INTEGER NOT NULL DEFAULT 12` | The same `CHECK`. "An item is due for a check after". |

These are collection data. Changing them is a change to the collection, as the lock settings are (003 FR-025).

_Amended by [spec 043](../043-lock-per-computer/spec.md): the lock settings are now this computer's; the periods are still the database's._

_Amended 2026-12-14 (#423): the labels are now "Value out of date after" and "Check due after"._

## Derived values (never stored)

- **Value cutoff and verification cutoff:** each is `today` less its period in months. chrono clamps Feb 29 to Feb 28 (research.md §5).
- **Value overdue:** the record has an estimated value, and its value date is NULL or before the value cutoff.
- **Verification due:** its verification date is NULL or before the verification cutoff.
- **The selection** (per list page): the keys of the ticked records. It lives in the page's state only (research.md §7).

_Amended 2026-12-02 (#197): `jiff` does the clamping now, with the same result (research.md §5)._

## Upgrade step

`0006_review_dates.sql` (research.md §1 on the number) adds the four columns with `ALTER TABLE … ADD COLUMN`. It writes no row. Because research.md §4's measurement needed it, it also recreates the full-text update triggers on `firearms` and `accessories` with a column list: the columns their bodies read.

`tests/release_upgrade_test.rs`'s `declared_change` for the step:

- gives every `firearms` and `accessories` row `value_updated_on` and `verified_on` NULL;
- gives the `collection_settings` row both periods at 12;
- changes nothing else.
