# Research: Linked Copies on the Desktop

Decisions that shape the plan, with what was weighed. Nothing here settles one of the owner's open questions (spec Clarifications 1 to 11): where a decision depends on one, it says what each answer changes, so the plan works under either.

## §1 One exchange cycle, in the core crate

**Decision.** One function, `exchange(session, why)`, in `commands/linked_copies.rs` (`ops`), runs the whole cycle of the spec's stories 2 and 3: stop early, read and compare, apply or ask, summarise, write, tell the page. Every trigger (open, a new file, the quiet stretch, a close or lock, *Exchange now*, a settled conflict) calls it with a `why` that chooses which steps run (a close or lock runs only the write).

**Why.** The core (`services::link`) is used as merged and has no notion of when to run; the desktop adds only timing and screens. One function keeps the rules in one place: the order *compare, apply, write*, the stop conditions and the summary. `ops` is where integration tests and `examples/human_seed.rs` already reach each command area (`docs/architecture/commands-and-session.md`).

**Alternatives.** Run the steps from the page (the page would then decide when a conflict blocks an apply, and a hidden window's timers freeze); one function per trigger (the stop conditions would be repeated).

## §2 It runs as a tracked operation with the connection's interrupt handle

**Finding.** The core's `link::apply` is one transaction inside the core's `within`, and polls nothing: a lock or close that arrives during a large apply would wait for the session mutex until it ends, at the 10,000-item scale perhaps seconds.

**Decision.** The cycle registers as the session's one tracked operation (`Operations::begin`, a new `OperationKind::Exchange`) with `open.conn.get_interrupt_handle()` and `set_stops_with_session()`, exactly as a passphrase change does (`commands/backups.rs`). A lock, close, sleep or quit stops it; SQLite aborts the running statement, the core's transaction rolls back and nothing is saved (041 FR-021: "a refusal or a stop saves nothing"). The cycle then ends with `DATABASE_CLOSED`/interrupted, which no screen reports.

**When another operation is running** (an import, an export, a backup), `begin` refuses with `OPERATION_IN_PROGRESS`: the cycle is skipped and tried again at the next trigger, and a close or lock write runs after that operation, as the close path already waits for it.

_Amended 2026-12-19: the send at a close or lock takes no operation slot and doesn't wait for one. It has its own stop handle, which a sleep or shutdown uses and a quit doesn't._

**Alternatives.** Hold the session mutex without registering (a close would block); poll a flag between files (needs a core change, which the owner's decision rules out).

**Verification in the tasks.** A test applies a large waiting file, locks mid-apply, and asserts nothing was saved and the files are still waiting.

## §3 Timers: one backend tick

**Decision.** `session/exchange.rs`, beside `idle.rs` and on the same kind of 1-second backend tick, holds two clocks for the open linked collection:

- **Quiet stretch.** `Session::write` (the choke point of every saving command) records the time and sets a "saved since the last write" flag. A tick with the flag set and 5 minutes elapsed since that time runs the cycle; the cycle's write clears the flag. A save in between resets the clock. Nothing is written when nothing changed: the core's `write` sends only when there is something to say (041 FR-014), so a spurious run costs a folder read.
- **Folder listing** (spec Clarification 3, decided: 60 s). Every *P* seconds the tick lists the folder's names and keeps the sorted set of names that match a finished changes-file name (041 FR-012: `<32 hex>-<number>.hoplodex-changes`); a set that differs from the last one runs the cycle. No file is opened by the listing.

Both stop when the collection locks or closes, and the E2E build lets a spec shorten them with environment variables, as the idle lock's minute does (`HOPLODEX_E2E_*`, `idle.rs`).

**Alternatives.** An operating-system file watcher (the `notify` crate: a new dependency to approve and review for the dependency audit, and it cannot watch a network folder reliably; this is why the interval is the owner's question, not the dependency's); timers in the page (frozen when the window is hidden).

## §4 Where the exchange folder is kept

**Decision.** `machine.json`, as a new optional field `exchange_folder` on the recent-database entry (`RecentEntry`), beside `backup_folder`. `#[serde(default, skip_serializing_if = "Option::is_none")]`, so an older file loads and an entry that has none writes none. `locate_recent` keeps it with the entry. It is chosen through the grant-token chooser the backup folder uses (`choose_exchange_folder`, a pick taken once by `set_exchange_folder`), so the page never names a path and the Flatpak's portal rules (`services::chooser`, the reach note) apply as they do for the backup folder.

**Why not the database.** A path is a fact about one computer; the database travels (it is the thing being linked and moved). 041's decisions already require this: a linked copy belongs to one installation. **Why not a new table.** It would need a migration for a value that is the computer's, not the collection's.

**Check.** The folder is checked at set time as the backup folder is (a readable, writable directory), and never created.

## §5 A record form open blocks an apply (Clarification 8, decided)

**Problem.** A form holds the values it loaded. An apply that changes that record meanwhile lets the form's save overwrite the applied change silently, a change nobody chose to lose.

**Decision (the owner's answer to Clarification 8).** The page reports "a record form is open" (`set_record_form_open`, true on open and false on close) from the shared form and dialog shells that save records (FirearmForm, AccessoryForm, InsurancePolicyForm, the storage-location form, bulk edit, restore and import dialogs, the CoverageDialog and DisposeDialog: the list in `CLAUDE.md`'s UI consistency rule), through one hook so none of them differs. While it is true the cycle does not apply (it still reads, writes and shows the strip), and runs when it turns false. _Amended 2026-12-19: it runs then only if an apply was deferred; otherwise a form's save is sent with the quiet stretch, a close or a lock ([contract](contracts/tauri-commands.md))._ The flag is memory-only in the session; a lock clears it and an unlink keeps it. An explicit *Settle conflicts* (`settle_conflicts`) or a take from another copy (`apply_other_copy`) does not override it: both refuse with `OPERATION_IN_PROGRESS` while it is true, applying and losing nothing, and the person retries once the form is closed.

**Not chosen: "apply anyway".** The cycle applies, `collection:changed` names the changed record ids, and an open form for one of them shows a banner (using 014's unsaved-field mechanism). That is larger, which is why waiting is the proposal.

## §6 A refused save is asked like a conflict (decision 3; Clarification 2)

**Finding.** `link::apply` returns one `CommandError` whose message is prefixed with the record's name ("Glock 19: …") and nothing else; the item is not in the error. `Choice::Mine` on a clean change declines it (`taken`), so a refused change can be settled, but the desktop cannot tell which item to decline.

**Under answer A** (the core's error carries the item's key in its details, a few lines in `apply.rs`'s `named`): the cycle reads the key, treats the item as a conflict row with the rule's message, and *Keep mine* sets `Choice::Mine` for it. A one-line `_Amended by spec 042_` note goes beside 041's FR-021.

**Under answer B** (no core change): the desktop runs `link::trial` repeatedly, declining one clean change at a time with `Choice::Mine` until the trial passes, to find the refused one(s). A trial applies and rolls back, so each costs a read and an apply of every waiting file: acceptable for the handful of changes a person makes, slow for a large first exchange.

The plan builds the conflict row with an optional `refusal` message so both answers fit.

## §7 A conflict row's two values (Clarification 1)

**Finding.** `link::Change` is `{ key, kind, uid, field_group, from, status }`. There is no value, and no label for a record only the other copy has.

**Under answer A** (a small core change): `Change` gains `label` (the record's name) and, for a conflict, `mine` and `theirs` as display strings, built from the same value readers restore's `Difference` uses (`services/restore`), so the labels agree with 031. A one-line amendment note goes beside 041's FR-017.

**Under answer B:** rows name the record by its local label when it exists here and by "a record on <copy>" when it does not, and show only *mine*; *Take theirs* is blind. The *what changed* summary is unaffected: it is built after the apply from the local database.

The contract (`contracts/tauri-commands.md`) types `mine`, `theirs` and `label` as optional so the page is the same under both.

## §8 The *what changed* summary comes from the local database

**Decision.** The cycle builds the summary from the comparison's changes (kind, uid, field group, sending copy) and plain `SELECT`s on the open collection: a record's label (`make model`, or an accessory's or policy's or location's name) read **before** the apply for deletions (apply wipes them) and **after** it for adds and changes; photos and documents are listed under their record. It holds strings only, in the session, in memory: dropped on dismissal, lock and close (`OpenDatabase` is dropped with the session), never serialised, never logged (`logging.rs`: no record value, no name).
_Amended 2026-12-21: what a label reads is now in [data-model](data-model.md) ([issue #453](https://github.com/exodious/HoploDex/issues/453))._

**Why not the core.** The core's `compare` is private to `services::link`; its helpers (`owner_of`) are not exported, and the plan changes nothing there.

## §9 Notices, removals, giving up and unlinking go straight to the core

`link::notices`, `link::answer`, `link::remove_copy`, `link::give_up` and `link::unlink` are called as merged. Each is followed by a cycle so a removal's re-issued files and an accepted copy's key supplement are written at once. `unlink` with *send first* runs `link::write` first (041's data-model: "a screen that wants it sent writes first, then unlinks"); an unreachable folder is `LINK_FOLDER_UNAVAILABLE` and refuses; *Choose another folder* sets a different folder for this one unlink (the left file is written there and the local state cleared; the other copies list the copy as absent and the person removes it), which is how a folder lost for good is escaped.

## §10 Moving a copy to this computer

`move_here` takes a path and a passphrase and opens the file itself (`open_to_move`), without a session, so the command is session-less like `open_database`: it takes a picked or recent path (`take_pick_at`, the same check as `locate_database`), asks for the passphrase in `passphrase_dialog` from an `ops::*_typed` function on a blocking thread, and calls `link::move_here` with this installation's `MachineIdentity`. Opening afterwards is the ordinary open and its own prompt (Clarification 11: twice, proposed).

The chooser's refusal row already carries `DATABASE_LINKED_ELSEWHERE`; the row gains the *Move this copy here…* button only for that code.

## §11 Making a linked copy

`link::make_copy` needs a `&Passphrase` for the new file and the destination and folder paths. The session never holds the passphrase, so the command asks for it in the native dialog and checks it against the open database first (as `change_passphrase` checks the current one), then runs on a blocking thread. The destination is chosen with the new-file chooser the database export uses (037, `NewFile`) and taken by token. Names follow the database-name rule (`models::database` `MAX_NAME_CHARS` 120, `MAX_NAME_BYTES` 200), so no new limit; the core validates none, so the command does, and a name from another copy is displayed as text only.

## §12 Performance

The cycle runs on a blocking thread as a tracked operation, never on the page's thread, and the page sees `link:status` events, not a long call. The costs that grow with the collection are the core's (compare, apply, write at 10,000 items, measured for 041's pull request); this feature adds one folder listing per *P* seconds (names only), a status read (a handful of small queries) and the summary's label reads (one per changed record). The tasks include a measurement at 10,000 firearms and 10,000 accessories: status read, a settle, the summary and the listing against the 1 s budget (constitution IV), and that a running cycle never blocks navigation.

## §13 Attack surface

Entries touched in `docs/attack-surface.md`, updated in this feature's pull request:

- **`linked-copies`**: gains the desktop half: the cycle's triggers, the folder listing (names only; the core still opens each file under 041's rules), the exchange-folder setting, the names and dates other copies write shown as text, the in-memory summary of record labels, and the native dialogs.
- **`ipc-commands`**: the new commands, each scoped (`ScopedSession`) except `move_linked_copy_here`, which like `open_database` takes a path only from a grant, and `choose_exchange_folder`.
- **`paths`**: the exchange folder is a grant-token pick, never a page-named path; the question there is whether any command takes the folder from the page.
- **`plaintext-lifetime`**: the summary's labels (memory only) and that the desktop deletes no changes file itself.
- **`linked-copies`, compare with another copy** (§17): a picked file copied to a scratch copy and opened; deleted on close, lock and stop.
- **`logging`**: the new log lines hold fixed text and HoploDex's own codes only (no copy name, folder path, record label or count).

Nothing in the threat model changes: a crafted database or a hijacked helper stays out of scope; the folder's contents stay in scope as 041 set them.

## §14 Test placement

Following the plan's Test Levels table: the cycle, the settle, the timers and the notices are Rust `ops` integration tests on real encrypted databases and real temporary folders with the core's own two-installation support (`tests/linked_copies_support`), since the behavior is persistence and timing; the components are Vitest; the two-app journeys and the screens are E2E, with the screenshot walk. A second installation in E2E is a second app launch with its own configuration directory, seeded by the same support code, because the E2E harness starts one app at a time: the exchange between them is shown by driving each in turn over one folder.

## §15 Docs to keep current

`docs/architecture/commands-and-session.md` (the cycle, the new operation kind, the timers), `models-and-services.md` (the setting), `frontend.md` (the strip and dialogs), `ipc.md` and 003's contract (the new commands and codes), `docs/attack-surface.md`, `docs/development/human-testing.md` (the seed's folder of waiting files), `.specify/feature.json`.

## §16 What 041 relied on and did not write down

_Moved on 2026-12-19 to [041's research.md](../041-copy-changes/research.md), which is about the core and where it belongs._ The desktop half adds only this: its folder listing (§3) reads only names, and a file that is new to the listing is opened only under 041's rules.

## §17 Compare with another copy (Clarification 7, way B)

**Decision (the owner's).** Build the screen now, as five short steps (spec FR-026). 041 FR-024's `compare_copy` and `apply_copy` are used as merged: the core copies the picked file beside the collection (`Scratch::beside`), opens it with the passphrase typed in the app's window, and lists the differences with no clean/conflict split, so every row is a choice. The scratch copy is an encrypted copy of the other collection, so it follows `plaintext-lifetime`: deleted with the core's secure delete when the dialog closes, on lock and when the app stops (it is registered with the session like other scratch files). The picked file comes from `choose_database_file`'s grant, so the page never names a path; the passphrase is typed only in the native window. Attack surface: a picked file is copied and opened, which *Open another database file…* and restore already do under the same rules; the entry for `linked-copies` gains it. The flow ends by offering `make_linked_copy`; retiring the other copy stays the person's own action (`remove_linked_copy`), since removing is irreversible (041 FR-031).

_Amended 2026-12-19: the code uses `compare_open` and `apply_open` over a copy it makes and opens itself (`.compare-<database id>-<hex>.hoplodex`, contents only, upgraded if its layout is older), outside the session's lock and as the tracked exchange, so a lock or sleep stops it; the file is picked through `choose_other_copy_file`'s grant._
