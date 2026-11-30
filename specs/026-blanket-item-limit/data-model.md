# Data Model: Unscheduled Coverage Limits

## `insurance_policies` (new step `0006_unscheduled_limits`)

| Column | Type | Meaning |
|---|---|---|
| `limit_per_record` | INTEGER, nullable, `>= 0` | The limit per firearm or accessory. NULL = not recorded (only a policy from before this step), or no unscheduled coverage. |
| `mounted_accessories_share_limit` | INTEGER, nullable, 0 or 1 | 1 = Together, 0 = Separate. NULL as the limit is. |
| `covers_unattached_accessories` | INTEGER, nullable, 0 or 1 | NULL only without unscheduled coverage. |

The step adds the three columns and sets `covers_unattached_accessories = 0` where `blanket_coverage_limit IS NOT NULL`. Nothing else changes (FR-017).

## Validation (`models::insurance_policy`, the only write path)

| Input | Rule (field error) |
|---|---|
| no `blanketCoverageLimit` | each of the three new inputs must be absent |
| `limitPerRecord` | required; whole dollars, 0 or more, within the amount cap; not above `blanketCoverageLimit` |
| `coversUnattachedAccessories` | required |
| `mountedAccessoriesShareLimit` | required |

## Derived, never stored

For the unscheduled policy in force (`BlanketInForce` in code):

- **covered**: active records with no schedule, less unattached accessories when the policy doesn't cover them. An accessory is attached when its mount chain holds a firearm.
- **units**: Separate = each covered record. Together = a covered firearm with the covered accessories whose nearest firearm in the chain is it; every other covered accessory alone.
- **cap**: `limit_per_record`; none while it is not recorded.
- **total** = Σ value over covered; **counted** = Σ min(unit value, cap); **shortfall** = total − min(limit, counted).
- **over units**: unit value > cap; each has `short` = value − cap.

## Warning of a record with a value above 0

| Case, first match wins | Warning |
|---|---|
| scheduled | as today |
| no unscheduled coverage in force, or an excluded accessory | `uninsured` |
| in an over unit, or counted > limit | `under_insured` |
| limit per record not recorded | `limit_not_recorded` |
| otherwise | `none` |
