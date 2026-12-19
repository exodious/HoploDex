# Contract: Tauri commands changed by spec 043

Only `update_lock_settings` and the response of `collection_settings`-bearing commands change. No command is added or removed, so `commands_list.rs`, `main.rs` and the capability files stay as they are.

## `update_lock_settings`

Scope: the open database's session, as before (the page still names it, and the command is refused with `DATABASE_CLOSED` with nothing open). It acts on this computer's settings only.

**Input** (`LockSettingsInput`, camelCase):

| Field | Type | Rule |
|---|---|---|
| `idleMinutes` | integer | one of 1, 2, 5, 10, 15, 30 |
| `onScreenLock` | boolean | |

`idleEnabled` is removed (no idle lock can be off).

**Output**: `CollectionSettings`, as before.

**Errors**: `VALIDATION_ERROR` with `fieldErrors.idleMinutes = "Choose one of the listed times."`; nothing is stored. A settings file that can't be written is logged and not reported, as for every `MachineSettings` write (the page shows the value it read back).

**Effects**: writes `machine.json` (validated values only); restarts the idle time; writes nothing to the database, so makes no backup due (FR-010).

## `CollectionSettings.lock` (in the response of the settings commands)

Was `{ idleEnabled, idleMinutes, onScreenLock }` from the database. Now `{ idleMinutes, onScreenLock }` from this computer's settings. `backups`, `review` and `photos` are unchanged.

## Chooser notices

`ChooserNotice` gains `{ kind: "lockMoved" }`, delivered with the others by `get_chooser_state` and the notices event, and dismissed by the page.

## Sources amended

003 `contracts/tauri-commands.md` (the `update_lock_settings` and `collection_settings` entries) gets an `_Amended by spec 043_` note beside each.
