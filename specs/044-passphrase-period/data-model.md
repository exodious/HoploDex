# Data Model: Ask for a Saved Passphrase Again After a Chosen Period

No database change. All of it is in this computer's settings file, `machine.json`.

## `passphrasePeriod` (new, optional)

```json
"passphrasePeriod": { "days": 7, "since": "2026-12-23T15:04:05Z" }
```

| Field | Meaning | Valid |
|---|---|---|
| `days` | the period | 1, 3, 7, 14 or 30 |
| `since` | when the option was last turned on from Never | UTC ISO-8601 |

Absent means Never. A value that cannot be read, or a `days` that is not a choice, reads as absent, and the rest of the file is kept (as `lock` does, 009 research.md §15).

## `recentDatabases[].passphraseSavedAt` (new, optional)

When this computer last saved this entry's passphrase in the keyring, while the option was on. Absent otherwise. A value that cannot be read reads as absent; it never costs the recent list.

## Rules

| Event | `passphrasePeriod` | `passphraseSavedAt` |
|---|---|---|
| Choose a period, from Never | `days`, `since` = now | all cleared |
| Choose another period | `days` changes, `since` stays | unchanged |
| Choose Never | removed | all cleared |
| The keyring saves a typed passphrase | unchanged | that entry = now, if a period is set, and the same database id's other entries cleared |
| The passphrase is forgotten, or saving fails | unchanged | cleared |
| The database opens (recent list rebuilt) | unchanged | carried over |
| Entry re-located | unchanged | carried over |
| Entry removed from the list | unchanged | gone with it |

**Start** of a database id: the latest `passphraseSavedAt` among its entries, else `since`.

**Run out**: `now - start >= days × 24 h`, or `start > now + 24 h`.

**Shown until**: `start + days × 24 h`. The page shows a term as run out once that time has passed, whatever `runOut` said when it was fetched.

## Core additions

No existing public signature changes.

| Item | Use |
|---|---|
| `PASSPHRASE_PERIOD_DAYS = [1, 3, 7, 14, 30]` | the choices, checked on write and on read |
| `MachineSettings::passphrase_period_days() -> Option<u32>` | `None` is Never |
| `MachineSettings::set_passphrase_period(days: Option<u32>)` | the "Choose" rows above |
| `MachineSettings::passphrase_term(database_id, now) -> Option<PassphraseTerm>` | `None` when Never |
| `MachineSettings::saved_passphrase(database_id, now) -> Option<Passphrase>` | the one gated keyring read |
| `commands::databases::ops::update_passphrase_period(session, id, machine, days) -> DatabaseStatus` | the command's body |
