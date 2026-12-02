# Research: Unscheduled Coverage Limits

Decisions made for the plan; the product decisions are the spec's Clarifications.

## 1. Where coverage is worked out

All of it stays in `services::insurance_status::load_context_as_of`, which every listing, the value summary, the policy list and the deletion impact already load once per call. It builds the unscheduled coverage in force: which records it covers, their groups, the counted total and the amount missing. `record_warning` then looks a record up, so lists and the summary can't disagree. Nothing is stored per record (001 FR-036).

Mounts come from `services::mounts::MountGraph::load` (one scan), loaded only when the coverage needs them: unattached accessories not covered, or **Together**. `chain` is bounded by `MAX_MOUNT_DEPTH`, so finding each accessory's nearest firearm costs at most 16 steps and needs no cache. At 10,000 firearms and 10,000 accessories this adds one scan to a call that already reads both tables (SC-003).

## 2. "Not recorded" is NULL

The limit per record is stored as a nullable integer. NULL means the user was never asked (a policy from before the upgrade); any number, 0 included, is what the user entered. The two must differ: reading NULL as "no limit" would be the false impression FR-018 forbids, and filling 0 in at the upgrade would call every record under-insured on no evidence. Only the upgrade step can produce NULL: every write path goes through `validate_insurance_policy_input`, which requires a value with unscheduled coverage. A database `CHECK` can't require it, since upgraded rows lack it.

A record under such a policy gets its own warning, `limit_not_recorded`, rather than `none` (which every screen shows as "Covered") or `under_insured` (which would be an unfounded claim).

## 3. Export of an unrecorded limit

The cell is blank, and import requires the value, so that row fails until it is filled. Writing a marker instead, or letting import accept a blank, would let a policy in without the limit, which the requirement forbids. The error says what to enter.

## 4. Names

Code identifiers, IPC field names and the database column `blanket_coverage_limit` keep "blanket" (FR-019 is about what the application shows, and the column is in a released step). The spreadsheet's columns are what users read, so all four say what the UI says; renaming the existing one costs nothing while no release writes a policy table.

## 5. Attack surface

Unchanged. No new command, capability, dependency or file path. The policy table gains three columns read by the import helper under the same limits and validated by the same rules.
