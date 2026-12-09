# Contract: UI

`{policy}` is a policy's name, `{P}` its limit per record, `{L}` its unscheduled coverage limit. Nothing shown says "blanket" (FR-019); a policy's own name may.

## Policy form, section "Unscheduled coverage"

After "Policy", before "Term".

| Control | Text |
|---|---|
| Checkbox | **This policy has unscheduled coverage** — "Covers firearms and accessories that aren't scheduled. Leave off for a policy that covers only what is scheduled on it." |
| Money, required, quarter width | **Unscheduled coverage limit** — "Shared by every firearm and accessory not scheduled individually, while the policy is in force." |
| Money, required, quarter width | **Limit per firearm or accessory** — "The most this policy pays for each unscheduled firearm or accessory." |
| Choice cards, required | **How a firearm and its mounted accessories count** — Separate: "Each has its own limit." / Together: "They share one limit." |
| Choice cards, required | **Accessories not mounted on a firearm** — Covered: "The policy covers them too." / Not covered: "Covered only while mounted." |

All but the checkbox are shown only while it is ticked; nothing appears while typing.

Errors: "Enter the unscheduled coverage limit." · "Enter the limit per firearm or accessory." · "This can't be more than the unscheduled coverage limit ({L})." · "Choose how a firearm and its mounted accessories count." · "Choose whether accessories not mounted on a firearm are covered."

## Policy card

Heading "Unscheduled coverage". The meter and figures show the counted total against {L} ("Over by $X" or "$X to spare"). Under them:

- when the counted total is below the covered total: "The records it covers are worth {total}; only {counted} counts, because of the limit per firearm or accessory."
- "Covers every firearm and accessory not scheduled individually, paying at most {P} for each. A firearm and its mounted accessories count separately." (or "count together.").
- when not covering them: "Accessories not mounted on a firearm aren't covered."
- the disclosure, when records are over: title "Over the {P} limit: 2 firearms and 1 accessory" in a warning badge, summary "$2,100 short"; open: a table "Firearm or accessory · Value · Short by". A group row adds "with 1 accessory" / "with 2 accessories" after the firearm's name.
- limit not recorded: a warning, "The limit per firearm or accessory isn't recorded, so coverage can't be confirmed. Edit the policy to enter it.", and no "to spare".

Not in force: "Unscheduled coverage limit {L} — not in force, so it covers nothing." and the not-recorded warning when it applies.

## Record coverage (record page, coverage dialog)

| State | Label | Detail |
|---|---|---|
| over, alone | Under-insured | "{policy} pays at most {P} for each firearm or accessory, so this one is $X short. Schedule it to cover the rest." |
| over, in a group | Under-insured | "{policy} pays at most {P} for a firearm and its mounted accessories together. Together these are worth $V, $X short." |
| counted > limit | Under-insured | "The firearms and accessories under {policy} count for more than its unscheduled coverage limit." (after the sentence above when both) |
| excluded accessory | Uninsured | "{policy} doesn't cover accessories that aren't mounted on a firearm, and this one isn't scheduled on a policy." |
| not recorded | Limit not recorded | "{policy}'s limit per firearm or accessory isn't recorded, so coverage can't be confirmed. Edit the policy to enter it." |
| none in force | Uninsured | "No unscheduled coverage is in force, and it isn't scheduled on a policy." |
| no value, under unscheduled coverage | Unscheduled coverage | as today |
| no value, excluded accessory | Not insured | as today |

In the coverage dialog's "Not scheduled" note, under Together, a record with no group figure whose own value is $X over {P} adds "That leaves at least $X of this firearm uncovered." ("accessory" for an accessory).

The record page's line under the covering policy reads "Unscheduled coverage" (was "Blanket, not scheduled"); an excluded accessory names no covering policy.

## Insurance page

The overview gains a "Limit not recorded" segment, shown like the others only when it has a value. "Not covered" adds "{policy} doesn't cover accessories that aren't mounted on a firearm." when it applies.

## Collection page banner

Records with `limit_not_recorded` are counted apart: "{n} firearms have coverage that can't be confirmed", beside "{n} firearms are uninsured or under-insured".

_Amended by [spec 039](../../039-niter-colors/spec.md): the banner is now the coverage summary; coverage that can't be confirmed is its fourth segment, "Can’t be confirmed", with accessories counted too (039 FR-003, FR-010)._
