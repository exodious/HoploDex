# Research: Ask for a Saved Passphrase Again After a Chosen Period

## §1 Where the date is stamped

**Decision**: in `MachineSettings::set_passphrase_saved` when it records `true`.

**Rationale**: every write of a passphrase to the keyring follows one typed into the native dialog and accepted (`save_for`, from a typed open, an upgrade, a passphrase change or a restore; and `save_passphrase`, "Remember" in Database settings), and both end in that one function. A restore always asks for the backup's passphrase (`check_backup_typed`). Opening a source to import or restore records can use a saved passphrase but saves nothing, so it cannot move the date.

**Alternatives**: stamping at each typed call site (more places, easy to miss); keeping the date in the keyring entry (a new thing in the keyring, not wanted).

`touch_recent` rebuilds a recent entry at every open, so it must carry the date as it carries `passphrase_saved`.

## §2 Where the values are kept

**Decision**: `machine.json`. The period is one for the computer, like the lock settings (043); the date sits beside the entry's `passphraseSaved`.

**Alternatives**: in the database (needs a migration, and a copy would carry another computer's date).

## §3 One check on every keyring read

**Decision**: `MachineSettings::saved_passphrase(database_id, now)` returns the keyring entry only while the period runs. The two reads, `open_database` with `Unlock::Saved` and `restore.rs`'s `open_chosen`, use it. `open_database_requested` also sends a run-out open straight to the native dialog, as it does for a re-located entry, so a card drawn earlier cannot report a failed saved passphrase.

It is judged by database id, as the keyring entry is: a database listed at two paths counts from the later of their dates.

## §4 Turning the option off and on

**Decision**: dates exist only while the option is on. Turning it off drops them; turning it on records when. A database's start is its latest date, else when the option was turned on. So turning it on never asks at once, and a date stamped by a clock that was wrong at turn-on is replaced by the next typing.

**Alternatives**: keeping dates while off (turning it on would ask at once for anything typed long ago).

## §5 The clock

**Decision**: a start more than one day ahead of the clock counts as run out; otherwise run out means `now - start >= days × 24 h`. Detecting a smaller backward step would need a second stored time and still miss changes made while HoploDex is closed.

## §6 A change applies to a period already run out

**Decision**: the current period decides, with nothing remembered about having run out. A longer period or Never therefore lets a run-out saved passphrase open its database again. This is what "a change applies at once" means; the spec states the consequence.

**Alternative**: remembering that a database had run out until it is typed. Not chosen: it would make a change not apply at once.

## §7 Earlier versions

An earlier version ignores the new fields and drops them when it next writes the file, so after updating again the option reads as Never. `machine.json`'s `version` stays 1, and the recent list is kept.
