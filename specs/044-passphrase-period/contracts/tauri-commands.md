# Command Contracts: Ask for a Saved Passphrase Again After a Chosen Period

## `update_passphrase_period` (new, session scoped)

Saves this computer's period. Nothing is written to the database, no passphrase is asked, and no backup becomes due.

- **Input**: `{ "days": 1 | 3 | 7 | 14 | 30 | null }`; `null` is Never.
- **Returns**: `DatabaseStatus`.
- **Errors**: `VALIDATION_ERROR` with `fieldErrors.days` for any other value, with nothing saved; `DATABASE_CLOSED` for a session that is not the open one, with nothing saved.

## `PassphraseTerm` (new)

```ts
{ days: 1 | 3 | 7 | 14 | 30; until: string /* UTC ISO-8601 */; runOut: boolean }
```

`null` when the period is Never or no passphrase is saved for the database.

## Changed responses

- `DatabaseStatus` gains `passphrasePeriodDays: number | null` and `passphraseTerm: PassphraseTerm | null`.
- `RecentDatabase` (in `get_chooser_state`) gains `passphraseTerm: PassphraseTerm | null`.

`runOut` is for display, and the page also treats a term whose `until` has passed as run out. Rust decides again at every open.

## Changed behavior

- `open_database` with `useSaved` for a database whose period has run out shows the native passphrase dialog, as for a re-located entry. The dialog's message begins "This computer asks for a saved passphrase again after {period}."
- While a period is chosen, the remember warning in the native dialog (at open with "Remember" and in Database settings) uses the spec's sentence about locking.
- Opening a source to import or restore records does not try a saved passphrase that has run out; the native dialog asks, and its message begins with the same sentence.
