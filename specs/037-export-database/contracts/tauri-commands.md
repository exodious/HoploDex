# Tauri Commands: Export Records to a New HoploDex Database

Both are scoped to the session (008 contracts/tauri-commands.md): a request names its session, and a late one changes nothing. Neither is in `UNSCOPED_COMMANDS`.

## `choose_export_database_folder`

- **Input**: none (the session).
- **Output**: `{ token, path } | null` (null when the user cancels). The OS's chooser is opened from Rust (`Pick::DatabaseFolder`); the answer is held as `PickKind::DatabaseFolder` under the session.

## `export_to_new_database`

- **Input**: `{ input: ExportDatabaseInput }` ([data-model.md](../data-model.md)).
- **Output**: `ExportDatabaseResult`.
- **Does**: takes the pick; checks name and folder (`VALIDATION_ERROR` with `fieldErrors` `name` or `folder`, `DATABASE_EXISTS`, a Flatpak reach refusal on `folder`); works out the scope (`VALIDATION_ERROR` "There is nothing to export." when it holds no firearm, accessory or policy); checks the room (`DISK_FULL`); asks for the new passphrase in the native dialog (retries a passphrase the rules refuse; `PASSPHRASE_CANCELED` on cancel); makes the database and copies the scope as the operation `Export`; clears its open marker, lists it in the recent databases and closes it.
- **Events**: `export_database:progress` `{ processed, total }` while the copy runs.
- **Failures** leave no file and put the pick back; `OPERATION_STOPPED` when a lock, close, switch or sleep stops it.
- **Never**: writes the open database, switches or locks it, makes a backup of it, or returns or logs a passphrase.
