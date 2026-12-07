# Contract: Commands for Value and Verification Dates

Wire names are camelCase, as every command's are (001 contracts/tauri-commands.md). Every command here is scoped to the open session's database (`ScopedSession`) and writes through `session.write`, so a write is a change to the collection (spec FR-018). Errors are `CommandError` codes only.

## Changed: record inputs and outputs

`create_firearm`, `update_firearm`, `create_accessory` and `update_accessory` take two more optional fields in their input:

```ts
valueUpdatedOn?: string | null; // "YYYY-MM-DD"; see data-model.md for what is stored
verifiedOn?: string | null;     // "YYYY-MM-DD"; null or absent = never verified
```

Field errors (`VALIDATION_ERROR` with `fieldErrors`):

- `valueUpdatedOn`:
  - "Value updated can't be in the future."
  - "Value updated must be a date in YYYY-MM-DD format."
  - "Value updated needs an estimated value."
- `verifiedOn`:
  - "Last verified can't be in the future."
  - "Last verified must be a date in YYYY-MM-DD format."

`get_firearm`, `get_accessory` and the records the saves return carry `valueUpdatedOn: string | null` and `verifiedOn: string | null`.

## Changed: `list_firearms`, `list_accessories`

Each summary gains:

```ts
valueUpdatedOn: string | null;
verifiedOn: string | null;
valueOverdue: boolean;     // has a value, and its value date is none or before the value cutoff
verificationDue: boolean;  // its verification date is none or before the verification cutoff
```

The output gains `reviewPeriods: { valueMonths: number; verificationMonths: number }`.

_Amended 2026-12-06: summaries have no `verificationDue`, and only `list_firearms` returns `reviewPeriods`; nothing read the others (#314)._

After rebasing onto 021 and 022 (research.md §6), the input gains:

```ts
valueUpdated?: "any" | "over"; // default "any"
lastVerified?: "any" | "over"; // default "any"
```

022's `sort.by` gains `"value_updated_on"` and `"verified_on"`. Their usual direction is `"asc"` (oldest first); the page chooses it, as it chooses 022's.

## New: `confirm_value`

_Amended by [spec 036](../../036-audit-mode/contracts/tauri-commands.md): `restore_value_date` puts the day back._

```ts
input: { record: { kind: "firearm" | "accessory"; id: number } }
output: { valueUpdatedOn: string } // today
```

| Code | When |
|---|---|
| `NOT_FOUND` | no such record in the open database |
| `VALIDATION_ERROR` | the record is disposed, or has no estimated value |

## New: `mark_verified`

```ts
input: { records: { kind: "firearm" | "accessory"; id: number }[] } // 1 to 50,000 entries
output: {
  verifiedOn: string;      // today
  changes: { record: { kind; id }; previous: string | null }[]; // every record marked, mounted ones included
  markedCount: number;     // the active records chosen (after removing repeats)
  mountedCount: number;    // records marked because they are mounted below one chosen
  disposedLeftOut: number; // chosen records left out because they are disposed
}
```

The command:

- drops repeated entries;
- leaves disposed records out;
- adds every active record mounted below each chosen one, at any depth (the mount graph);
- sets `verified_on` to today for all of them in one transaction.

| Code | When |
|---|---|
| `VALIDATION_ERROR` | no entries, more than 50,000, or no active record among them |
| `NOT_FOUND` | an id isn't in the open database; nothing is changed |

## New: `restore_verified`

```ts
input: { changes: { record: { kind; id }; previous: string | null }[] } // 1 to 50,000 entries
output: { restoredCount: number }
```

Sets each record's `verified_on` back to `previous`, in one transaction. Each `previous` is checked as a form date: `YYYY-MM-DD`, not in the future.

| Code | When |
|---|---|
| `VALIDATION_ERROR` | no entries, more than 50,000, or a date refused |
| `NOT_FOUND` | an id isn't in the open database; nothing is changed |

## New: `update_review_settings`

```ts
input: { valueMonths: 3 | 6 | 12 | 24 | 36 | 60; verificationMonths: 3 | 6 | 12 | 24 | 36 | 60 }
output: CollectionSettings // as get_database_status's settings, with review filled in
```

`CollectionSettings` (003 contracts/tauri-commands.md) gains `review: { valueMonths: number; verificationMonths: number }`.

| Code | When |
|---|---|
| `VALIDATION_ERROR` | a value outside the six allowed |
