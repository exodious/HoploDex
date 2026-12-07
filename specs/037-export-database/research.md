# Research: Export Records to a New HoploDex Database

Decisions made while planning, with what was weighed. The owner's three answers
are in [spec.md](spec.md) (Clarifications); these are the engineering choices under them.

## 1. Reuse 032's copy, written the other way round

**Decision**: the records are copied by `services/import_db/apply.rs::run`, called with the new
database as the connection saved and the open database as the connection read. A new run mode,
`RunMode::Export`, saves like `Apply` and does not snap spellings.

**Why**: `run` already takes the database written and the database read as two connections, and
plans policies first, then firearms and accessories by mount depth, hosts first, through 031's
`compare_with` and `apply_with`: fields, photos, documents, mounts, scheduled coverage, locations,
all through the save rules and in one all-or-nothing savepoint (spec 032, research.md §5, §6).
Writing a second copier would repeat all of it.

**Why a mode and not a flag on `Apply`**: an import snaps a value that differs from a spelling already
there only in case or spacing (004 FR-026). An export into an empty database would snap each record to
whichever spelling came first, which changes values the user did not change (spec 037 FR-007). The
snap is skipped for `Export`.

`Export` differs from `Apply` in three more ways. It keeps a nickname that another firearm there already
has, since in a copy of one database that can only be a disposed firearm's (FR-007). Its line for an item
that arrives unmounted says the host was not among the records exported (FR-009). And it carries the stop
asked as each record is planned and before each of its photos and documents, so a lock doesn't wait for a
large collection or record (FR-013).

**Alternatives**: a second connection to a copy of the open database file (a raw file copy, then rewriting
it): rejected, it copies everything including what is out of scope and the settings (spec Q3).

## 2. The new database is made but never opened as the session's

**Decision**: `db::create_database` returns the connection; the export keeps it, fills it, clears the open
marker and drops it. `lifecycle::create` (which installs the connection as the open database and
closes the other) is not used.

**Why**: Q2 of the spec: exporting never switches, locks or closes the open database.

**Alternatives**: making it through `lifecycle::create` and switching back: rejected, a switch runs the open
database's close (backup, lock release) and asks for its passphrase again.

## 3. The passphrase dialog closes before the copy

**Decision**: inside the native dialog's callback only the empty database is made (cheap, and it checks the
passphrase against the same rules as Create); the dialog then closes and the copy runs with the page's progress
bar showing.

**Why**: a copy with photos and documents can take minutes; keeping the modal native dialog up, busy, would hide the
progress bar and any way to see what is happening. The callback is Create's own shape (`create_database_typed`).

**Alternatives**: copy inside the callback: rejected for that reason.

## 4. Storage locations are made first, with their identifiers

**Decision**: before the batch, the scope's locations are inserted with their `uid`, name, notes and dates
(`export_db::copy_locations`). The batch then finds each record's place by `uid` (`compare::location_here`),
as it does for any copy.

**Why**: 032 never creates a location (FR-021, "2 B+D"), because an import goes into a database that has its own. A new
database has none, so its records would lose their places (spec FR-007); the spreadsheet export already includes the
locations the scope uses.

## 5. Progress from the stop check

**Decision**: `run` asks its `cancel` closure twice per record (before planning it, and before saving it). The export's
closure counts those and reports half as the records done. The stop asked while the records are planned and
between a record's photos and documents is the one `RunMode::Export` carries, which counts nothing.

**Why**: no signature of `run` changes, so 032's callers and tests don't. Noted in the code as a `shortcut:`; a
progress argument is the upgrade if the call pattern changes.

## 6. Where the folder pick comes from

**Decision**: a scoped `choose_export_database_folder` holds the pick as `PickKind::DatabaseFolder` under the session;
`export_to_new_database` takes it by token and puts it back on failure.

**Why**: `choose_database_folder` is for when nothing is open (it holds under `SessionId::NONE`). The chooser's wording
("Choose a folder for the new database") and the folder rules, `Need::DatabaseFolder` (a Flatpak's grants), are the new
database's, which a spreadsheet's export folder doesn't have (`Need::WriteFolder`).

## 7. Free room, and an empty scope

**Decision**: the room checked is the open database file's length (`check_room_for_copy`, as a backup or restore does):
the copy can't be bigger. A scope with no firearm, accessory or policy is refused before the passphrase is asked.

**Why**: the first is the existing check; the second follows the spec's FR-018: an empty database is what Create makes.

## 8. Test levels, performance

Rust integration tests with real SQLCipher files (`tests/export_database_test.rs`) for everything the backend decides;
Vitest for the dialog; one E2E journey in `export-import.e2e.ts` (it shares that file's setup) for the real dialog, the
native passphrase queue and opening the result. Performance: the copy is 032's, which its budget test already covers
(`import_db_budget_test.rs`); the export adds one pass over the scope's ids and the location rows. A 10,000-record export is
not run per commit; the progress bar and the non-blocking window (FR-015) are what the spec promises.
