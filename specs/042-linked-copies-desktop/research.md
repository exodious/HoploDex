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

**Decision (the owner's answer to Clarification 8).** The page reports "a record form is open" (`set_record_form_open`, true on open and false on close) from the shared form and dialog shells that save records (FirearmForm, AccessoryForm, InsurancePolicyForm, the storage-location form, bulk edit, restore and import dialogs, the CoverageDialog and DisposeDialog: the list in `CLAUDE.md`'s UI consistency rule), through one hook so none of them differs. While it is true the cycle does not apply (it still reads, writes and shows the strip), and runs when it turns false. The flag is memory-only in the session; a lock clears it and an unlink keeps it. An explicit *Settle conflicts* (`settle_conflicts`) or a take from another copy (`apply_other_copy`) does not override it: both refuse with `OPERATION_IN_PROGRESS` while it is true, applying and losing nothing, and the person retries once the form is closed.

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

041 was decided and built without a research document. This section records the reasoning it rests on, for two desktops, so a later reader does not have to rebuild it. Where 041 already says a thing, this points to it. It records reasoning, not a new decision: the owner's decisions are 041's [Decisions](../041-copy-changes/spec.md#decisions). Where this text reconstructs what was weighed rather than reading it from a record, it says so.

### 16.1 Why a changes file beside the collection, not the whole file

- **A collection is mostly attachments.** Photos and documents are stored in the file exactly as given, with no resizing, so they are the bulk of it (the app's existing per-record photo and document limits). Measured with the app's own backend on generated data: a collection of 100 firearms with four 3 MB photos and one 500 KB document each is about 1.28 GB; the same 100 records without attachments are 0.7 MB, and each further record is about 2.3 KB. Attachments are about 96% of a typical large collection.
- **Sending the whole file each time is the cost of its size.** At 40 Mbps, 1.28 GB takes about four minutes to send, and every other copy then fetches it. A changes file for edits only is about 0.5 MB, and for three new photos about 10 MB: seconds, in proportion to what changed.
- **Many folder services send a replaced file in blocks, and a delete rewrites all of them.** Dropbox, for example, splits files into 4 MB blocks and uploads those the server lacks ([Dropbox engineering](https://dropbox.tech/infrastructure/streaming-file-synchronization)). An edit to one record changed about 8 of 307 blocks in the measured file, but every delete rewrote the whole file, because the app rebuilds the file after a delete so that deleted content is gone (the "deleting really removes data" rule). That rebuild took about 18 s and 1.3 GB of memory at 1.28 GB, so a delete would also send the whole file. How other folder services send a changed file is not documented, and was not measured here.
- **Two copies of one file cannot both be open.** The open marker and "open anyway" keep two computers from writing one file; they do not make it safe to share, and a sync service may keep both writers' versions as conflicted copies (§16.4). Giving each installation its own file, and exchanging only what changed, removes the shared-writer problem: that is 041's rule that a linked copy is never opened as the same file by another installation (041 FR-006).
- **What it costs, and 041 accepts:** a change is in another copy only when that copy applies it, so copies can differ for a while; a conflict is possible and is settled by a person per field group (041 FR-017, FR-018); and the folder holds files until every copy has confirmed them.
- **Considered and not chosen:** (a) whole file exchanged, with a three-way merge on open, which merges well but sends the same bytes; (b) a change log or tombstones inside the collection, which keeps deleted text longer than the "deleted is gone" rule allows and changes the schema of every collection; (c) attachments in separate files, which would change backups, restore, export, passphrase change and secure delete (the largest piece of work, and not needed for exchange). The reconstruction of (a) to (c) is from the measurements above.

041 records the format that followed in [Changes file layout](../041-copy-changes/spec.md) and the deletion rule in its secure-delete section.

### 16.2 Why signatures, and why Ed25519

- **What a signature is for.** The folder is writable by anyone who reaches it: a sync service, another program on the computer, a shared drive. A changes file must be refused unless a current copy wrote it, and refused before its database is opened (041 acceptance criteria). A key shared by every copy (a shared passphrase, or a MAC) cannot do it: a removed copy would still hold it, and any copy could write as any other. Each copy's own signing key can: removing a copy removes its public key from the others, and a file says which copy wrote it.
- **Why Ed25519.** Small keys and signatures (32 and 64 bytes), fast verification, deterministic signatures (RFC 8032) so no random number is needed at signing, and no parameters to choose. RSA has larger keys and signatures and more ways to misuse it; ECDSA needs a good random number per signature. A well-maintained Rust implementation with a permissive licence exists (041 Decision 5). No standard of the app's other crypto (SQLCipher) needs it, so the choice is the cost of one more library and not a conflict.
- **What it does not do.** A signature says who wrote a file, not that the copy is honest: a stolen copy still signs (041 threat model).

### 16.3 Why HPKE (RFC 9180), and the alternatives

- **The need.** The file's database is encrypted with a random key made for that file alone, so the folder never holds anything encrypted with the collection passphrase. Each current copy must be able to unlock that key and no one else, a copy added later must not unlock earlier files, and a removed copy must not unlock later ones. That is "encrypt one small key to each recipient's public key": public-key encryption, once per recipient (041 FR-040 and its Changes file layout).
- **Why HPKE.** [RFC 9180](https://rfc-editor.org/rfc/rfc9180) is a standard for exactly that: encrypt to a public key, bind the result to caller-supplied context (`info`), and authenticated modes exist. 041 uses the base mode with X25519, HKDF-SHA256 and ChaCha20-Poly1305, bound to `HoploDex file key v1`, the link, and the writer, number and id of the file, so a locked key cannot be moved to another file or link (041's file layout). The library choice (`hpke` 0.15.2) is in 041 Decision 5's table.
- **Weighed, as reconstructed:** (a) a key per link shared by all copies, which cannot shut a removed copy out of later files (rejected, §16.2); (b) the collection's passphrase, which each copy already holds, and which would tie every file to the passphrase and make a passphrase change break waiting files; (c) a hand-built X25519 plus AEAD scheme, which works but is the kind of construction the project should not invent when a standard exists; (d) `age` or a sealed-box library, which are fine but less flexible about binding to context. None of these changes the result for the user; the reasons are the ones above.
- **Not audited.** 041 records that neither library version has had an independent audit.

### 16.4 How shared cloud folders deliver files, and conflict files

041 depends on this only for these properties, and tests none of it against a real service:

- **A file may appear partly written.** A service may show a name before its bytes are all there, so 041 writes under a temporary name in the same folder and renames, and readers take only finished names and refuse a damaged one (041 FR-012).
- **A name that exists may be changed or duplicated by the service.** When two computers write the same name, services keep both: Dropbox adds "conflicted copy" with a user name and date ([Dropbox](https://help.dropbox.com/organize/conflicted-copy)); iCloud Drive appends a number to the name ([Apple TN2336](https://developer.apple.com/library/content/technotes/tn2336/_index.html)). So 041 never reuses a name and never changes a file after it is renamed (041 FR-012); a conflict file's name does not match the finished form and is ignored.
- **A delete does not stay deleted.** Services keep old versions and a trash for a while, as they do for rotated backups; 041's secure delete is best effort and says so.
- **The desktop half adds:** the folder listing of §3 reads only names, and a file that is new to the listing is opened only under 041's rules.

Not measured: how each service sends a changed or renamed file, and how long one takes to arrive. The quiet stretch and the listing interval (Clarification 3) are set with that uncertainty in mind.

## §17 Compare with another copy (Clarification 7, way B)

**Decision (the owner's).** Build the screen now, as five short steps (spec FR-026). 041 FR-024's `compare_copy` and `apply_copy` are used as merged: the core copies the picked file beside the collection (`Scratch::beside`), opens it with the passphrase typed in the app's window, and lists the differences with no clean/conflict split, so every row is a choice. The scratch copy is an encrypted copy of the other collection, so it follows `plaintext-lifetime`: deleted with the core's secure delete when the dialog closes, on lock and when the app stops (it is registered with the session like other scratch files). The picked file comes from `choose_database_file`'s grant, so the page never names a path; the passphrase is typed only in the native window. Attack surface: a picked file is copied and opened, which *Open another database file…* and restore already do under the same rules; the entry for `linked-copies` gains it. The flow ends by offering `make_linked_copy`; retiring the other copy stays the person's own action (`remove_linked_copy`), since removing is irreversible (041 FR-031).
