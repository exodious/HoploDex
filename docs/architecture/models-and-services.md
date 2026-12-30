# Models and services

_Part of the [architecture docs](../architecture.md)._

## `models/`

`models/` holds the serde types (camelCase over IPC), input validation
(`validate_*_input`) and enums.

`models/record.rs` has `RecordRef` (firearm or accessory by id) and
`RecordLabel`, the one shape for "a record" in a mount, a list or a link;
photos and disposition history take an `owner: RecordRef` rather than a
firearm id. Documents take a `DocumentOwner`, which is a firearm, an accessory
or an insurance policy (019), so a policy can own documents without reaching
anything that takes a `RecordRef`; a `RecordRef` converts into one.

`models/rules.rs` holds the amount, date, disposition and insurance rules a
firearm and an accessory share, so the two can't judge them differently, and the
free-text maximums (`MAX_SHORT_TEXT_CHARS` 200, `MAX_LONG_TEXT_CHARS` 4,000,
`check_text_length`; the entry fields keep `MAX_ENTRY_CHARS` 100, apart from
Acquired from, which is one with the short-text maximum,
`EntryField::max_chars`, 027) that save and
import both check, mirrored in `src/lib/textLimits.ts`, and the most photos and
documents one record, or one policy's documents, may have (`MAX_PHOTOS_PER_RECORD`,
`MAX_DOCUMENTS_PER_RECORD`, 50 each; `ATTACHMENT_LIMIT_REACHED`) mirrored in
`src/features/media/attachmentLimits.ts`, and the most bytes (`MAX_PHOTO_BYTES`
15 MiB and `MAX_DOCUMENT_BYTES` 30 MiB a file, the two mirrored there too, and
`MAX_ATTACHMENT_BYTES_PER_RECORD` 1 GiB for a record's photos and documents
together, or a policy's documents, which only the backend holds;
`ATTACHMENT_TOO_LARGE`).

## `services/`

`services/` holds pure/domain logic: spreadsheet import/export
(`FIREARM_COLUMNS`, `ACCESSORY_COLUMNS`, `POLICY_COLUMNS` and
`STORAGE_LOCATION_COLUMNS` are the canonical column lists, one per table; import
recognizes each sheet's table by its header (`firearm_type`, `kind`,
`policy_number` or `storage_location_name`, the last since 029) and reads
columns by header, so a sheet exported before a column existed still imports,
and one file to four can carry the tables; a workbook's sheet that is no table comes
through as `TableRows::Skipped` and is named in the report, and a workbook with
no table stops the import (018 FR-009, FR-013); `read_written_date` reads a
date column's text by trying a fixed list of `jiff` strftime patterns, and
`parse_import_date` fails an ambiguous one or a year short of four digits (018 FR-005 to
FR-006a); import saves the policy rows first, through
`insurance::ops`, so the firearm and accessory rows find the policies they name;
it passes a row's `record_id` to `create_firearm`, `create_accessory` and
`create_policy_with_uid`, whose `uid` argument is `None` everywhere else, so the
identifier and `mounted_on` survive; export writes each record's photos into
`{base}_photos` and each firearm's, accessory's and policy's documents into
`{base}_documents`, one at a time under `{n}_`, `a{n}_` and `p{n}_` names with
no `;` (a photo's ending in `.jpg`, `.jpeg` or `.png` as its bytes show, whatever its
stored name ends in, and one of neither type, which only a restored backup could hold, in none), lists them in `photo_filenames` and `document_filenames`, and marks each
document with `documents::mark_untrusted` where the folder can hold the mark,
025), the blank import
spreadsheet (`import_template`: the columns import reads, without the export-only
`EXPORT_ONLY_COLUMNS`, and the import-only `label` (`IMPORT_ONLY_COLUMNS`) ending the firearm and accessory tables, which links the rows of one import without a record ID and is never saved or exported (038), a note on each workbook header naming what the column
takes, with the open database's fixed lists, and every workbook column formatted
as text; 015, with the policy table 016 and the storage locations table 029), import matching,
insurance status (`insurance_status::load_context`, loaded once per listing or
summary: each policy's dates, and the unscheduled coverage in force, with what it
covers, what counts toward its limit and what is over its limit per record, read
through one scan of the mounts only when its terms need them; `record_warning`
reads it, so lists and the value summary can't disagree; 026), valuation,
attachment storage, secure delete,

- and for 003 `passphrase` (NFC-normalized, zeroized) and `passphrase_dialog`
  (amended 2026-11-04 to 003 FR-007: the one place a passphrase is typed, a
  dialog of the OS's own, modal to the main window, so no passphrase ever
  reaches the web view. `ask` drives a `PassphraseDialog`: `NativeDialog`
  (`native/gtk.rs`, `native/appkit.rs`, `native/win32.rs`; GTK and AppKit on the
  main thread through `run_on_main_thread`, Win32 on a thread of its own with
  its own message loop), the E2E build's `e2e::E2eDialog`, which answers from
  `HOPLODEX_E2E_PASSPHRASES`' queue unless
  `HOPLODEX_E2E_PASSPHRASE_DIALOG=native`, or a test's. The dialog stays up,
  busy, while `ask`'s step tries what was typed, and shows a `Retry` under its
  field. `native::Controller` is what every OS's dialog shows, from `checks`
  (the rules as typed) and `strength` (the `zxcvbn` crate's estimate, which
  replaced the page's strength worker); the idle lock waits while one is up,
  except while the keyring is asked to save the passphrase after an open),
- `machine_settings` (`machine.json`, which also keeps the troubleshooting log's
  saved choice and that its notice was queued: 013 data-model.md, the page's
  color mode, layout and slideshow options, `appearance`, since the incognito
  main web view keeps no storage, the main window's zoom, `zoom`, apart from
  `appearance` so only the `zoom` command's steps can set it (033), `lock`, this
  computer's lock settings (043: `idleMinutes`, one of `models::database::IDLE_MINUTES`,
  and `onScreenLock`; read leniently, so a value that isn't one of those reads as
  absent and the defaults, 10 minutes and the screen lock on, apply; set only by
  `update_lock_settings`), `lockNoticeShown` (the one-time notice that locking moved
  here, `ChooserNotice::LockMoved`), `passphrasePeriod` (044: `days`, one of
  `models::database::PASSPHRASE_PERIOD_DAYS`, and `since`, when it was turned on;
  absent is Never, as is anything else it may hold) with each recent entry's
  `passphraseSavedAt`, stamped by `set_passphrase_saved` while a period is chosen
  (which drops it from the database's other paths) and dropped when it is turned
  on or off; `saved_passphrase` is the one read of a saved passphrase for use,
  and returns none once the period has run out: counted from the latest
  `passphraseSavedAt` under any of the database's paths, else from `since`, and
  also run out when that start is over a day ahead of the clock),
  and `backupLocations`, every backup location
  the user chose here for each database id: `backup_location` gives a database's stored location
  as this computer uses it, `default` unless it is one recorded, so a
  location a file arrives with is never used until it is chosen here, while
  one chosen here earlier and brought back by a restore still is; choosing
  the default forgets none),
- `keyring` (saved passphrases: every `Entry` is keyring-core's; outside a
  Flatpak the `keyring` crate's OS store (without the core's `desktop` feature,
  whatever store the calling program set in `keyring-core`), and inside one (011)
  `keyring/portal.rs`'s `Store`, a keyring-core store over oo7's file keyring at
  `$XDG_DATA_HOME/keyrings/default.keyring` keyed by the Secret portal's per-app
  secret, chosen by `Keyring::for_reach(&Reach)`; never the Secret Service and
  never `oo7::Keyring::new()`, and available only when
  `org.freedesktop.portal.Desktop` has an owner or can be started and its Secret
  interface's `version` reads, never by calling `RetrieveSecret`; its
  `SecretPortal` seam gives tests a fixed secret),
- `backups` (`BackupKind`: a `Regular` backup follows the settings;
  `BeforeUpgrade` is always made, whatever they say, is never the day's backup,
  and its file name ends ` before <version>` after the id. `make_backup`
  records each backup it makes under the database's path and id
  (`machine.json`'s `madeBackups`), and `rotate` deletes only those: a name
  shows only 8 digits of an id, which a file can copy, so a backup made on
  another computer or by 0.1.0 is listed and restorable but never rotated
  here, and neither is one made before the database was located at a new
  path, whose record stays at the old one),
- `file_swap` (atomic file replacement; `finish_interrupted` runs before every
  open and `remove_leftovers` once the passphrase has opened it, both also
  looking beside a link's target; `replace` follows a link, so the link stays,
  and gives the new file the old one's permissions),
- `file_permissions` (#420: the permission bits and ACL on Linux and macOS, the
  DACL on Windows, carried to a file that replaces a database),
- `rebuild` (#417: the copy-and-check rewrite a close makes after a delete, and
  the one-time `switch_in_place` to incremental reclaim;
  [the database](database.md)),
- `scratch` (scratch files are created exclusively, removed only by what created
  them, and recovered or cleaned only when `is_plain_file`: #63) and
  `disk_space`;
- and for 011 `sandbox` (`Reach`, found once at startup and held by `Session`
  (`Session::reach()`, and managed state for the commands that take no session):
  `Unconfined` outside a Flatpak, where every path is within reach and nothing
  is checked; `Reach::Flatpak` holds the grants `/.flatpak-info` lists, the
  roots an override removed (a removal beats an equally close grant), the user's
  Documents folder (`documents`, read from the host's `user-dirs.dirs`; none
  when it is unset or is the home folder, since a Flatpak can't be granted a
  home) and a `HostPaths` that turns a Documents-portal path into the host path
  it stands for. The shipped grants are `xdg-documents/HoploDex`, `/media` and
  `/run/media`, each writable, and no home folder; a suggested location that has
  no grantable Documents is refused. `reach.check(path, Need)` takes one of six
  `Need`s: `DatabaseFolder` (the database file's folder must be within a
  writable grant), `WriteFolder`, `BackupFolder` (like `WriteFolder`, but a
  Documents-portal path outside reach is refused too: backups keep writing
  there), `ReadFile`, and `AttachPhoto` and `AttachDocument` (`ReadFile`, whose
  refusal says to attach the file with its button, since an out-of-reach host
  path can only be a drop). Every command that names a location asks it before
  writing, `backups::check_location` (which takes the `&Reach`) included;
  `update_backup_settings` asks only when the custom location changes, and
  `check_backup` asks `ReadFile` only. It never writes a probe file);
- `AppOpener` (007) takes an `OpenerRoute`, `XdgOpen` or, inside a Flatpak,
  `Portal { timeout }`, which asks the OpenURI portal and treats no answer
  within the timeout as opened; its `reveal` shows the troubleshooting log's file
  (013 research.md §10), and its `open_url` hands About's fixed project
  addresses to the default browser (`OpenURI.OpenURI` inside a Flatpak; #256);
- and for 004 `entry_text` (the entry key and 004 FR-015 rules), `cartridges`
  (the embedded catalog and caliber derivation) and `suggestions` (ranking,
  snapping, the import sheet pass);
- for 005 `registration` (the built-in form names, used only as suggestions);
- and for 006 `mounts` (`MountGraph`, a scan of the `mounts` table that every
  mount rule goes through: no cycles, one host per record, at most
  `MAX_MOUNT_DEPTH` (16) levels below the top of a chain, so every walk up one is
  bounded, the descendants of a record; `atomically` runs a multi-write change in one savepoint) and
  `record_id` (the random UUID that names a record across export and import;
  insurance policies, photos and documents carry a `uid` too since 009 (and
  storage locations since 029, matched by a restore only), in the
  file only: no IPC type has it, and no export or import either, apart from a
  policy's, which the policy table carries as `record_id` since 016);
- and for 007 `document_types` (the one allowlist: `classify` checks a file's
  content at attach, preview and open), `consent` (`Consent`, `needs_consent`,
  the native confirmation's text and kind, informational before a document
  goes to another app (017) and a warning before an export to a folder that
  may be on another computer, which
  `disk_space::is_on_network` tells: a network or FUSE mount on Linux) and
  `preview/` ([Document preview](preview.md));
- `chooser` (`Chooser`: the native file and folder choosers Rust opens for the
  import, the export, a new database's folder, a database file, the backup
  location and the upgrade's backup, whose answers only `session::grants`
  holds, `choose` holding them; inside a Flatpak, `SandboxChooser` opens
  GTK's own chooser, which makes no Documents-portal grant, for all but the
  import and the export; an E2E build's `E2eChooser` answers from
  `HOPLODEX_E2E_CHOOSER`'s queue);
- and for 040 `photo_files` (what is stored of a picked photo: it walks the JPEG
  segments or PNG chunks, cuts a video and anything else appended that isn't a
  still picture the file lists (a gain or depth map), blanks or drops the
  details the database doesn't keep without re-compressing the picture, and
  makes the smaller copy, the one path that encodes it anew);
- and for 008 `helper/` (the confinement, Windows job object and AppContainer, framing and
  spawn/kill plumbing that `--render-helper` and `--import-helper` share; the
  memory cap is a parameter) and `import_reader/` (the import reads CSV and XLSX
  in `--import-helper`, never in the app: `reader.rs` is the child's side,
  which sends a date cell as the day it holds, `YYYY-MM-DD` (018 FR-002),
  `client.rs` the app's, which feeds the file in chunks and turns the rows into
  import rows as they arrive; `limits.rs` holds the file, unpacked-size, entry,
  sheet, row, column, cell, text and shared-string maximums, measured by
  inflating, and a breach is `IMPORT_LIMIT_EXCEEDED` before any row is saved
  (`client.rs` checks the sheets, rows, cells and text again as if the child
  were compromised); one more, `MAX_MOUNTED_ENTRIES`, bounds the mounted lists
  an import's conflicts carry, and is met after the rows are saved).

The read happens outside the session mutex and ends at once, with the child
killed, when the session ends (`DATABASE_CLOSED`) or `cancel_import` is called
(`OPERATION_STOPPED`, only for the user's cancel); saving rows then runs under
the lock as before.

`commands/entries.rs` holds `suggest_entries`, `settle_entry`,
`list_action_types`, `list_firearm_types` and `list_registration_classes`.

For 006, `commands/accessories.rs` holds the accessory commands (an accessory is
its own table, `accessories`, with the same create, update, dispose, reverse and
delete shape as a firearm's), and `commands/mounts.rs` holds `mount_record`,
`list_mount_candidates` and `ops::dispose_with_mounted`, which both `dispose_*`
ops call to dispose of a record and the mounted records chosen with it in one
step.

For 023, each firearm and accessory keeps the day its value was last updated
(`value_updated_on`) and the day it was last verified (`verified_on`). The
record saves (`ops::create_*`, `ops::update_*`, which import calls too) work out
the value date with `services::review_dates::value_date_to_store`: a day sent
is stored as it is, even the stored one; with none sent, a changed amount is
dated today and an unchanged one keeps its day; no amount has none (023
research.md §2). A record brought back from a backup or copied from or to another
database (031, 032, 037) then keeps the source's day, none included
(`restore/apply.rs`'s `bring_back`). `services::review_dates` also
reads the database's two periods (`collection_settings`) and works out the
cutoffs once, which the lists use for each summary's `valueOverdue` and
`verificationDue` (039 FR-006) and the date filters (023 research.md §5). `commands/review.rs` holds
`confirm_value`, `mark_verified` (every active record named and every active
record mounted below one, each once, one statement per kind) and
`restore_verified`, its Undo; each changes one column and nothing else of a
record (023 research.md §3). 036 adds `restore_value_date`, `confirm_value`'s
Undo: it puts one record's `value_updated_on` back to a day (checked as a
form's date is) or to none, and refuses a day when the record has no
estimated value. `commands/databases.rs`'s
`update_review_settings` saves the periods. `update_lock_settings` saves this
computer's lock settings to `machine.json` only (043): the database is not written,
so no backup becomes due; the `collection_settings` lock columns are gone (migration
`0016_remove_lock_settings`).

For 029, a record's place is its `storage_location_id` (`storage_locations`
holds each place's name and notes; `models/storage_location.rs` has the name
rules). The column always holds the record's effective location, so a mounted
record's is its host's: `services::storage_locations::settle` copies it down the
mounts (one indexed query per host) after every record save and in
`mounts::set_mount`, the one writer that mounts, and an unmount writes nothing,
so a record keeps what it had (029 research.md §1). `commands/storage_locations.rs`
holds the commands: the places, their deletion (every record there moves first,
disposed ones too; refused while a policy applies only there), and
`move_to_storage_location` with its Undo, which leave out disposed records and
mounted ones whose host isn't moving. The lists group, filter and search by
location in their own statements: a location's name is matched in Rust over the
short list of locations and the ids are bound in, so a rename needs no
re-indexing. Unscheduled coverage works out per place:
`services::insurance_status` finds, for each location and for none, the one
unscheduled policy in force that applies there (`covering`), counts each
policy over its own records, and `record_warning` takes the record's location. A
policy's `covers_every_storage_location` is 1 (every location, records with none
too), 0 (the junction table's locations) or NULL (from before 029, worked out as
every location and warned about as "Locations not recorded", 029 research.md §2
to §4). The import creates a location a row names only when a saved or replaced
record ends up in it (a mounted row's own cell only if its mount fails, 029
FR-012), and a row that fails leaves nothing behind it.

For 035, `commands/bulk_edit.rs` holds `preview_bulk_edit`, `apply_bulk_edit`
and `restore_bulk_edit`: the same pass (`ops::run`) judges each record in the
order sent against the edit form's own checks (`check_firearm_save` in
`commands/firearms.rs`, `check_accessory_save` in `commands/accessories.rs`, the
functions the updates call first), writes only the ticked columns and
`updated_at` of the records that change, and counts the rest (disposed, lacking
the field, unchanged, refused with the form's message). The preview runs it on a
trial open and rolls it back, so its counts are the apply's. A Type change
clears what the new type doesn't use, and Undo writes back the `previous`
values apply returned (035 research.md §4 to §6).

`services/restore/` (031) is the read-only second source and what is done with it:
`source.rs` opens a backup (through a temporary encrypted, upgraded copy in
`<cache>/restore-sources/` when its layout is older, deleted securely at close and
swept at start), `compare.rs` matches records by `uid` and lists the differences
by the groups of columns a save rule ties together, and `apply.rs` writes the
chosen ones through the save rules in one savepoint. Nothing past `source.rs` reads
a backup's path or name, so importing from other databases (#31) can reuse it.

A record's or policy's storage location (029 FR-016) is matched by the location's
own `uid` (`storage_locations.uid`, hidden like the other identifiers), never by
the integer id a backup numbers it with, which a deleted and re-made location can
reuse. `compare::record_map` names a record's location as `storageLocationUid`
and a policy's as the sorted `storageLocationUids`; `compare::locations_by_id`
turns them into this database's ids just before a save, leaving out a location
that is gone (a record then has none; a policy limited to chosen locations that
has none left, or never had a choice recorded, is put back to "Locations not
recorded" by `mark_locations_unrecorded` after its save). A changed record keeps
its location, so `storageLocationUid` is among the columns no group names, while
a policy's `coversEveryStorageLocation` and `storageLocationUids` travel with its
"Unscheduled coverage" group.

`services/import_db/` (032) is that reuse: `mod.rs` lists and searches a source
(`list`: counts, rows by label with their mounted items, `hide_here`), `matching.rs`
matches a source record against what is here (`import_matching`'s identifier and
serial rules, accessories by `uid`) and says whether Add as new is allowed, and
`apply.rs` runs a batch through 031's `compare_with` and `apply_with` with a
resolver for what is chosen (`Resolve`), a fresh `uid` for Add as new, and the
mounts, policy answers and entry-text snapping a batch needs. A location is matched
by uid and, for an import only (`Plan.by_name`, `compare::location_here`), then by
name, trimmed and ignoring case; none is created, and the check's and the result's
notes name each record or policy that arrived without its place (032 FR-021). The
wire shapes are `models/import_database.rs`.

`services/link/` (041) keeps two or more linked copies of a collection in step
through encrypted changes files in a folder they share; `mod.rs` is its API, and
the desktop's screens and commands (042) are `commands/linked_copies.rs`. `record.rs` notes what changed with
temporary triggers installed each time a linked collection is opened,
`format.rs` is a file's header, signatures and key locking, `folder.rs` the
names, temporary files, secure deletes and the bounded, in-memory-remembered
scan of the exchange folder (042 FR-027), all its I/O there on threads that are given up on when it
hangs (042 FR-011), `write.rs` what a copy sends and when
a file goes, `read.rs` which waiting files can be taken (the header's signature
is checked before its database is opened; the databases are then opened as
needed, a few at a time), `compare.rs` the listed changes and
conflicts, and `apply.rs` saves them through the app's own `ops` and 031's
photo, document and policy copies. `values.rs` reads one field group for
comparing and the fingerprint (or an added record whole, to tell a newer value). The fingerprint
takes each photo's and document's content from its saved hash (`content_digest`), saving any
still missing, rather than rereading them (042 SC-007); a file whose database had no such table
made its value another way, so `read.rs` drops that value and its copy isn't checked for a match. `display.rs` the words for the screens (042): a
record's label with its serial number, and what each copy holds or did (for a
delete conflict, `compare.rs` gathers what the deleting copy hasn't seen), and
`state.rs` the link tables. A file's bytes are
in `specs/041-copy-changes/spec.md`.
