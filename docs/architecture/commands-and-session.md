# Commands and the session

_Part of the [architecture docs](../architecture.md)._

## `commands/`

The app's `commands/<area>.rs` holds each area's `#[tauri::command]` functions.
They are thin: they go through the `Session` state, then call the matching
function in the `pub mod ops` of the core's file of the same name.

Every command that reaches the open database takes `session: ScopedSession`
(below), and collection commands use its `read(...)` or `write(...)`, which
refuse with `DATABASE_CLOSED` when nothing is open and
`PENDING_CHANGES_UNRESOLVED` while a lock's pending changes wait. `write` also
checks the file's fingerprint first, so another computer's take-over closes the
session without writing. Session housekeeping uses
`write_housekeeping`/`inspect`.

`ops` functions take `&Connection` and hold the actual logic. Integration tests
and `examples/human_seed.rs` call `ops` directly, so they exercise the same code
paths as the app.

An import and a resolution of its conflicts save in transactions of
`IMPORT_BATCH_ROWS` rows (`commands/import_export.rs`, `Batch`, #96), inside the
one `write_open` that holds the session. Each row has its own savepoint in the
batch; a stop or a failure commits the rows before it, so a lock at sleep still
leaves whole rows (003 FR-037), and `details.importedCount` counts committed
records only (an error SQLite answers by rolling the transaction back loses the
batch in progress). The mounts, made after the rows, are batched the same way.
What a process that dies, or a failed commit, loses is the batch in progress.

`commands/list_sort.rs` (022) holds what `list_firearms` and
`list_accessories` take to sort by: a closed set of fields and a direction,
turned into each statement's `ORDER BY` and the column that carries the sorted
value back. Its SQL is fixed text chosen by the enum, never text from the input.

`commands/troubleshooting_log.rs` (013) gets and sets the log's state and shows
its file: no database and no argument the web view can point elsewhere, since the
file is `logging.rs`'s.

`commands/project_pages.rs` (#256) opens About's two links in the default
browser, through `Opener::open_url`: the web view names a page, never an
address, and each page is a fixed address built in.

`commands/databases.rs` (chooser, create, open, close, lock, settings, saved
passphrase) and `commands/backups.rs` (list, restore, passphrase change) are
feature 003's.

No command takes or returns a passphrase: `create_database`, `open_database`
(without `useSavedPassphrase`, with `takeOver`, which the saved passphrase
never confirms, or for a recent entry re-located since it last opened),
`save_passphrase`, `change_passphrase` and `check_backup` ask for it in the
native passphrase dialog (`services::passphrase_dialog`, in
[Models and services](models-and-services.md)) from `ops::*_typed`, which run on
a blocking thread (`spawn_blocking`), since the dialog waits for the user;
`restore_backup` takes the `checkId` that `check_backup` kept the passphrase
under, and `drop_backup_check` lets it go.

## `session/`

`session/` owns the open database (feature 003): `Session` holds at most one
`OpenDatabase`, a single `Connection` behind a `Mutex` with no pool,
deliberately. It holds the file's exclusive lock and SQLCipher's derived key,
never the passphrase.

It also holds `prompts` (`passphrase_dialog::Prompts`, the dialogs on the
screen, which `lifecycle::screen_locked`, `will_sleep` and `will_shut_down` take
down, and `Session::take` takes down those for the database it closes),
`backup_check` (one checked backup's passphrase, wiped when dropped, until the
restore's confirmation is answered; dropped as `prompts` are) and
`open_elsewhere` (the computer the last open, or an upgrade refused by
`upgrade.rs`, found a database marked open on, keyed by the path after
`Reach::check`, for the take-over dialog's words).

`lifecycle.rs` opens, closes (normal close with its automatic backup, lock,
immediate close on sleep/shutdown) and reacts to OS events; `operations.rs`
tracks the one long-running operation; `idle.rs` is the idle lock; `pending.rs`
stages the open form's unsaved input (the bulk edit's checked fields, values and
record ids too) and writes it as pending changes on a lock;
`fingerprint.rs` detects take-over; `upgrade.rs` (009) answers an older layout:
`open_database` fails with `UPGRADE_NEEDED` and leaves the keyed, unwritten
database in `Session`'s `awaiting_upgrade` slot (separate from `OpenDatabase`,
so no collection command reaches it; one slot, dropped by any open, create or
restore, a quit, sleep, wake, screen lock or shutdown, or this computer's idle
time without input, checked by the idle tick against the slot's own last input),
`upgrade_database` takes the backup before the upgrade, runs
`db::upgrade::upgrade` and installs the database, and `cancel_upgrade` drops the
slot or stops that backup. A sleep or wake stops a running upgrade: its backup
ends, and past the backup the upgrade finishes and the database stays closed.

`Session` also counts the "Lock now"s, screen locks, sleeps and idle locks that
have come (`lock_generation`, raised by `lock_database`, `screen_locked`,
`will_sleep` and `finish_on_wake` even with nothing open, and by `idle_tick`). An open, create or restore reads it
before it derives a key (an upgrade, as it takes the waiting database), and once
it has installed the database
`lifecycle::honor_locks` locks it if one came that this computer's lock settings
(043: `machine.json`, read by `lifecycle::prepare` into the `OpenDatabase`) say
would have locked it, so a lock that found nothing yet to lock isn't lost (code
scanning alerts 98, 99). A sleep always locks; the idle time and the screen lock
are the computer's, the same for every database.
An open or upgrade saves or refreshes the passphrase after that, whether or not
it locked, as on success, then runs `honor_locks` once more, so a lock that came
during the save gets the same answer. `honor_locks` closes only the database it
was given.

Once a saved passphrase's period has run out (044), `open_database_requested`
sends an open asking for it to the native dialog, and an import or restore
source asks there without trying it; each dialog says why
(`databases::ops::run_out_reason`). Nothing closes or locks a database that is
already open. `update_passphrase_period` (scoped) writes `machine.json` only.

A restore refreshes a saved passphrase before it reopens the restored database.
A restore over the open one, with a passphrase to refresh, first lets go of the
slot and its operation (`Session::step_away`): until `step_back`, a lock (the
idle tick included) ends the session for the page at once, as a close would
(`Session::leave`), and the restored database is not reopened. A quit or a
shutdown waits there for every such restore's `step_back`
(`Session::wait_stepped_back`), one that steps away during its close included,
closing another database open by then before it waits. That leave reaches only the
session the restore stepped away from, not a database opened meanwhile, and
clears the session's state only while that session is still current
(`Session::forget_open_if`, as `Session::take` does). A saved passphrase is kept
only if its recent entry still exists and
still says it is saved when the keyring answers (`save_for`). A restore marks
its operation as replacing (`OperationGuard::set_replacing`) once past its last
check, so a sleep from then on doesn't report it stopped
(`lifecycle::report_stopped`); the mark is cleared if the replacement fails.

`session/grants.rs` holds what the user handed the app outside the page, each
under the session it arrived in: the paths of files dropped onto the main window
(recorded from the main web view's `DragDrop` event by `drops::register`, kept
two minutes (a drop held for the photo question is renewed once by its answer, below); a drag that starts in the app is refused, `drops::refuse_app_drags`) and the files and
folders picked in a chooser Rust opened (`services::chooser::choose`), under tokens:
`choose_import_files`, `choose_export_folder` and `choose_backup_folder` for the
open session; `choose_database_folder` and `choose_database_file` with nothing
open (`SessionId::NONE`); `choose_upgrade_backup_folder` for the waiting
database's `awaitingId`. `add_photo_from_path` and `add_document_from_path`
take a drop once (`take_drop`); `import_collection`, `export_collection`,
`save_import_template` (a `choose_export_folder` pick, 015), `create_database`, `update_backup_settings` and `upgrade_database` take picks by
token (`take_pick`), and all but the upgrade put them back when the operation
fails (`put_back_pick`), except an import that fails or is stopped after saving
rows (`details.importedCount`), which uses them up; `open_database` and `locate_database` take a
`choose_database_file` pick by its path (`take_pick_at`). A database or backup
path the page names is looked up only when Rust already holds it, since a look
can contact a host named in the path: `open_database` takes one on the recent
list or picked, `locate_database` only a picked one, `list_backups`,
`check_backup` and `restore_backup` a database on the recent list
(`databases::ops::known_location`), and `check_backup` a backup in the
database's backup folder. A recent entry re-located by a version that took a
page-named path (`RecentEntry::may_be_page_named`) is shown unavailable without
a look until the user picks it again. `Grants` has a mutex
of its own, so a drop is recorded on the main thread without waiting for the
database's, and `forget_open` empties it.

Adding a photo holds the session twice, to check the record before the decode
and to store it after, never through it (`photos::ops::add_photo_in_session`):
a lock, sleep, shutdown or quit doesn't wait for a decode, and an add whose
session ended meanwhile is `DATABASE_CLOSED`.
The second hold stores it only if the record there still has the `uid` read at
the start, since a deleted record's id goes to the next one made.
Decodes run one at a time (`photos::ops::DECODING`), since their memory would
otherwise add up; a dropped photo takes it before its file is read, so waiting
adds don't each hold a file. The `add_photo` and `add_photo_from_path` commands
run on a blocking thread (`spawn_blocking`), so adds waiting for that lock or
decoding never hold the async threads that `lock_database` and
`quit_application` run on.
A database stores no photo until it has said how (040): the first hold reads
`photo_size` and `photo_details`, and while either is unset the add is
`PHOTO_STORAGE_UNDECIDED`, a dropped path before its drop is taken, so the page
can ask, save the answers (`update_photo_settings`) and add the same file again.
That refusal of a dropped path also holds every drop then fresh in the session
(`hold_drops`): a held drop outlives its two minutes, unusable once they pass,
until the save that completes both answers renews it for two more, once
(`renew_drops`).
What is stored of a picked file is made between the two holds
(`services::photo_files`).

Showing a photo (`get_photo_original`, `photos::ops::view_photo`) hands out
the stored bytes, except for a still PNG with a rotation tag, which WebKitGTK
ignores: it is decoded and written again turned (`models::photo::turned_png`),
on a blocking thread, under `DECODING` and without the session held, and
nothing is sent once its session is closing or gone. Nothing is stored or
cached.

Each open, unlock and restore gets a `SessionId` from a counter that only goes
up within a run (`Session::current_id()` reads it without the mutex; 0 is none;
a passphrase change keeps it), sent to the frontend as
`DatabaseStatus.sessionId` and in the `session:closing`/`session:closed` events.

A close or lock of a database with `rebuild_due` set rewrites its file
(#417, `session/rebuild.rs`). The session has already let go of the database,
so no command reaches it, and the decrypted document copies are deleted first.
Before it starts, the database's volume must have room for the copy, plus the
close's backup when one is due and goes to the same volume; otherwise there is
no rewrite that time, the backup is made from the file as it is, and the chooser
says the disk is nearly full (`rebuildFailed` with `diskNearlyFull`).
The copy is a `sqlcipher_export` into `.<file>.new`, attached with no `KEY`
clause, so it takes the open database's key and salt and the backend needs no
passphrase; it is checked there, the close's backup is made from it, and once
the connection has closed `services::file_swap` puts it in the file's place and
overwrites the old one. For a database reached through a symlink, the file
rewritten is the link's target (`file_swap::target_of`): the copy goes beside
it and the link stays, as at a passphrase change and a restore of the open
database. The new file gets the old one's own permissions, its access list
included (`services::file_permissions`). `rebuild:progress`
`{ phase: copying | checking | replacing, processed, total }` drives the closing
screen. The copy and check are the `rebuild` operation: a sleep or shutdown
stops it, as a quit during the close does, which then waits for the close to
end; a sleep or shutdown never starts one. The check gives up between its steps
once the rewrite is abandoned. At a sleep or shutdown the unfinished copy is
overwritten only after the connection has closed, so the key never waits on it;
any other copy that isn't wanted is removed before the close's backup. A quit
also stops a backup being made from the copy; it stays due like any skipped
backup. A stopped rewrite leaves the file as it was and stays due. One that
fails (no room, the file out of reach
or changed, a copy that fails its checks or can't be finished, a refused
replacement) does too, and the chooser says so. The key stays in memory until
the close ends.

`session/scoped.rs`'s `ScopedSession` (taken from a request by the app's
`ipc::ScopedSession`) is the `Session` state plus the id the
request named in its `HoploDex-Session` header (a missing or malformed one is
`DATABASE_CLOSED`): its `read`/`write`/`inspect` and the rest refuse a session
that isn't the open one, under the mutex, before anything runs, so a late call
from an ended session can't touch the next.

The session's mutex is waited for in one place. When it is taken, the wait goes
through `SessionEvents::waiting`, which the app runs with Tokio's
`block_in_place` (`ipc::wait_off_the_workers`): commands are async tasks on one
worker thread per processor thread, and a waiting one must not keep its worker,
or *Lock now* is not run until the holder lets go.

Only `UNSCOPED_COMMANDS` (`commands_list.rs`: the chooser's, `upgrade_database`,
`cancel_upgrade`, `get_database_status`, `quit_application`,
`quit_listener_ready`, `note_activity`, `set_idle_paused`, `skip_backup`,
`cancel_import`, the document-opening setting, the troubleshooting log's three, `open_project_page`,
`drop_backup_check`) may take `State<Session>`; a new command is scoped unless listed there, and
`tests/session_scope_test.rs` fails when a command's argument and the list
disagree.

`restore_backup`, `list_backups`, `check_backup` and `forget_saved_passphrase`
are unscoped too, because they take a `databasePath` with nothing open, but read
the header themselves when they act on the open database
(`session::scoped::Target`); `restore_backup` of an older layout fails with
`UPGRADE_NEEDED` unless sent `upgrade: true`.

`OpenDatabase.pending` is a `PendingState` (`None`, `Unresolved`, `Resuming`):
`resolve_pending_changes` takes `resume` (the row stays and collection commands
are served), `opened` (the form opened: deletes the row and keeps the draft as
the session's staged draft), `notOpened` (back to unresolved) or `discard`, and
a session that ends in either state leaves the row for the next open.
`change_passphrase` is refused in both, and `close_database` is served in every
state.

## Restoring records from a backup (031)

`commands/restore.rs` (`choose_restore_backup_file`, `open_restore_source`,
`close_restore_sources`, `list_restore_deleted`, `compare_restore`,
`get_restore_thumbnail`, `apply_restore`) is scoped like the collection's
commands. A backup is opened as a **restore source**: a read-only second
connection kept in `OpenDatabase::restore_sources` (at most five; a sixth closes the one used least recently), beside the
`imports` store, so every path that drops the `OpenDatabase` (lock, idle lock,
close, switch, restore, take-over, sleep, shutdown) closes the sources and deletes
any temporary copy. A screen lock closes them even where the database stays open,
and a sleep before it locks (`Session::close_restore_sources`, which tells the
page with `restore_sources:closed`), as they drop a held backup check. The passphrase is
tried from the keyring first and then asked for in the native dialog; no source
holds one. `apply_restore` runs in `write_open` and a savepoint, as the operation
`RestoreRecords`, so a lock waits for it and a sleep stops it with a rollback.

A copy that is only read (an older layout's here and in an import, and *Compare*'s)
is checked with `db::check_read_copy`: the schema and `integrity_check`, not
`cipher_integrity_check`, which reads every page in one statement SQLite can't
interrupt (every page read is still authenticated). So is an incoming changes file's
database. A new copy written from the open database (a passphrase change's, a new
linked copy) and a restore's copy of a backup are checked the same way, by
`db::check_new_copy`. *Move here* keeps both checks on the file it moves
(`db::check_copy_unless`). A copy only read also has `secure_delete` off:
it is overwritten whole, and zeroing what a table rebuild drops made that
`DROP TABLE`, which can't be interrupted, several times longer. It still took 2.0 s
and 2.9 s in two runs on a copy of about 1 GB older than `0004`, so a lock that lands
as it starts can wait that long. Up to about 3 s is the accepted exception; a slower
computer or a bigger copy can take longer. The check and the upgrade run under
`db::stoppable`, so a lock or a sleep interrupts them; the stopped copy's connection
closes and the file is securely deleted on a tracked thread
(`Session::drop_in_background`), so the close doesn't wait for the overwrite and a
quit does.
See [specs/031-restore-records/research.md](../../specs/031-restore-records/research.md) §7.

## A lock during a passphrase change or a new linked copy

The passphrase change registers `PassphraseChange` with `set_stops_with_session` before
it checks the current passphrase, so every lock, close, quit and sleep stops it. The
last check for a stop is just before the old file is replaced: from there it finishes,
marked `set_replacing`, and isn't reported stopped. Making a linked copy registers
`MakeLinkedCopy` (an exchange whose stop is reported); the last check is when the new
copy's own check ends, and from there the copy is made. A stop after the other copies
were told lists the copy as removed. Either way the half-made file is securely deleted
on a tracked thread (`Session::spawn_tracked`), so the lock doesn't wait for the
overwrite and a quit does. A passphrase change first moves its file to
`.<file>.stopped`, so that `.new` is free for the rewrite the same close may make
(#417); one left there is removed at a later open (`file_swap::remove_leftovers`).
When the app is exiting (a quit or shutdown), a stopped linked copy is deleted on the
thread that was making it, so the exit can't cut the overwrite short.

## A lock during a restore, a move here, an exchange or a comparison

A restore registers `Restore` with `set_stops_with_session`, so every lock, close,
quit and sleep stops the copy, its check and upgrade, and the backup of the current
file; the half-made copy goes as a passphrase change's does. A half-made backup of
the current file is moved aside and overwritten on a tracked thread too
(`backups::make_backup_leaving_stopped`), listed in `machine.json`'s
`stoppedBackups` until it is gone, so the next launch removes one a crash left.
Every other backup removes its own before it returns. The last check for a
stop is just before the file is replaced: from there it finishes, marked
`set_replacing`, and isn't reported stopped. Over a database that doesn't open there
is nothing to lock, but a sleep, a screen lock that locks, a quit and a shutdown still
stop it, a lock noted while the backup's key was derived included
(`Session::lock_due_since`).

*Move here* registers `MoveLinkedCopy` the same way. Its last check is before the
copy's keys change, so a stopped move leaves the file as it was.

The exchange and the comparison with another copy already stop with the session.
An incoming file's check and upgrade run under `db::stoppable`, and both the listing
of what it holds (`compare::items`) and the listing of another copy's differences
look for a stop between records (`folder::go_on`). A stopped check refuses nothing:
the file is read again at the next exchange.

## Importing records from another database (032)

`commands/import_database.rs` (`choose_import_database_file`, `open_import_source`,
`list_import_records`, `check_import`, `apply_import`) is scoped like the restore
commands, and its source is the same read-only `RestoreSource`, with `origin: other`
in place of a backup's (`RESTORE_NOT_THIS_DATABASE` does not apply; the open
database's own file is still refused by identity). `open_import_source` shares
`commands/restore.rs`'s `open_chosen` (`Opening`): a path in the recent list or one
`PickKind::ImportDatabase` picked, then the other database's saved passphrase, then
the native dialog, with the `lock_generation` recheck after `begin`. `check_import`
and `apply_import` run `services/import_db/apply.rs::run`, which plans the batch
(policies, then firearms and accessories by mount depth, hosts first) in one
savepoint, each record in a nested one: a check rolls everything back
(`Session::trial_open`, which neither saves nor takes the saved version), an apply
runs in `write_open` as the operation `ImportRecords` and refuses at the first
refusal, naming the record. A check holds the session as long as an apply does but
has nothing to save, so it registers as `CheckImport` with `set_stops_with_session`:
every lock, sleep and shutdown stops it, as does a screen lock that leaves the
database open, and a lock that closes the database tells the chooser it was stopped.
The idle clock is paused while a check runs, as for any operation, so the idle time
starts once it ends. See
[specs/032-import-databases/research.md](../../specs/032-import-databases/research.md).

## Exporting records to a new database (037)

`commands/export_database.rs` (`choose_export_database_folder`, `export_to_new_database`)
is scoped. `export_to_new_database` takes the folder pick (`PickKind::DatabaseFolder`
held under the session, used up by an export that finishes), checks the name and folder
as Create does, works out the records with `export_records` (the spreadsheet export's
scope), checks the room, and asks for the new passphrase in the native dialog, bound
to the open database. Inside the dialog it only registers the operation `Export` and
makes the empty database (`db::create_database`), so the copy's progress shows once it
has closed. The copy is
`services/export_db.rs`: the scope's storage locations are made with their identifiers,
then 032's `apply::run` runs the other way round (the open database read, the new one
saved) in `RunMode::Export`, which saves like an apply, snaps no spelling and keeps
every nickname. It runs in `Session::read`, and the operation is marked
`set_stops_with_session`, so a lock, close, switch, quit or sleep stops it rather than
waiting for the copy. Lifecycle paths signal that before anything that waits for the
session. The copy's errors name the new file and never mark the open database's storage
lost. The new database never becomes the open one: its open marker is cleared, it is
listed in the recent databases below the open one with no passphrase saved and no last-opened time, and the
connection is dropped. Any stop or failure removes the file and what SQLite keeps beside it,
overwritten first. As the app exits (a quit, or the OS ending it) only each file's first
chunk is overwritten, and the exit waits for the removal. See
[specs/037-export-database/research.md](../../specs/037-export-database/research.md).

## Linked copies on the desktop (042)

`commands/linked_copies.rs` is the desktop half of 041's linked copies. `ops::run` is
the one exchange cycle: read what the other copies wrote (`link::compare`), stop at a
report that needs an answer, defer the apply while a record form is open (the page's
`set_record_form_open`; `settle_conflicts` and `apply_other_copy` refuse with
`OPERATION_IN_PROGRESS` meanwhile) or a comparison with another copy is held or being applied, turn
conflicts into rows for *Settle conflicts* (and a list of the changes that need no choice), otherwise apply,
keep a summary of record labels in memory, one line per record, and write. `check_other_copy`
refuses a wrong file for *Compare* before its passphrase is asked.
The apply runs first. Only if it is refused (the error names changes and is no database, disk or
space failure, and no stop is asked) is it rehearsed (`link::trial`, again with each refused item
declined) to list every refusal as a row; a rehearsal that finds nothing returns the apply's own
error. A settle whose list is out of date rehearses without applying. An apply and a rehearsal
keep each statement they repeat per record prepared (`db::Cached`, up to 256 on a connection)
and drop them when they end.
Every refused save names a key, so each becomes a row; a change held back because it points at a
declined one is neither listed nor counted.
A write refused with `LINK_TOO_MANY_FILES` (the folder holds more than a scan reads, 042 FR-027)
shows, in a cycle and in a settle, as the one *too many files* problem. Removing a copy,
unlinking and giving up on a file go ahead, by names only; tidying and re-keying wait.
A cycle holds the session's mutex in steps, not from start to end (042 SC-007): first
`fill_hashes` saves the content hashes still missing, then reading, applying and writing each
take it (with `fill_hashes` again before writing, for what just arrived; if it fails, the write
hashes what is left), and between steps, and after any one hash, whatever already waits for the
database is served first (`Session::let_waiters_in`, counted in `Session`'s one `lock`, since
releasing the mutex alone would let the same thread take it back). A stop is asked at the start of
every step. Where something was saved between reading and applying (the connection's
`total_changes`), the apply step compares again and applies in that one hold. Saving a hash is no
save of the collection (`trial_open`). A cycle that applies emits `collection:changed` before the
applying step lets the database go, so no page edits from the replaced values; `link:status`
follows at the end. The writes the person asks for fill the hashes the same way
before their own single hold.
A cycle runs as the operation `Exchange` (making a copy as `MakeLinkedCopy`), which a lock, close or sleep stops
(`set_stops_with_session`), and the idle lock ignores; so do the writes the person asks
for (settle, make a copy, take from another copy, answer, remove, give up, unlink) and a
comparison, which copies and checks the other file outside the session's lock.
What applies another copy's changes
(`link/apply.rs`'s `perform`, under every trial, cycle, settle and comparison) also asks between
records whether a stop is wanted, and stops too where SQLite has rolled its transaction back
(an interrupted or failed write), so that nothing of it is saved or marked applied and it is
all taken again next time. The
open-form flag is kept outside the session's mutex, so a form opened while a cycle or a
settle reads the folder is known, and `link::apply_unless` asks again just before it commits,
rolling back if one has opened, or if the folder's finished files changed since the changes
were listed, so that all that is applied is listed: the cycle defers and a settle asks for a
retry. *Settle conflicts* answers what
the page was listed: a change that is new or has a newer value since asks again (a refused save
with one is tried again), and so does a difference in *Compare
with another copy* (`LINK_ROWS_CHANGED`, with the rows as they are now). An apply that waited on a
form or a comparison runs as a cycle when it closes or is discarded or applied, and only then
(a form that held nothing back writes nothing); a comparison
that a screen lock or a sleep drops is made up at the next listing. A cycle that was deferred,
or couldn't read the folder, records no listing, so it is tried again a minute later; one whose
write failed waits for the quiet stretch. Its triggers are an open (a tracked
background thread), a new name in the exchange folder, or no listing recorded yet (a listing every 60 s,
`ops::tick`), the quiet stretch of 300 s after a save (`session::exchange::ExchangeState`,
set from `Session::write`), the page's *Exchange now*, and a close or lock, where
`ops::send_at_close` writes the unsent changes before the connection closes. The preview
is ended and `session:closing` emitted first, so the page is cleared before the folder is
touched (007 FR-014), and a write that fails leaves `ChooserNotice::ChangesNotSent` without
failing the close. The send, like every cycle and write, holds the session's mutex, but what it
does in the exchange folder runs on a thread of its own (`link/folder.rs`, `apart`), which the
caller stops waiting for on a stop, after 3 s with no answer to the first look, or after 20 s
without progress; so a share that hangs holds up neither the close nor a sleep (042 FR-011,
003 FR-037). A thread left behind holds paths and encrypted bytes only, and no more than 32 are
left in any one folder. That send
takes no operation slot, so a move of backups or an import holding it doesn't hold it up.
It has its own stop handle (`session::CloseSend`), which only a close that becomes
immediate (a sleep or shutdown) uses, not a quit: the copy of the database into a changes
file stops at its next chunk, nothing is published, the same notice is left, and the
unfinished temporary file is swept by the next write. An immediate close waits for a
stopped exchange to unwind but gives no *operation stopped* notice for it.
Once a cycle or a settle has applied something, a write that then fails doesn't lose it:
the change is told and summarised, and the result is *folder unreachable*. The
exchange folder is a per-computer setting on the recent entry (`machine.json`). The
choosers hold grants (`PickKind::ExchangeFolder`, `CopyFolder`, `OtherCopy`), and the
passphrase of a new copy, a moved copy or another copy to compare with is typed only in
the native dialog (`make_linked_copy_asked`, `move_linked_copy_here_asked`,
`compare_other_copy_asked`). Comparing with another copy keeps a comparison copy beside
the collection (`.compare-<id>-<hex>.hoplodex`) and its open connection in the session
until a discard, an apply, a lock, a close or a quit, and deletes it securely
(`link::compare_open`, `link::apply_open`). A 1 s clock thread in `main.rs` calls
`lifecycle::exchange_tick`. See [specs/042-linked-copies-desktop](../../specs/042-linked-copies-desktop/spec.md).
