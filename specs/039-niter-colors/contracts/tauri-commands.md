# Tauri command contract changes: Niter Colors

One change, to two outputs. No command is added, and no input or error changes.

## Changed: `list_firearms`, `list_accessories`

Each summary gains:

```ts
verificationDue: boolean; // its verification date is none or before the verification cutoff (039 FR-006)
```

It is computed with the cutoff of the `lastVerified: "over"` filter (023 FR-014), for every record, whether or not it has a value. `valueOverdue` is unchanged.

_Amends [spec 023](../../023-value-and-audit-dates/contracts/tauri-commands.md), whose "Changed" section listed `verificationDue` before 2026-12-06 removed it._
