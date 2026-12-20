# Research: Locking Is a Setting of This Computer

## 1. Where the settings live

**Decision**: a `lock` object in `machine.json` (`{ "idleMinutes": 10, "onScreenLock": true }`), read and written through `MachineSettings` like `documentOpening` and `zoom`. Absent, unreadable, or holding a time that isn't one of the six reads as the defaults; `version` stays 1 (009 research.md §15). A second field, `lockNoticeShown`, records that the notice was queued.

**Why**: it is the file that already holds every per-computer choice, it needs no migration, tests already take its folder as a parameter, and a file written by this version still loads in the earlier one, which ignores the unknown fields. The defaults then live in one Rust place instead of SQL plus the hand-kept TypeScript mirror (`DEFAULT_SETTINGS`).

_As built: `DEFAULT_SETTINGS` still holds the two lock defaults, mirrored from `LockSettings::default`, because the guide shows them beside this computer's values (FR-012)._

**Rejected**: per database *and* per computer, keyed by database id (a list to manage for no case found); keeping the values in the database and changing only the defaults (leaves "Off travels with the file").

**Security**: the settings are no longer inside the encrypted file, so someone who can write the account's files could loosen them. That is a compromised machine, out of scope (the threat model of 2026-11-23, `docs/attack-surface.md` for `machine.json`), and the same account can already use a saved passphrase. The file holds no secret.

## 2. The idle clock and the lock settings

Today `OpenDatabase` carries `lock_settings`, read from the three columns by `OpenDatabase::new` and handed to `IdleClock::start` at every install. Every open path builds it through `lifecycle::prepare(machine, conn, path)`, which already holds the `MachineSettings`, so the field stays and `prepare` fills it from `machine.lock_settings()`; the three-column read goes. `install`, `reinstalled` and `IdleClock` are unchanged: the clock holds the settings only while a database is open, so `settings()` stays `None` with nothing open. `update_lock_settings` writes the file, sets the open database's copy and restarts the clock, with no `session.write`, so it no longer makes a backup due (FR-010).

The lock at sleep follows the idle switch today (003 FR-037); with no switch, `will_sleep` and `finish_on_wake` lock whenever a database is open.

`lock_due_since`'s `replaced` parameter, `honor_locks`'s, and the restore's `ended_locks` existed because a restore swapped in the backup's settings; the computer's settings don't change, so all three go.

The upgrade's screen-lock read (`screen_lock_closes`, with its "unreadable counts as on" branch) is a plain lookup of the computer's setting.

## 3. The migration

**Decision**: `0016_remove_lock_settings.sql`, three `ALTER TABLE collection_settings DROP COLUMN` statements.

**Why**: SQLite 3.35 added `DROP COLUMN`; it works when the column isn't indexed, keyed, in a trigger, in a view or named by another column's `CHECK`. The three columns' `CHECK`s are their own; the table's triggers (`collection_settings_marks_backup_due_after_*`) name no column. I ran the three statements against `collection_settings` as `0001`, `0006` and `0013` leave it, in a current SQLite, and they succeed; the step's upgrade test proves it on the bundled SQLCipher with every stored release. The README's rebuild would need the triggers made again for nothing. Its rules hold: pure SQL, depends only on the layout it starts from, drops nothing the open reads before a step runs (`collection_settings.backup_location` stays), leaves no row pointing at a missing record.

**A leftover**: `0001_initial.sql`'s comment on the old column stays in `sqlite_schema` text; harmless.

**`released.txt`**: lines are added before the release candidate that ships a step (`docs/development/data-layout.md`), as for `0012` to `0015`, so none is added here. The build refuses a tag whose commit lacks one.

**An older HoploDex** opening an upgraded database finds a step it doesn't know and refuses with `DATABASE_NEWER_VERSION` ("was last used by a newer version of HoploDex, which upgraded it. Update HoploDex to open it. The file has not been changed. A backup saved before that upgrade opens in this version…", 009 FR-018). The same holds for any build without the step. The upgrade makes the usual backup first (009 FR-008).

## 4. Notice

**Decision**: a new `ChooserNotice` kind, `lockMoved`, queued once at start on a computer whose settings file existed without `lockNoticeShown`; a new file is written with the flag already true, so a new installation sees nothing. It is kept in `notices` until shown, as the troubleshooting-log notice (013 FR-020) is, and the page maps it to its text like the others.

**Why**: the same mechanism, so no new path; "once for the computer" because the flag is in the computer's file.

## 5. The settings dialog

`LockingSection` moves beside `DocumentsSection`, above the "This computer" heading, and behaves like it: saved as chosen through the command, a toast on failure, the control at its old value until the save returns. The "Lock after a period without use" checkbox goes; the times drop 60, 120 and 240; "Also locks when the computer goes to sleep" becomes a statement. The Save payload no longer carries lock settings and the Save button's "changes" no longer count them. The guide and `settings.ts` read the lock from the same response member, `lock`, now `{ idleMinutes, onScreenLock }`; the cheaper shape (keep the member, fill it from the file) leaves the frontend's many fixtures needing only the one removed field.

## 6. The idle times, validation

The list is one constant in Rust (`1, 2, 5, 10, 15, 30`), mirrored by the select. `validate_lock_settings_input` refuses a time that isn't in it with the field message "Choose one of the listed times.". The old 1 to 240 range and `idle_minutes_in_range` go, since no stored value is read any more. No new limit is introduced: the list is the owner's.

## 7. Where tests change

The 14 integration tests that write the three columns directly (`UPDATE collection_settings SET idle_lock_minutes …`) used them only as a stand-in for "any settings change" or to set the minutes; they use `review` settings or this computer's file instead. `backup_due_tracking_test`'s example of a settings update uses another column. `human_seed` does not seed a lock, since it is no longer a database column; `release_fixture` stops writing them (the stored releases are never regenerated, and keep their columns until upgraded, which is what the upgrade test needs).
