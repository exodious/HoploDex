# Data Model: Locking Is a Setting of This Computer

## This computer (`machine.json`)

| Field | Type | Default | Rule |
|---|---|---|---|
| `lock.idleMinutes` | integer | 10 | one of 1, 2, 5, 10, 15, 30; anything else, or an unreadable `lock`, reads as the default |
| `lock.onScreenLock` | boolean | true | kept even where the operating system doesn't report screen locks; then not shown as on and not acted on |
| `lockNoticeShown` | boolean | false when absent | true once the notice is queued; a new file is written with it true |

`notices` gains the kind `{ "kind": "lockMoved" }` (no fields).

A file without these reads as the defaults and is not rewritten until a setting is chosen (the troubleshooting log's rule, #232). `version` stays 1.

## The database

`collection_settings` (one row) loses `idle_lock_enabled`, `idle_lock_minutes` and `lock_on_screen_lock` in `0016_remove_lock_settings`. It keeps `id`, `backups_enabled`, `backup_keep_count`, `backup_location`, `value_review_months`, `verification_review_months`, `photo_size` and `photo_details`, with their values. Its three backup-due triggers stay.

## In memory

- `LockSettings { idle_minutes, on_screen_lock }`: `idle_enabled` goes; `IdleClock` holds one while a database is open.
- `OpenDatabase.lock_settings` stays, filled from this computer's settings by `lifecycle::prepare`; the read from the database goes.
- `CollectionSettings.lock` is filled from this computer's settings on each read, so the page's types keep the member.

## Amended earlier text

003 `data-model.md` ("Inside the database": the three lock columns), its Key Entities and FR-013, FR-034, FR-036, FR-037, FR-038 get italic notes (T020).
