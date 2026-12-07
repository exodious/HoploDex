# Contract: Tauri Commands

One new command, scoped to the session as `confirm_value`, `mark_verified` and `restore_verified` are (023 contracts/tauri-commands.md). Nothing else changes: the audit calls `mark_verified` and `restore_verified` as they are, and `confirm_value` is unchanged.

## New: `restore_value_date`

Puts one record's value date back after **Still current** (spec FR-013, FR-015).

```ts
input: { record: { kind: "firearm" | "accessory"; id: number }; previous: string | null }
output: { valueUpdatedOn: string | null } // what is stored now
```

The command:

- checks `previous` as a form's date is checked: trimmed, blank is none, `YYYY-MM-DD`, not in the future (`checked_review_day`);
- refuses a day when the record has no estimated value, since a record with no amount has no value date (023 data-model.md);
- sets `value_updated_on` to it, and changes nothing else of the record, in one statement.

It does not check the record's status: a record disposed since can still have its date put back.

| Code | When |
|---|---|
| `NOT_FOUND` | no such record in the open database |
| `VALIDATION_ERROR` | a day refused (`fieldErrors.valueUpdatedOn`), or a day sent for a record with no estimated value |

Registered in `commands_list.rs`, `main.rs`'s handler and the ACL (`acl_manifest_test.rs` checks all three). It takes one record, so it needs no count limit.

## Unchanged, used as they are

- `mark_verified`: the audit marks one record per press; the page's Mark verified is the same call. Its `changes` carries the record and those marked with it.
- `restore_verified`: the audit's Undo and the page's Last verified revert send back the `changes` it returned.
- `confirm_value`: Still current. The page already holds the date it replaces (`valueUpdatedOn`), which is the revert's `previous`.
