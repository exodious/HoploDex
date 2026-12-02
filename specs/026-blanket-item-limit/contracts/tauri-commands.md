# Contract: Tauri Commands (delta)

A delta against the 001, 006, 016 and 024 command contracts. No command is added, removed or renamed. Wire names keep "blanket" (research.md §4).

## `InsurancePolicy` and `InsurancePolicyInput`

Add, beside `blanketCoverageLimit`:

```ts
limitPerRecord: number | null;               // null = not recorded, or no unscheduled coverage
mountedAccessoriesShareLimit: boolean | null; // true = Together
coversUnattachedAccessories: boolean | null;
```

`create_insurance_policy` and `update_insurance_policy` refuse by `fieldErrors` under those names (data-model.md "Validation").

## `InsuranceWarning` (`list_firearms`, `list_accessories`)

Adds `"limit_not_recorded"`.

## `get_value_summary` → `blanket`

`BlanketSummary` keeps `policyId`, `policyName`, `limit`, `total`, `firearmCount`, `accessoryCount` and `underInsured`; the counts and `total` are of the records it covers, and `underInsured` is `countedTotal > limit`. It adds:

```ts
countedTotal: number;                  // each record or group capped at the limit per record
shortfall: number;                     // total - min(limit, countedTotal)
limitPerRecord: number | null;         // null = not recorded
mountedAccessoriesShareLimit: boolean;
coversUnattachedAccessories: boolean;
overLimitPerRecord: {
  record: RecordRef;                   // the group's firearm, or the record itself
  members: RecordRef[];                // those in it with a value above 0, `record` first if it has one
  value: number;
  short: number;
}[];                                   // largest shortfall first
```

`uninsured` also lists the accessories the coverage in force doesn't cover.
