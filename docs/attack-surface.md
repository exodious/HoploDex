# HoploDex attack surface

This is the one definition of the application's attack surface (constitution, "Development Workflow & Quality Gates").
The release security review reads it at the release commit, and a per-pull-request AI review reads it with the diff.
Each entry says what to review for one surface:

- **Code:** the files to read, as backticked paths or globs from the
  repository root (`*` matches within a folder, `**` across folders). A note in
  parentheses says what in a path matters, and holds no path.
- **Ask:** the questions the review must answer.
- **Accepted:** residual risks the project has accepted, which the review reassesses,
  each linked to where it was accepted.
- **Rerun:** checks the review can't make by reading, run again before a release.

Rules for the list:

1. **The list never carries an open finding.**
   What a review finds goes to code scanning,
   or to a private security advisory when it is in code a supported version (`SECURITY.md`) contains.
   An entry names what to review, never an unfixed weakness: "X lacks Y" is a finding, not an **Ask**.
2. **A risk enters Accepted only once it has been accepted**, with a link to where that was recorded:
   a feature's `research.md` section, or a code scanning alert dismissed with its reason.
3. **Surface ids are permanent.**
   The id is the heading's first word (`ipc-commands`).
   Code scanning alert rule ids start with it, so an id is never renamed or reused: change the title instead.
   A surface is removed only when the code it describes is gone, with the reason in the pull request.
4. **A pull request that adds, changes or removes surface updates this file in the same pull request:** a new entry,
   or a new **Code** path, **Ask** question or **Accepted** risk in an existing one,
   and fixes for paths it renamed or removed.

`scripts/attack-surface.mjs` (run by `npm test`) fails when a **Code** path or glob matches nothing,
when a production file (the backend, its build and configuration, the workflows,
the Flatpak and the build scripts) is claimed by no entry, `not-surface` included,
or when a command in `UNSCOPED_COMMANDS` or a Cargo feature is named nowhere here.
It can't see new surface inside a file an entry already claims, such as a new argument or parser:
the per-PR review and the maintainer's review catch that.

## Threat model

- A compromised main web view.
- Hostile files the user attaches: documents (office files, spreadsheets, PDFs, TIFFs, text) and photos.
  An attachment stays hostile after it is stored, each time the app reads, previews, opens or exports it again.
- Files in linked copies' exchange folder (041), written by anyone who can reach the folder,
  and swapped or planted at any moment, between one open of a file and the next included.
- Other local processes running as the same user, where the app claims to resist them:
  wherever an entry's **Ask** names another process, a file, folder or link it could plant, or an environment variable,
  argument or launcher it could set (for example the WebDriver, which only an `e2e` build carries;
  the helpers' command lines and Windows profiles; the macOS keychain's check of the app's signature;
  the troubleshooting log's file; the Flatpak's sandbox).
  Elsewhere, what such a process can already do as the user is no finding.
- Anything that can change what ships: CI, the build and dev servers.

Out of scope, by the owner's decision (2026-11-23), whatever surface a review covers:

- **A crafted database.**
  A `.hoplodex` database and its backups are private to the user, and never shared or passed around:
  each one HoploDex opens is one it wrote, for this user.
  The review treats its schema and contents as what HoploDex itself would write (made by its migrations,
  with values the commands and imports of any released HoploDex admitted),
  and raises no finding that needs a database or backup someone else built or altered.
  A database that is damaged, from an older or newer released HoploDex, or the user's own from another computer,
  or kept on a network share, USB stick or synced folder, is still the user's own:
  the review checks that the app refuses it or handles it without losing data, crashing or hanging,
  and a fault there is an ordinary GitHub issue, not a code scanning finding.
  Damage is what happens without anyone choosing the bytes (a torn or partial write, a full disk,
  a truncated or interrupted copy, a sync conflict, an older schema);
  a fault that needs chosen bytes needs a crafted database.
  Values a compromised web view or an attached file can store through the app's own commands (any field's text, a draft,
  a file's name, a photo's or document's bytes) stay in scope, with the attacker who stored them.
- **A changes file signed by a copy the user accepted** (041).
  Its database is that copy's own, like a crafted database: the review raises no finding that needs a file crafted
  with a current copy's keys. What anyone else who reaches the folder can do stays in scope (`linked-copies`).
- **A crafted spreadsheet.**
  A spreadsheet the user imports is their own data:
  one from their own inventory, HoploDex's template, or an export they are bringing back.
  The review raises no finding that needs a spreadsheet someone built to attack the import,
  or a compromised computer or spreadsheet tool that wrote it.
  How the import handles a malformed, mistyped,
  oversized or stale one (an export from another database or an earlier version) is reviewed for integrity:
  a clear error, no change to the existing collection unless the import succeeds, and no hang the user can't cancel.
  A spreadsheet kept on a network share, USB stick or synced folder is still the user's own,
  and a fault in how the import handles one is an ordinary GitHub issue, not a code scanning finding.
  A spreadsheet attached as a document is an attachment, not an import, and stays hostile.
  What an export writes stays in scope wherever its contents came from a compromised web view or an attached file's name.
- **A crafted `machine.json`, config folder or scratch folder.**
  Writing or altering one needs a compromised machine, so the review raises no finding that needs a `machine.json`,
  config folder or scratch folder someone else wrote or altered, except where an entry's **Ask** names a file,
  folder or link another process running as the user could plant there (the troubleshooting log's, for one).
  What the page can put in `machine.json`, and one an older or newer HoploDex wrote or left damaged,
  stay in scope (`database-files`).
- **A helper hijacked from outside the app.**
  The confined helpers (`--import-helper`, `--render-helper`) parse files so that the app doesn't,
  and the review checks that the parsing stays there.
  The review raises no finding that needs a helper or the sandbox probe
  (`--webkit-sandbox-probe`) hijacked from outside the app, by code put there other than through a file the app gave it,
  which needs a compromised machine.
  A render helper a hostile attachment takes over (its TIFF parser) stays in scope as far as its confinement:
  memory corruption or code running there is medium while the confinement holds and high where it would not contain it,
  and a change that weakens the confinement is medium (`helpers`).
  Also in scope: what the render helper relays (page sizes, pixels, a failure reason),
  held to `read_frame`'s limits and the app's own checks;
  what a hostile attachment makes it use, hang on or leave behind;
  and steering a helper or the probe from outside, through its arguments,
  its environment or anything that can start one.
  The `--import-helper` parses only the user's own spreadsheets (A crafted spreadsheet),
  so what its parser does is integrity.
  The PDF surface's web view is not a helper: a hostile PDF that runs code there stays in scope (`document-preview`).

A finding is in scope only when one of the attackers above can reach it without any of these.
A fault in how the app handles the user's own files (a damaged, older-version or other-computer database,
a malformed import) is integrity: the review notes it for an ordinary GitHub issue, never a code scanning finding.

## ipc-commands: what the web view can call

- **Code:** `src-tauri/src/main.rs` (`generate_handler!`); `src-tauri/core/src/lib.rs`; `src-tauri/src/lib.rs`; `src-tauri/src/ipc.rs` (`ScopedSession`'s `CommandArg`, which refuses a stale session, and `AppEvents`); `src-tauri/src/commands_list.rs` (`COMMANDS`, `UNSCOPED_COMMANDS`); `src-tauri/build.rs` (the ACL manifest, generated into `permissions/`); `src-tauri/capabilities/**`; `src-tauri/core/src/commands/**`; `src-tauri/src/commands/**`; `src-tauri/core/src/models/**`; `src-tauri/core/src/session/scoped.rs`; `src-tauri/core/src/session/operations.rs`; `src-tauri/core/src/services/mod.rs`; `src-tauri/src/services/mod.rs`; `src-tauri/core/src/services/cartridges/**`; `src-tauri/core/src/services/disk_space.rs`; `src-tauri/core/src/services/entry_text.rs`; `src-tauri/core/src/services/insurance_status.rs`; `src-tauri/core/src/services/mounts.rs`; `src-tauri/core/src/services/registration.rs`; `src-tauri/core/src/services/review_dates.rs`; `src-tauri/core/src/services/storage_locations.rs`; `src-tauri/core/src/services/valuation.rs`; `src/services/tauriClient.ts`; `src-tauri/tests/acl_manifest_test.rs`; `src-tauri/tests/session_scope_test.rs`
- **Ask:**
  - The linked-copies commands (042, all scoped except `move_linked_copy_here`): do they take only `token`s from the `choose_*` picks,
    enums (`Answer`, `Choice`) and ids, never a path; does a `choices` map have to name every row `ExchangeState` holds
    (`expand`, `apply_other_copy`, which also refuses rows that changed since they were listed, answering with the rows as they are);
    do `link:status`, `collection:changed` and `compare:ended` carry only a status, a count and a reason?
  - Do the three command lists (`generate_handler!`, `COMMANDS`, the capabilities) agree,
    and does every `allow-<command>` belong only to the `main` web view, never the PDF surface?
    Of Tauri's own permissions, does the capability grant only `core:event:allow-listen` and `core:event:allow-unlisten`
    (any event the backend or Tauri sends, file drops included),
    `core:window:allow-set-title` (a compromised page can set the main window's title to anything),
    and `core:window:allow-set-fullscreen` and `core:window:allow-is-fullscreen` (030, the slideshow's full screen:
    a compromised page can put the main window into full screen, and keep putting it back,
    covering the rest of the screen with what it draws), with no plugin's default set,
    no `dialog:` permission and none for the opener plugin?
    Is `core:event:allow-emit` granted only by an `e2e` build's `e2e-emit` capability (`main.rs`),
    so a shipped page can't send itself events that pass for the backend's or Tauri's (a quit request, a drop)?
  - For every command: is each argument checked in Rust (length, range, enum,
    an id belonging to the open session) as if the web view were hostile?
    The document commands' `owner` is a `DocumentOwner` (`{ kind: "firearm" | "accessory" | "policy", id }`, 019):
    is any other kind refused in deserialization, is a document added only to an owner that exists in its own table,
    and can a policy reach nothing that takes a `RecordRef` (mounts, lists, links, photos, history)?
  - Is `UNSCOPED_COMMANDS` minimal?
    It holds `get_chooser_state`, `create_database`, `choose_database_folder`, `choose_database_file`, `open_database`,
    `upgrade_database`, `choose_upgrade_backup_folder`, `cancel_upgrade`, `remove_recent_database`, `locate_database`,
    `get_database_status`, `quit_application`, `quit_listener_ready`, `note_activity`, `set_idle_paused`, `skip_backup`,
    `cancel_import`, `get_document_opening`, `set_document_opening`, `get_troubleshooting_log`,
    `set_troubleshooting_log`, `show_troubleshooting_log`, `open_project_page`, `set_appearance`, `zoom`, `restore_backup`,
    `check_backup`, `drop_backup_check`, `list_backups`, `forget_saved_passphrase` and `move_linked_copy_here` (042: it acts with nothing open, so it names no session, and takes a path only from the recent list or a `choose_database_file` pick, as `open_database` does).
    Does `quit_listener_ready` only ever raise the flag that says the page listens for a quit,
    which `request_quit` acts on only while no database is open?
    Does `drop_backup_check` only ever drop a held check, by its id,
    and does `restore_backup` restore only the backup its `checkId` held, into the target that check was for?
    Do the ones that can act on the open database (`restore_backup`, `list_backups`, `check_backup`,
    `forget_saved_passphrase`) check `session::scoped::Target` themselves?
  - Can `set_document_opening` (unscoped) turn on opening without asking without `services::consent`'s native dialog?
  - The scoped `choose_exchange_folder`, `choose_link_destination_folder` and `choose_other_copy_file` (042),
    `choose_import_files`, `choose_export_folder`, `choose_backup_folder`,
    `choose_restore_backup_file` (031), `choose_import_database_file` (032) and `choose_export_database_folder` (037),
    the unscoped `choose_database_folder` and `choose_database_file` (nothing open) and `choose_upgrade_backup_folder`
    (an `awaitingId`) take no input but that id and open the OS's chooser from Rust on a blocking thread each time the page calls them.
    Can a compromised page stack choosers or tie up the blocking pool by calling them repeatedly?
    Can it choose any of the chooser's words or its filter?
    Is every answer refused, and nothing held,
    when what it was asked for has gone by the time the chooser closes (`choose`'s second `still_for`:
    the session, nothing open, the waiting database)?
    Is a token from `db::random_hex`, bound to its session (`SessionId::NONE` with nothing open,
    the `awaitingId` for the upgrade) and `PickKind` (`BackupFile`, `ImportDatabase`, `ExchangeFolder`, `CopyFolder` and `OtherCopy` included)?
  - Does `set_appearance` (unscoped) take only its two enums
    (a color mode and the collection's layout) and the slideshow's two options (030:
    a time of 5, 8, 15 or 30 seconds, and a boolean), write nothing but those to `machine.json`, and touch no database?
    What the page reads back is only what Rust hands it at start (`window.__HOPLODEX_APPEARANCE__`, `main.rs`).
  - Does `update_lock_settings` (043, scoped) take only an idle time, one of `IDLE_MINUTES` (1, 2, 5, 10, 15, 30),
    and a boolean, refuse any other time with a field error, write only `lock` to `machine.json`, and not write the database?
    Can a `machine.json` that holds anything else for `lock` make the idle lock never lock (it reads as absent, so the defaults apply)?
  - Does `update_passphrase_period` (044, scoped) take only `null` or one of `PASSPHRASE_PERIOD_DAYS` (1, 3, 7, 14, 30),
    refuse any other number with a field error, write only `passphrasePeriod` and the recent entries' `passphraseSavedAt`
    to `machine.json`, and not write the database? It takes no passphrase, so the page can lengthen or turn off the period.
  - Does `zoom` (033, unscoped) take only `in`, `out` or `reset`, set only the `main` web view's zoom,
    and only to one of `Zoom::STEPS` (100% to 200%), write nothing but `zoom` to `machine.json`, and touch no database?
  - Does `list_photo_refs` (030, scoped) return only each photo's id and owner, reading no image, name or other column?
  - The troubleshooting log's three commands (unscoped) are `logging`'s.
  - Do `mark_verified` and `restore_verified` (023) refuse an empty list or one over `review::MAX_RECORDS`,
    check every record is in the open session's database before changing any, change only `verified_on`,
    and check each day `restore_verified` puts back as a form's date is (no future day, `YYYY-MM-DD`),
    so a compromised page can do no more with them than with the forms?
    Does `confirm_value` change only `value_updated_on`, and only on an active record with a value?
    Does `restore_value_date` (036), `confirm_value`'s Undo, change only `value_updated_on` of one record in the open database,
    check its day as a form's date is (no future day, `YYYY-MM-DD`) and refuse a day for a record with no estimated value,
    so a compromised page can do no more with it than with the form?
    Does `update_photo_settings` (040) take only the two answers, each one of its enum's values or absent,
    and can the web view add a photo while either is unset (`add_photo` and `add_photo_from_path` refuse
    with `PHOTO_STORAGE_UNDECIDED`)? It can set them, as it can the other settings.
    Does `update_review_settings` take only its two periods, each one of `review_dates::PERIOD_MONTHS`' six,
    and change nothing else?
  - Do the storage location commands (029) check every argument in Rust:
    a name (one line, at most 200 characters, not the lists' "No storage location"), notes at most 4,000 characters,
    an id that exists, and `move_to_storage_location`'s and `restore_storage_locations`' lists of 1 to `review::MAX_RECORDS` records,
    each checked to exist before any is changed?
    Does a move write only `storage_location_id`, leave out a disposed record and a mounted one whose host isn't moving,
    and give what is mounted below a moved record its location?
    Does `delete_storage_location` refuse while a policy lists the location alone,
    and otherwise delete only after every record there has moved, in one transaction?
    Is no location name or note ever put in a log line?
  - Do the bulk edit commands (035: `preview_bulk_edit`, `apply_bulk_edit`, `restore_bulk_edit`, all scoped) check every argument in Rust:
    a list of 1 to `review::MAX_RECORDS` records, each checked to exist before any is changed,
    and a list of fields of a closed set of 14, each named at most once, with an unknown field or a value of the wrong type refused when the request is read?
    Does each value get the edit form's checks (`check_firearm_save`, `check_accessory_save`: lengths, dates, the type's fields, the action list, identity),
    does a write set only the ticked columns, what a changed Type clears (an Action the new type doesn't use or allow,
    a Barrel length or Capacity it doesn't use) and `updated_at`,
    and does `restore_bulk_edit` write only columns of that closed set back, to records it has checked exist and that are named once, after the same form checks on the values the page sends, so that a compromised page can do no more with it than with the forms?
    Does `preview_bulk_edit` write nothing, since it runs the same pass in a savepoint it rolls back?
    Is no value, name or count ever put in a log line?
  - Are the restore commands of 031 (`choose_restore_backup_file`, `open_restore_source`, `close_restore_sources`,
    `list_restore_deleted`, `compare_restore`, `get_restore_thumbnail`, `apply_restore`) all scoped,
    none in `UNSCOPED_COMMANDS`, each acting only in the session the request names?
    Does `open_restore_source` take a path only from a file directly in the database's own backup folder
    (`chosen.parent()` is that folder,
    whether or not `list_backups` listed it) or from the user's own pick (`PickKind::BackupFile`,
    taken once and put back on a failure), never an arbitrary path from the page?
    Does no restore command return, store or keep a passphrase or a record's hidden identifier,
    a storage location's included (029:
    a record in a backup is named by its row in that backup, and a location is matched by its uid inside the backend,
    never by the backup's integer id, so a deleted or reused id can't put a record or policy in another place;
    and `apply_restore` recomputes the comparison and refuses a key it did not just produce,
    and a replacing restore without `confirmed`)?
  - Are the import commands of 032 (`choose_import_database_file`, `open_import_source`, `list_import_records`,
    `check_import`, `apply_import`;
    closing sources is 031's `close_restore_sources`) all scoped, none in `UNSCOPED_COMMANDS`,
    each acting only in the session the request names, so that a lock, close or switch leaves no source, list,
    check or apply behind?
    Does `list_import_records` take its `limit` and `kind` as the page gives them and read no photo or document bytes;
    does `check_import` write nothing (it runs the apply's code in a savepoint it rolls back,
    through `Session::trial_open`, which leaves the saved version alone), and do every lock, sleep and shutdown
    stop it (the operation `CheckImport`) rather than wait for it;
    and does `apply_import` recompute the check, refuse an unanswered policy question,
    a refusal in the check (changing nothing, naming the record) and a replacement without `confirmed`,
    and name every record by its row in the source, never by an identifier the page chose?
  - Are the export commands of 037 (`choose_export_database_folder`, `export_to_new_database`;
    `src-tauri/src/commands/export_database.rs`) scoped, none in `UNSCOPED_COMMANDS`,
    each acting only in the session the request names?
    Does `export_to_new_database` write one new file, `<folder>/<name>.hoplodex` in the folder the user picked,
    only where nothing is (`db::create_database` claims the path first, so an existing file or link is never opened or written),
    never install it as the open database or touch the open one beyond reading it,
    and remove it, with what SQLite keeps beside it, on any refusal, failure, cancel, lock, close, switch, sleep, quit or shutdown
    (overwritten first; as the app exits, only each file's first chunk)?
    Is the new passphrase chosen only in the native dialog (never passed from the page, logged or kept),
    and the export's records those `export_records` holds, never ids the page chose?
  - Can a source be used by the other feature's commands? 031's and 032's sources are held together
    (`open.restore_sources`) and every command finds one by its `sourceId` alone;
    its origin (`RestoreSource::origin`,
    `src-tauri/core/src/services/restore/source.rs`) is reported to the page, not checked.
    So `apply_restore`, `compare_restore`,
    `list_restore_deleted` and `get_restore_thumbnail` (`src-tauri/core/src/commands/restore.rs`, `ops`) take an import source too,
    which was opened with no database id to match,
    and `check_import` and `apply_import` (`src-tauri/core/src/commands/import_database.rs`, `ops`) take a backup source.
    Does either route let a page skip what the other feature enforces:
    `RESTORE_NOT_THIS_DATABASE`, the import's policy questions and refusals, or `apply_restore`'s confirmation?
  - Can `confirmedWarnings` skip a check that protects data?
    (`LOCATION_OUT_OF_REACH` must never be overridable.)
  - Do errors forward only `CommandError` codes and never a raw database error (`CommandError::from_db`)?
  - Regression: #64 (import conflicts bound to the database that made them).

## webview-config: CSP, navigation and browser controls

- **Code:** `src-tauri/tauri.conf.json` (`app.security.csp`, `app.security.devCsp`); `src-tauri/tests/csp_test.rs`; `src-tauri/src/main.rs` (the main window, built in `setup()`); `src-tauri/src/app_menu.rs`; `src-tauri/src/services/main_navigation.rs` (`web_view_configuration`, `link_preconnect_off`); `src-tauri/src/services/preview/availability.rs` (`webkit_switches::peer_connection_off`, `webkit_switches::link_preconnect_off`); `src-tauri/src/services/crash_reports.rs` (`web_view_environment`, `main_browser_args`, `main_proxy`, `proxy_args`, `WRY_DEFAULT_ARGS`); `src-tauri/core/src/services/preview/tripwire.rs`; `src-tauri/src/window_controls/**`; `src/features/app/browserControls.ts`; `src/features/app/zoomKeys.ts`; `src-tauri/src/pinch.rs`; `src-tauri/src/commands/appearance.rs` (`zoom`, `step_zoom`, `set_main_zoom`); `src-tauri/core/src/commands/project_pages.rs`; `src-tauri/src/commands/project_pages.rs`; `src/features/app/AboutDialog.tsx` (`ProjectLink`); `src/main.tsx`; `src/features/app/appearance.ts`; `src/components/TextField.tsx`; `src/components/TextArea.tsx`; `src-tauri/examples/window_controls_check.rs`; `scripts/window-controls-check.sh`; `scripts/macos/window-controls-check.sh`; `scripts/windows/window-controls-check.ps1`
- **Ask:**
  - Is there no `unsafe-inline` or `unsafe-eval` for scripts?
    Is `img-src` held to `'self' data: blob:`, with no `asset:` or `http://asset.localhost`,
    while the asset protocol is off (no `assetProtocol`, no `protocol-asset` feature, no `convertFileSrc`)?
  - `devCsp` allows `'unsafe-inline'` scripts,
    which `tauri dev`'s Vite server needs (`@vitejs/plugin-react` injects its refresh preamble inline).
    Tauri applies `devCsp` only to a build without its `custom-protocol` (one that loads the page from `devUrl`):
    does every build that bundles the page, shipped or E2E, get `csp` instead?
  - Can any top-level navigation or new window leave the app's origin (#73)?
    Does Windows' filter act only on document requests, so IPC works and nothing else loads?
  - About's two links (#256): does a click leave the window where it is,
    and is `open_project_page` (unscoped) the only way the page reaches the OS's handler for web addresses?
    It takes a `ProjectPage` name, never an address,
    and each name maps to one fixed `https://github.com/exodious/HoploDex` address with no query,
    fragment or anything about the user, the machine, the collection, the version or the build.
    `Opener::open_url` takes no other caller.
    Inside a Flatpak it goes through `OpenURI.OpenURI` (`portal_open_uri`);
    elsewhere through the same launcher as an opened document, or `tauri-plugin-opener`'s `open_url` on Windows.
  - In release builds, are dev tools, reload, history, print, save, find and view-source off,
    and is only the context-menu allowlist left?
  - Can the main window send nothing over WebRTC, which neither the CSP nor any navigation filter governs
    (001 FR-021, SC-008)? WebKitGTK has it off; on macOS `main_navigation::web_view_configuration` turns it off
    before the web view exists and keeps the data store non-persistent;
    on Windows, where it can't be removed, `main_browser_args` leaves it no route
    (a proxy that answers nothing, on a port of the app's own, with loopback sent to it,
    no UDP around the proxy, no name resolution, with the dev server excepted only in a development run)?
    Does the app hold that port for the whole run (`crash_reports::main_proxy`), so no other program can listen there
    (`127.0.0.1:9` only if none can be bound, and in an `e2e` build, where the #73 spec listens)?
    `e2e/specs/browser-controls.e2e.ts` stands in loopback listeners for a STUN server, a TURN server and a peer.
  - Does the main window connect nowhere for a `<link rel="preconnect">`, which WebKit acts on despite the CSP,
    whether the link is added by script, is in markup or comes in a `Link` header?
    On macOS `main_navigation::web_view_configuration` turns WebKit's `LinkPreconnect` feature off
    (`webkit_switches::link_preconnect_off`) before the web view exists;
    on Linux `main_navigation::link_preconnect_off`, called from `setup()` right after the window is built,
    finds the feature by its identifier in WebKitGTK's feature list and turns it off, reading it back,
    with the functions (WebKitGTK 2.42 and later) looked up by name at run time, so no newer WebKitGTK is required.
    WebView2 doesn't act on a preconnect.
    Does `e2e/specs/browser-controls.e2e.ts` listen on loopback and expect no connection,
    so a WebKit that renames the feature fails the test?
    (`dns-prefetch` does nothing and `LinkPreconnectEarlyHints` isn't script-reachable.)
  - Does `src/` have no HTML sink (`dangerouslySetInnerHTML`, `innerHTML`, `eval`, `new Function`) outside tests?
    Is everything the page shows from a database (what the page, an import or an attachment stored),
    an attached file's name or `notices.json` (its `program` block, the build's commit, included) rendered as text?
  - Does the main window refuse every download (`on_download` answering false,
    code scanning alert `webview-config/cwe-1188`),
    so a page's `<a download>` writes nothing to Downloads on macOS and Windows,
    where a download skips the navigation handler?
    `e2e/specs/browser-controls.e2e.ts` checks a blob download saves nothing.
  - Is WebView2's general autofill off for the main window (`general_autofill_enabled(false)` in `main.rs`),
    and does every text field of the page (`TextField`, `TextArea` and the others) ask for `autocomplete="off"` as well?
  - Are Tauri's own zoom hotkeys off (no `zoom_hotkeys_enabled` in `main.rs`, which also keeps WebView2's zoom control
    and pinch zoom off), and does the capability grant no `core:webview:allow-set-webview-zoom`,
    so the page's only zoom is the `zoom` command's steps (033)?
    Do `zoomKeys.ts` and the macOS View menu's zoom items (`app_menu.rs`) do nothing but step it?
  - Is a trackpad pinch kept only where the zoom's reset returns it to 1× (`pinch.rs`, 033 FR-011):
    on Linux only with WebKitGTK's `webkit_web_view_set_magnification`, found by name, and otherwise off;
    on macOS `allowsMagnification` on and `magnification` set to 1;
    on Windows WebView2's `IsPinchZoomEnabled` on and the DevTools protocol's `Emulation.setPageScaleFactor`
    called with a fixed method name and a scale of 1 (reset) or, in E2E builds only, the scale a spec asks for?
    Is `step_zoom`'s reset the only caller of `pinch::reset`, and does the page have no way to call the protocol
    (the capability grants no `core:webview` permission, and `CallDevToolsProtocolMethod` takes no page text)?
    The page can't magnify or reset anything itself; the `e2e-pinch` listener that pinches is E2E-only.
  - Does the wheel zoom (`zoomKeys.ts`, 033 FR-012) only send the `zoom` command's three directions,
    taking a wheel only while Ctrl (⌘ on macOS) is really held?
  - On Windows, the main window's WebView2 environment is HoploDex's own (`crash_reports::web_view_environment`):
    is it the one the main window actually uses, with its own data folder,
    and are its browser arguments (`main_browser_args`) only wry's defaults, the autoplay policy
    and the no-network switches above, with nothing that loosens the web view (a debugging port, a switch that turns off a protection)?
- **Accepted** ([008 research.md §22](../specs/008-hardening-batch/research.md)):
  - macOS's menu hook may miss items AppKit adds later (Writing Tools, Services).
  - macOS's context-menu AutoFill item, which AppKit adds, is kept (owner's decision).
    It is not WebView2's general autofill, which is off.
  - Look-ups without a menu are verified only by manual check M1.
  - On Linux and Windows, only the page's guard stops the mouse's side buttons.
  - Linux's `Custom` spelling items are unverified.
  - On a macOS WebKit without the WebRTC switch, the main window warns and still opens, with WebRTC on
    (owner's decision, [007 research.md §6](../specs/007-document-preview/research.md)).
  - Likewise for the `LinkPreconnect` switch, on a macOS WebKit or a WebKitGTK before 2.42 that lacks it:
    the main window warns and still opens, with preconnect on, and the E2E spec fails there.
- **Rerun:** the window controls check on each OS.

## paths: filesystem locations from the web view

- **Code:** `src-tauri/core/src/commands/databases.rs`; `src-tauri/src/commands/databases.rs`; `src-tauri/core/src/commands/backups.rs`; `src-tauri/src/commands/backups.rs`; `src-tauri/core/src/commands/restore.rs`; `src-tauri/src/commands/restore.rs`; `src-tauri/core/src/commands/import_database.rs`; `src-tauri/src/commands/import_database.rs`; `src-tauri/core/src/commands/export_database.rs`; `src-tauri/src/commands/export_database.rs`; `src-tauri/core/src/commands/import_export.rs`; `src-tauri/src/commands/import_export.rs`; `src-tauri/core/src/commands/photos.rs`; `src-tauri/src/commands/photos.rs`; `src-tauri/core/src/commands/documents.rs`; `src-tauri/src/commands/documents.rs`; `src-tauri/core/src/services/scratch.rs`; `src-tauri/core/src/services/file_swap.rs`; `src-tauri/core/src/services/backups.rs`; `src-tauri/core/src/services/attachments.rs`; `src-tauri/core/src/services/machine_settings.rs` (`listed_entry`, `may_be_page_named`); `src-tauri/core/src/services/sandbox.rs`; `src-tauri/src/app_dirs.rs`; `src-tauri/core/src/session/grants.rs`; `src-tauri/core/src/session/mod.rs` (`record_drop`, `take_drop`, `hold_drops`, `renew_drops`, `hold_pick`, `take_pick`, `take_pick_at`, `put_back_pick`, `is_awaiting`, `forget_open`, `forget_open_if`); `src-tauri/core/src/services/chooser.rs`; `src-tauri/src/services/chooser.rs`; `src-tauri/core/src/services/consent.rs` (`ConsentRequest::NetworkExport`); `src-tauri/src/services/consent.rs` (`DialogConsent`); `src-tauri/src/drops/**`; `src-tauri/src/main.rs` (`drops::register`, `drops::refuse_app_drags`); `src-tauri/examples/drop_check.rs`; `src-tauri/examples/app_drop_check.rs`; `src-tauri/examples/drag_source.swift`; `src-tauri/examples/drag_source.ps1`; `src-tauri/examples/explorer_source.ps1`; `scripts/drop-check.sh`; `scripts/macos/drop-check.sh`; `scripts/windows/drop-check.ps1`; `src/features/media/useFileDrop.ts`; `src/features/import-export/ImportDialog.tsx`; `src/features/import-export/ImportDatabaseList.tsx`; `src/features/import-export/ImportSelection.tsx`; `src/features/import-export/ImportPolicies.tsx`; `src/features/import-export/importDatabaseService.ts`; `src/features/import-export/ExportDialog.tsx`; `src/features/import-export/BlankSpreadsheetDialog.tsx`; `src/features/import-export/ChosenPathField.tsx`; `src/features/databases/CreateDatabaseDialog.tsx`; `src/features/databases/DatabaseSettingsDialog.tsx`; `src/features/databases/UpgradeDialogs.tsx`; `src/features/databases/RestoreBackupDialog.tsx`; `src/features/databases/DatabaseChooser.tsx`; `src-tauri/core/src/services/disk_space.rs` (`is_on_network`); `src-tauri/tests/chosen_paths_test.rs`; `src-tauri/tests/page_paths_test.rs`; `src-tauri/core/src/commands/linked_copies.rs`; `src-tauri/src/commands/linked_copies.rs`
- **Ask:**
  - Does "Choose a database file…" in the Import dialog (032,
    `choose_import_database_file`) open the OS's chooser from Rust
    (`PickKind::ImportDatabase`) and hold the pick under the session and its kind,
    so `open_import_source` reads no file but one in this computer's recent list
    (which `locate_database` can re-point only at a file the user picked;
    a re-located entry's saved passphrase isn't tried until it has opened at its new path) or the user's own pick,
    taken once and put back after a refused open, and is a pick of another session or kind,
    or any other path, `NOT_FOUND`?
  - Does the Export dialog's "Choose a folder…" for a new database (037, `choose_export_database_folder`)
    open the OS's chooser from Rust (`PickKind::DatabaseFolder`, held under the session) so
    `export_to_new_database` writes only into that folder, a pick of another session or kind is refused,
    the folder is checked as a new database's is (`reachable_new_database`, so a Flatpak's reach applies),
    and the pick is used up by an export that finishes and put back by one that doesn't?
  - Does "Choose another backup file…" (031,
    `choose_restore_backup_file`) open the OS's chooser from Rust and hold the pick under the session and its kind,
    so `open_restore_source` reads no file the page names that isn't directly in the database's backup folder or the user's own pick,
    and is a pick of another session or kind refused?
  - `add_photo_from_path` and `add_document_from_path` read only a path the main web view's native `DragDrop` event
    (`on_webview_event`, `drops::record`) recorded in `session::grants` for the open session,
    at most two minutes before, once (an add refused for an unanswered photo question holds every drop then fresh
    in the session, a document's included, and the `update_photo_settings` that completes both answers renews
    the held ones for two more minutes, once, 040; can any other call renew or keep one usable?);
    `import_collection`, `export_collection` and `save_import_template` take only tokens for what the user picked in the chooser Rust opened
    (`choose_import_files`, `choose_export_folder`), held for the session and used up by an import,
    export or saved blank spreadsheet that finishes, or by an import that fails or is stopped after saving rows;
    `create_database`, `update_backup_settings` and `upgrade_database` take only tokens from `choose_database_folder`,
    `choose_backup_folder` and `choose_upgrade_backup_folder` for the folders they write (or, without one,
    the suggested folder Rust computes, the saved location, the stored backup location).
    Can the page get a path into that store any other way (an event it emits, outside the `e2e` build's listener;
    a token it guesses), use an entry in another session or twice, or learn from the refusal whether a file exists?
    Is every entry gone when the session ends (`Session::forget_open_if` with the slot held, or `forget_open` for a caller that holds it), and does a database installed meanwhile keep its own state,
    and is one held under `SessionId::NONE` or an `awaitingId` gone once a database opens or that upgrade question ends?
    `take_pick_at` takes a pick by the path the page was shown rather than its token:
    can it take one of another kind or session?
  - A drag that starts in the app (out of the page, or another of its web views,
    such as the PDF surface) is not a drop of the user's files (`drops::refuse_app_drags`).
    On Linux, an emission hook on `drag-data-received` turns the URI list of any drag from this process
    (one whose GTK source widget is in it, or between a widget's `drag-begin` and `drag-end`,
    which emission hooks track) into comments before wry reads it;
    on macOS, `WryWebView`'s `performDragOperation:` is replaced by one that refuses a drag with a `draggingSource`
    (one in this application); on Windows,
    a filter in front of wry's drop target refuses a drag whose data carries Chromium's `chromium/x-renderer-taint` mark,
    which it takes only from an `S_OK` answer to `QueryGetData` (the WebView2 browser process starts a page's drag,
    so it has no source in the app; File Explorer's data object answers `S_FALSE` for a format it lacks, #207).
    Can a page start a drag that reaches the recorder with a path anyway:
    one the mark or source check misses, one that reaches a window or web view the refusal doesn't cover,
    or one whose paths the hook doesn't empty?
    Does the drop check (`scripts/drop-check.sh`, `scripts/macos/drop-check.sh`,
    `scripts/windows/drop-check.ps1`) show a real drop attachable and a page's drag refused on each OS,
    a page's drag never reaching the recorder as a drop (on Windows it carries no file list,
    so being unattachable proves nothing),
    and a photo and a PDF dropped on the app's own record page attached (`app_drop_check.rs`, on Windows and macOS;
    on Windows from File Explorer)?
    Can the app drop check, in a build without `e2e`, touch anything of a real user's:
    on Windows the script refuses when HoploDex's settings folder exists for the user and deletes only one it made?
    Is no drop recorded until the refusal is installed, on every OS,
    so a refusal that can't be installed leaves files to the button rather than drops unfiltered?
  - A database or backup path the page names is looked up only when Rust already holds it,
    since a look-up can contact a host named in the path (a server share, `/net`, an automounter, AFS),
    and no check of the path's spelling or of the mount table can tell them all:
    the recent list (`databases::ops::known_location`, `MachineSettings::listed_entry`),
    a `choose_database_file` pick for `open_database` and for every `locate_database` `newPath`,
    and the database's own backup folder for `check_backup`'s `backupPath`;
    `open_restore_source` (031) takes a path only from a file directly in that folder or a `PickKind::BackupFile` pick,
    and `open_import_source` (032) only from this computer's recent list or a `PickKind::ImportDatabase` pick,
    so no other path reaches `Reach::check`.
    A recent entry that was re-located by a version that took a path the page named
    (`located` without `picked`, `RecentEntry::may_be_page_named`) is listed as unavailable without a look,
    and is no source for `known_location` or `open_import_source`, until the user picks it again.
    Which commands apply this (`open_database`, `locate_database`, `list_backups`,
    `check_backup`, `restore_backup`, `open_restore_source`, `open_import_source`, `get_chooser_state`),
    does any command or launch step look up a recent entry's path without `may_be_page_named`,
    and does any other command take a location the page names?
    Is the refusal made by comparing what Rust holds with what the page sent,
    before anything looks at the path, so no name is resolved and no server is reached?
    Can the page get a path onto the recent list, or into the pick store, that the user didn't choose?
  - A spreadsheet export to a folder that may be on another computer (a blank import spreadsheet,
    which holds nothing of the collection, asks nothing; 015 FR-008;
    nor does an export to a new database, which writes only an encrypted file, 037) (`disk_space::is_on_network`:
    a UNC path or mapped drive on Windows, an NFS, SMB, AFS, Ceph, Coda or 9P mount or any FUSE mount (gvfs, kio-fuse,
    sshfs, the Flatpak document portal) on Linux,
    a volume not marked local on macOS) asks first in `services::consent`'s native dialog,
    with text Rust builds naming the folder and how many records the export holds (`confirm_export_folder`).
    The export's records are then those that dialog counted, never a new listing:
    one deleted meanwhile is left out,
    as is one whose row id another record has taken (`records_to_write` compares each `uid`).
    Their field values are read at the write.
    Is it asked before anything is written, and is nothing written on Cancel?
    Can the page answer it, skip it, or change what it names?
    Can the export write a record the dialog didn't count?
    Does `is_on_network` miss a kind of share a user would export to?
  - For each command that takes a location from the web view (`create_database`, `open_database`,
    `upgrade_database` for its backup folder, `locate_database`, `remove_recent_database`, `forget_saved_passphrase`,
    `update_backup_settings`, `list_backups`, `open_restore_source` (031:
    a path only from a file directly in the database's backup folder, or the user's own pick of kind `BackupFile`,
    taken once), `open_import_source` (032:
    a path only from the recent list or the user's own pick of kind `ImportDatabase`, taken once),
    `set_exchange_folder` (042: the user's own pick of kind `ExchangeFolder`, taken once, `Reach::check`ed, put back if refused),
    `make_linked_copy` (042: a folder only from a pick of kind `CopyFolder`, the file named `<folder>/<name>.hoplodex`),
    `compare_other_copy` (042: a file only from a pick of kind `OtherCopy`, taken once),
    `move_linked_copy_here` (042: a path only from the recent list or a `DatabaseFile` pick), `check_backup`,
    `restore_backup`, and for the dropped or picked location they use, `export_collection`, `save_import_template`,
    `export_to_new_database` (037, with the file name the page gives), `import_collection`, `add_photo_from_path`
    and `add_document_from_path`):
    does it accept only what its purpose needs (absolute; an existing directory or a regular file)?
    Where it writes, does it create exclusively and follow no symlink or reparse point?
  - Is a target the web view names authorized before it is replaced or removed (#62)?
    Are only files the app created recovered or removed (#63)?
    The one link followed on purpose is a linked database's (#417, #420): a passphrase change, a restore of the open
    database, the rewrite after a delete and the recovery before an open work beside `file_swap::target_of`. Do they
    still act only on plain files of ours at `.<file>.new`, `.<file>.old` and `.<file>.stopped`, does a rewrite replace only the file
    the close checked, and is the link still refused by a damaged database's restore (#62)?
    Does a restore of the open database take only a backup carrying that database's id,
    checked by `check_backup` and again in `restore_open` before anything is copied, as the damaged restore's is?
  - Is an attached file's name, or a value the page stored in the database, ever joined to a path (#68)?
    Does a value from the user's own spreadsheet stay inside the export's folder too (integrity)?
    Does a colliding export leave no stale photos or documents (#74)?
  - An export writes every exported record's documents, decrypted, into `{base}_documents` (025).
    Is each written name one plain file inside that folder whatever the stored name holds (`attachment_file_name`,
    `safe_basename`), every file created new with nothing followed or overwritten,
    and the folder reserved and removed with the export's other outputs?
    Export doesn't run `classify` again or apply the canonical extension:
    does each written name still end in an extension the check at attach admitted for those bytes,
    through the stored name's cleaning, the `;` replacement,
    the shortening of a name over 240 bytes (`shortened`) and the `-2` numbering?
    Is `documents::mark_untrusted` then called on every document written (Windows and macOS),
    and does marking it by its path, after the file is closed, follow no link or reparse point?
  - A database from another computer carries `collection_settings.backup_location`.
    A custom location is used only when it is one of the folders `machine.json`'s `backupLocations` records the user choosing for that database's id on this computer
    (every one chosen here stays recorded,
    so a restore that brings back an earlier one keeps using it) (`MachineSettings::backup_location`,
    recorded when `update_backup_settings` saves a `choose_backup_folder` pick);
    otherwise backups go to the default folder beside the database,
    and the settings dialog says the saved one isn't set up on this computer yet.
    A `machine.json` an earlier version wrote has its cached custom backup folders dropped once at load.
    Does every place that resolves the backup folder (the open's recent entry, the close's backup and rotation,
    `list_backups`, `check_backup`'s backup-folder check, `restore_backup`, `delete_all_backups`, the upgrade's question,
    the settings and their save) go through it?
    Can the page get a location recorded without the user's pick here?
    Does a database from another of the user's computers never have backups written to,
    listed from or probed at a folder chosen only on that computer?
  - Does every location go through `Reach::check` with the right `Need` before anything is written (011)?
  - Regression: #62, #63, #68, #74, #207;
    code scanning alerts 89 and 110 (a path the page named read for an attachment or an import,
    and an export to a folder the page named),
    88 (a backup location stored in the file used without the user choosing it here),
    91 (the open database restored from a file that isn't its backup) and 119 (a page-named path under an automount map,
    AFS or a FUSE automounter looked up, reaching a host the page chose).
- **Accepted** ([025 research.md §3](../specs/025-export-documents/research.md), the owner's decision, 2026-11-29):
  an exported document whose from-elsewhere mark fails is still exported, without it,
  so that a drive or share that can't hold the mark still takes the export.
  The code ignores any failure to mark.
  Linux has no such mark.
- **Rerun:** the drop check on each OS (`docs/development/surface-checks.md`, "Drop check"),
  and again after any web view engine update.

## import-export: spreadsheet import and export

- **Code:** `src-tauri/core/src/services/import_reader/**`; `src-tauri/core/src/services/spreadsheet.rs`; `src-tauri/core/src/services/import_template.rs`; `src-tauri/core/src/services/import_matching.rs`; `src-tauri/core/src/services/suggestions.rs`; `src-tauri/core/src/commands/import_export.rs`; `src-tauri/src/commands/import_export.rs`; `src-tauri/core/src/models/rules.rs`; `src-tauri/core/src/services/record_id.rs`; `src-tauri/core/src/services/mounts.rs` (an import's mounts and its conflicts' mounted lists); `src-tauri/core/src/commands/insurance.rs` (`ops::create_policy_with_uid` and `ops::update_policy`, which an import's policy rows are saved through); `src-tauri/src/commands/insurance.rs`; `src-tauri/core/src/services/storage_locations.rs` and `src-tauri/core/src/models/storage_location.rs` (029: the names an import's rows give, and the fourth table's rows)
- **Ask:**
  - Is all parsing in `--import-helper` and none in the app, so a spreadsheet the parser can't read,
    or one that makes it panic or run out of memory,
    ends in a clear error and leaves the app and the collection as they were?
    (integrity)
  - Does a spreadsheet over a maximum in `import_reader/limits.rs`
    (#66) end in `IMPORT_LIMIT_EXCEEDED` naming the limit, before any row is saved, so the collection is unchanged,
    apart from `MAX_MOUNTED_ENTRIES`, which bounds the conflicts' mounted lists once the rows are saved?
  - (integrity: a large or mistyped sheet,
    such as one whose mounts form a cycle) Is the work after the rows bounded and stoppable:
    the mounts (`mounts::MAX_MOUNT_DEPTH` keeps each chain walk to 16 steps),
    the conflicts' mounted lists (each record's made once), the sheet pass's spelling vote (`SheetSpellings`, linear),
    each loop asking `is_canceled`, except a stopped resolution's mounts,
    which are made for the rows saved so far (issue #249),
    with the mounts by label those rows move (038, `rename_labels`), and bounded by the import's rows?
  - Are amounts and dates, imported or sent by the page, bounded so the collection's totals can't overflow (#67,
    `saturating_total`)?
    Are 023's `value_updated` and `last_verified` cells read and checked as the other date columns are,
    refusing a future day and a value date without a value?
  - Can a mistyped `record_id` (009), or one from a stale export or another database's,
    make an import overwrite a record it doesn't match, or bind a mount to the wrong record?
    Can a row of one table take or overwrite a record of another kind through its `record_id`,
    a policy's included (`import_matching::find_by_record_id`, 016)?
  - (integrity) Can a `label` (038) bind a mount to anything but the one row of this import that carries it:
    a label two rows share, a failed row's, or text that is a record ID?
    When a resolution adds a labelled row as a duplicate and the mounts by its label are made again,
    does only a record still where the import left it move (the same `uid` and host),
    and never one a conflict row overwrote?
  - (integrity) Can a policy row (016) get past a rule the policy form enforces:
    the text and amount bounds, an end date after the start, a name no other policy has,
    at most one blanket policy in force on any day?
    Is every policy row saved, and every replacement applied, only through `insurance::ops`,
    and is "Add as new" refused for a policy row whatever the page sends?
    Can a firearm or accessory row be scheduled under a policy whose own row failed?
  - (integrity) Does a storage location row or a record's or policy's location cell
    (029) pass the rules the Locations page enforces:
    a name of one line and at most 200 characters, notes at most 4,000, no duplicate or blank name,
    at most `MAX_POLICY_LOCATIONS` (100) locations on a policy, and a mounted record taking its host's location?
    Does a row that fails leave nothing behind, a location it created included (`Batch::import_row`'s savepoint)?
    Does an import take at most four files, one table each, and a header naming `storage_location_name` is the fourth?
  - A spreadsheet export: the documents leave the database too (025); does the Export dialog's note say so wherever it names photos?
  - A spreadsheet export: what leaves the database includes policy numbers and the insurer's and agent's contacts when the export holds a policy
    (016); does the Export dialog's note name them whenever, and only when,
    it does (`get_export_scope`'s `policyCount`), and the storage locations' names and notes whenever, and only when,
    it holds one (`includesStorageLocations`, 029)?
    An export to a new database (037) shows its own note instead, which says the copy is encrypted:
    does it write nothing unencrypted?
    A compromised web view can store any text in a field, and an attached file's name reaches the export,
    so an exported cell must open as text in the user's spreadsheet tool.
    Are CSV cells guarded against formula injection (`FORMULA_TRIGGERS` and `protect_csv_cell` in `spreadsheet.rs`),
    and does import take the guard off again on a round trip?
    Are XLSX cells written as text, never as formulas?
    (Integrity:) Does a cell over 32,767 characters still export (#95)?
  - The blank import spreadsheet (`save_import_template`, 015):
    does it hold only the column names, the notes' fixed text and the open database's fixed lists (types, actions,
    kinds, classifications), never a record, value, policy name or the database's name?
    Is it written under its fixed name with `-2`, `-3`, …, each file created new,
    and is everything it made removed when it fails?
  - Export names each photo by the type its first bytes show (`typed_photo_name`, `models::photo::photo_type`):
    `.jpg` or `.png` in place of the stored extension;
    a stored `.jpg`, `.jpeg` or `.png` of the right type is kept, and a photo of neither type,
    which only a restored backup could hold, loses every extension.
    The stored name comes from the page or the added file's name.
    Does every written photo name still end in an extension for its bytes, or in none, after the `;` replacement,
    the shortening (`shortened`) and the `-2` numbering (`numbered`),
    so no exported photo opens as something other than an image?
  - Regression: #64 (the page, against another session's conflicts),
    #67 and #68 (values the page or an attachment stored), #66 and #74 (integrity).
- **Rerun:** `import_largest_test` in release (`docs/development/testing.md`).

## key-passphrase: the database key, the passphrase and saved passphrases

- **Code:** `src-tauri/core/src/commands/restore.rs`; `src-tauri/src/commands/restore.rs`; `src-tauri/core/src/commands/import_database.rs`; `src-tauri/src/commands/import_database.rs`; `src-tauri/core/src/commands/export_database.rs`; `src-tauri/src/commands/export_database.rs`; `src-tauri/core/src/db/cipher.rs` (`key`: every connection and the rekey attachment keyed through `sqlite3_key_v2`); `src-tauri/core/src/db/mod.rs` (`configure`'s keying, `check_copy`, `check_read_copy`, `check_new_copy`, `probe_first_page`, `key_copy`, `create_exchange`); `src-tauri/core/src/services/rebuild.rs` (`attach`); `src-tauri/core/src/allocator.rs`; `src-tauri/core/src/services/passphrase.rs`; `src-tauri/core/src/services/link/read.rs` (`raw_passphrase`, `open_database`); `src-tauri/core/src/services/link/write.rs` (`build`); `src-tauri/core/src/services/link/format.rs` (key making, `lock_key`, `unlock_key`); `src-tauri/core/src/services/passphrase_dialog/**`; `src-tauri/src/services/passphrase_dialog/**`; `src-tauri/core/src/services/keyring.rs`; `src-tauri/core/src/services/keyring/**`; `src-tauri/core/src/services/machine_settings.rs` (`saved_passphrase`, `term`, `set_passphrase_period`, `set_passphrase_saved`: the saved passphrase's period, 044); `src-tauri/core/src/session/mod.rs`; `src-tauri/core/src/session/upgrade.rs`; `src-tauri/core/src/commands/databases.rs`; `src-tauri/src/commands/databases.rs`; `src-tauri/core/src/commands/backups.rs`; `src-tauri/src/commands/backups.rs`; `src-tauri/tauri.conf.json` (`bundle.macOS`: `signingIdentity`, `hardenedRuntime`); `src-tauri/core/src/commands/linked_copies.rs`; `src-tauri/src/commands/linked_copies.rs`
- **Ask:**
  - The linked copies' three passphrase flows (042: `make_linked_copy_asked`, `move_linked_copy_here_asked`, `compare_other_copy_asked`):
    is the passphrase taken only from `passphrase_dialog::ask`, never from an argument, used by reference and wiped, and is a new copy's
    passphrase proved against the open file first (`db::verify_passphrase`)?
  - Restoring records (031): is a backup's passphrase tried first from the database's saved one (never returned,
    logged or kept) and otherwise typed only in the native dialog, wiped once the backup is open,
    and does an open source hold no passphrase (only the connection's own key, which ends with it)?
  - Are the cipher settings pinned and unchanged (`CIPHER_SETTINGS`, `src-tauri/tests/portability_test.rs`)?
  - Is every database keyed through `cipher::key` (`sqlite3_key_v2`),
    never `PRAGMA key` or `ATTACH … KEY` with the passphrase, so it never becomes SQL text?
    The rewrite's copy after a delete (#417) is attached with no `KEY` clause (`services::rebuild::attach`):
    does SQLCipher then key it with the open database's key and salt, never leaving it plaintext?
  - Is a passphrase typed only into the native dialog (`services::passphrase_dialog`:
    GTK, AppKit's `NSSecureTextField`, Win32 `ES_PASSWORD`), never into the page,
    and is no passphrase an argument or result of any command?
    Is every word of the dialog built in Rust, so the page chooses at most which database or backup it names?
    Is each name that reaches it (a database's or backup's file name, which the page or the user's folders give it;
    the machine name an open marker carries from another of the user's computers) cleaned and cut as `consent::display_name` does,
    and set as plain text, never markup?
  - Is the dialog's text copied once per press into a `Passphrase` (NFC, zeroized, never logged),
    and are the checks' reads borrowed (GTK) or wiped straight after (AppKit, Win32)?
    Is every field emptied when the dialog closes?
    What does each OS's toolkit still keep of what was typed (GTK's text layout of a shown passphrase;
    Win32's own buffers; AppKit's, when `stringValue()` of the field being edited is read at each change,
    pause and press and when Show is toggled:
    what does AppKit keep of it beyond the accepted `NSString` copies below, and for how long?),
    and what does SQLCipher leave of it in the app's heap?
  - Is every Rust block it passes through (the dialog's copies and `checks`' NFC copies, zxcvbn's scoring,
    a saved passphrase's D-Bus messages and zvariant values on Linux and oo7's decrypted keyring file in the Flatpak) zeroed when freed,
    by the one global allocator `main.rs` installs (`allocator.rs`)?
    What it can't reach (the toolkits' buffers, the OS keyring's on macOS and Windows;
    SQLCipher wipes its own when freed but, built with `OMIT_MEMLOCK`, keeps the key out of swap no longer:
    `plaintext-lifetime`) is the Ask above's.
  - The one `ATTACH DATABASE ? AS payload KEY ?` in `services::link::write::build` attaches a changes file's own random key,
    as a bound parameter in the `x'..'` form: is no passphrase or derived key ever attached this way,
    and is that key never logged, never in a changes file in the clear, and never typed or shown (`linked-copies`)?
  - Does the session hold only the derived key, never the passphrase,
    except one being saved until its upgrade ends (009 research.md §4) and a checked backup's until its restore
    (`backup_check`, dropped at Cancel, a screen lock, a sleep, a shutdown or a close)?
    Does importing from another database (032,
    `open_import_source`) try only the saved passphrase of that database's own recent entry (by its database id,
    read from the keyring in Rust and wiped once the file is open),
    then ask in `services::passphrase_dialog`'s native dialog and nowhere else, and does no import command return,
    store, keep or log a passphrase?
  - Does a screen lock, a sleep or the close of the database a dialog is for take the dialog down (`Prompts`)?
    Does the idle lock wait while one is up, but not while the keyring is asked to save the passphrase after a typed open (003 FR-033)?
  - Whether the E2E stand-in (`passphrase_dialog/e2e.rs`) is built only with `e2e` is `shipped-build`'s.
  - Does a saved passphrase open only a database this computer has opened at that recent entry's path?
    An entry the page re-located (`locate_database`,
    `located`) gets the native dialog instead (`open_database_requested`),
    and `Unlock::Saved` finds no passphrase for it, until a typed open succeeds there (code scanning alert 85).
  - Once a saved passphrase's period has run out (044), is it read for nothing:
    does every read of the keyring for use go through `MachineSettings::saved_passphrase`,
    and is `passphraseSavedAt` stamped only by `set_passphrase_saved`, which only follows a passphrase
    typed into the native dialog, never anything the page sends or a use of the saved one?
  - Are keyring entries only `passphrase:<database id>`?
    In the Flatpak, is the Secret portal's store used, and never the Secret Service or `oo7::Keyring::new()`?
  - When a keyring save started after an open, upgrade or restore finishes after the recent entry was forgotten or removed, does it forget what it stored (`save_for`), so no `passphrase:<id>` entry is left for a database the user dropped?
  - The macOS `.app` is signed ad-hoc with the hardened runtime on and no entitlements (`signingIdentity: "-"`,
    `hardenedRuntime: true`, #19), and its designated requirement is its cdhash.
    Can a same-user process still run code inside the genuine HoploDex and so read a saved passphrase from the keychain without a prompt?
  - Whether `test-kdf` can reach a shipped or E2E build is `shipped-build`'s.
- **Accepted:**
  - [044 spec.md](../specs/044-passphrase-period/spec.md#what-this-does-not-protect-against), and for the page
    [044 plan.md](../specs/044-passphrase-period/plan.md#constitution-check) (the maintainer's decision):
    the passphrase period is a rule HoploDex follows, not a property of the database.
    Anyone using the computer account, or a compromised page, can lengthen or turn off the period;
    the settings file, the clock or an earlier HoploDex can get round it; and the passphrase stays in the keyring.
  - [011 research.md §20](../specs/011-flatpak/research.md):
    a compromised Flatpak process can read HoploDex's own saved passphrases.
  - [011 research.md §20](../specs/011-flatpak/research.md):
    on a `.deb`, `.rpm` or AppImage, any unlocked Secret Service item is reachable.
  - [003 research.md §1](../specs/003-database-protection-management/research.md) (amended 2026-11-04,
    the owner's decision): while "Show passphrase" is ticked,
    the user has chosen to let the typed text be read by other processes.
    On macOS the dialog swaps each field's `NSSecureTextField` for a plain `NSTextField`,
    which the Accessibility API can read, and Secure Event Input goes off;
    on Windows `EM_SETPASSWORDCHAR` 0 lets a process at the same integrity level read the text with `WM_GETTEXT`;
    on Linux GTK exposes it through AT-SPI.
    Another process can tick it too:
    on Windows any process of the same user (which could already log the keys),
    on macOS one the user has granted Accessibility.
  - [003 research.md §1](../specs/003-database-protection-management/research.md) (amended 2026-11-19,
    the owner's decision): on macOS,
    reading `stringValue()` of the field being edited makes AppKit commit the typed text into the cell as new `NSString`s,
    which AppKit frees without wiping; only AppKit could wipe them.

## plaintext-lifetime: secure deletion, locking and what outlives a session

- **Code:** `src-tauri/core/src/services/restore/**`; `src-tauri/core/src/services/import_db/**`; `src-tauri/core/src/services/export_db.rs`; `src-tauri/core/src/commands/export_database.rs` (`NewFile`); `src-tauri/src/commands/export_database.rs`; `src-tauri/core/src/commands/storage_locations.rs`; `src-tauri/src/commands/storage_locations.rs` (`delete_storage_location`, `update_storage_location`, 029); `src-tauri/src/platform/macos.rs` (`quit_source`, `ask_before_terminate`); `src-tauri/core/src/session/mod.rs` (`close_restore_sources`, `note_lock`, `lock_due_since`, `step_away`, `step_back`, `wait_stepped_back`, `leave`, `leave_if_due`, `is_away`, `forget_open_if`, `take`, `install`); `src-tauri/core/src/commands/linked_copies.rs` (`CompareHeld`, `sweep_compare_scratch`, `ops::send_at_close`: the comparison copy and the exchange's in-memory state, 042); `src-tauri/core/src/session/exchange.rs`; `src-tauri/core/src/services/secure_delete.rs`; `src-tauri/core/src/commands/backups.rs`; `src-tauri/core/src/services/backups.rs` (a stopped backup's file: set aside, overwritten after the lock, swept at start); `src-tauri/core/src/services/machine_settings.rs` (`stoppedBackups`); `src-tauri/core/src/db/mod.rs` (`secure_delete`, `reclaim_deleted_record`, `reclaim_freed_space`, `connect`'s `cipher_memory_security`, `configure`'s `journal_size_limit`); `src-tauri/core/src/db/migrations/0012_incremental_reclaim.sql`; `src-tauri/core/src/services/rebuild.rs`; `src-tauri/core/src/services/link/folder.rs` (`extract_database`, `delete`, `sweep_scratch`: a changes file's database, 041); `src-tauri/core/src/session/rebuild.rs` (the rewrite at a close or lock after a delete); `src-tauri/core/src/db/migrations/0006_review_dates.sql` and `src-tauri/core/src/db/migrations/0007_acquisition_type.sql` (the search indexes' update triggers); `.cargo/config.toml` (`LIBSQLITE3_FLAGS`); `src-tauri/core/build.rs` (its `LIBSQLITE3_FLAGS` check); `src-tauri/src/main.rs` (`end_web_processes`, `#[global_allocator]`, the core-limit and fatal-signal calls, the page-load hook, the main web view folder's `secure_delete_dir` at start, macOS's earlier WebKit folders', and its `incognito(true)`); `src-tauri/core/src/allocator.rs`; `src-tauri/packaging/apport-ignore`; `src-tauri/tauri.conf.json` (`bundle.linux.deb.files`); `src-tauri/tests/core_dumps_test.rs`; `src-tauri/core/src/services/crash_reports.rs`; `src-tauri/src/services/crash_reports.rs`; `src-tauri/src/services/main_navigation.rs` (`web_view_configuration`'s data store, macOS); `src-tauri/core/src/models/appearance.rs`; `src-tauri/core/src/session/lifecycle.rs`; `src-tauri/core/src/session/operations.rs` (`stop_with_session`, `set_exiting`); `src-tauri/core/src/session/idle.rs`; `src-tauri/core/src/session/clock.rs`; `src-tauri/core/src/session/pending.rs`; `src-tauri/core/src/session/fingerprint.rs`; `src-tauri/src/platform/**`; `src-tauri/core/src/platform.rs`; `src/features/session/**`; `src/components/Toast.tsx`
- **Ask:**
  - Is a deleted record's text gone from the file,
    the search indexes and the journal (`src-tauri/tests/deletion_wipe_test.rs`)?
    Is a deleted policy's gone too, its words in `insurance_policies_fts` (024 FR-012), with its documents,
    which go with it: their content, their names and the names' pieces in `document_names_fts` (019 FR-005)?
    Since 023, `firearms_fts`'s and `accessories_fts`'s update triggers fire only for the columns they list
    (`AFTER UPDATE OF`; 027's `0007_acquisition_type.sql` recreates both indexes and their triggers):
    does setting any one column an index holds re-index the record,
    so an edit can't leave a record's earlier text in an index,
    where the record's later `'delete'` would miss it
    (`review_dates_test`'s `the_search_triggers_still_fire_for_every_column_they_index` edits each column alone and searches for the old and new text),
    and does every later step that recreates them keep that?
  - Is a deleted storage location's name and notes (029) gone from the file and the journal,
    now that `delete_storage_location` returns the space (`reclaim_freed_space`) as a record's delete does (#366;
    a location is in no search index), and a renamed one's earlier text gone from the file,
    where `secure_delete` alone clears it,
    and does `journal_size_limit = 0` empty the journal at each commit (#417),
    so it keeps no page as it was before an edit, a record's edit included?
  - Since a delete no longer rebuilds the file (#417), does the close or lock that follows one leave nothing deleted
    in it, unused space inside pages included (`src-tauri/tests/rebuild_test.rs`, which reads a plaintext twin's raw
    bytes)?
    Does every table of things a user enters have the delete trigger that sets `app_state.rebuild_due`,
    and is the mark cleared only in a file that was rewritten?
    The link tables (names in `link_copy` and `link_notice`, keys in `link_self` and `link_file`) have none:
    is what an unlink, a removal, a key replacement or a backup opened on its own deletes gone from the file and journal
    by `reclaim_deleted_record`'s own path, and are the working databases beside the collection
    (`.link-<id>-<hex>.hoplodex`) and every changes file removed only through `secure_delete`?
    The same for the comparison copy of another collection (`.compare-<id>-<hex>.hoplodex`, 042): dropped with its connection at
    a discard, an apply, a lock, a close and a quit, at every sleep, and at a screen lock that leaves the database open
    (`Session::close_restore_sources`, which tells the page with `compare:ended`: it holds another copy's derived key
    and decrypted pages), and any a stopped process left deleted at the next open of that collection;
    and are the summary's record labels, a conflict's two values and each change's incoming value (whole records for added ones) in memory only (`ExchangeState`, `CompareHeld`)?
  - During that rewrite, is the new copy keyed as the database is and never plaintext, created exclusively,
    and removed when it is stopped or fails (`src-tauri/tests/incremental_reclaim_test.rs`)?
    Does it replace only a file that is still the one the close checked?
    Are the decrypted document copies and the preview gone before it starts, and does a sleep or shutdown stop it?
  - Is a partial file securely deleted? A stopped restore's half-made backup is overwritten after the lock:
    is it listed in `machine.json`'s `stoppedBackups` until it is gone, so the next start removes one left,
    and never replaced or cleared by a later backup?
  - Is a changes file's database (041) copied out of the shared folder only beside the collection, after room is checked,
    exactly as long as its signed header says, and securely deleted when dropped or, after a stopped process, at the next start?
  - After each of a lock, an idle lock, a screen lock (even where the database stays open), a sleep, a shutdown,
    a close, a switch and a whole-database restore, is no restore source (031) still open,
    no temporary upgraded copy left, and no comparison with another copy (042) kept (`restore_sources`, `Session::close_restore_sources`,
    called from `screen_locked`, `will_sleep`, `finish_on_wake` and `will_shut_down`,
    and taken out first in `close_normal`;
    a backup still being opened, which copies and upgrades an older one first,
    is stopped by the same events through `Session::stop_restore_source_open` and ends before the close goes on, its copy then overwritten on a tracked thread;
    `src-tauri/tests/restore_lock_test.rs`, `restore_upgrade_test.rs`)?
    Does an apply that is stopped part way roll back whole?
    Is the same true of a source opened for an import from another database (032), which is one of the same sources,
    closed by the same events, and of a check or an apply that is running when one lands
    (`src-tauri/tests/import_db_lock_test.rs`)?
  - Does the database lock on idle, sleep, screen lock and shutdown on each OS,
    and inside the Flatpak (logind's session from `GetSession("auto")`)?
  - On Linux, does a GNOME log out close the database as a shutdown does,
    before the session's display goes (#354, #355)?
    Outside the Flatpak: The app registers with `org.gnome.SessionManager` (`RegisterClient`,
    `platform/linux.rs`) and acts only on its client object's `EndSession` and `Stop` signals from that name's owner,
    answering `QueryEndSession` and `EndSession` with `EndSessionResponse`; it exposes no D-Bus interface of its own.
    Only a process of the user's session that owns that name can send them,
    and such a process can already end the app with a signal.
    Inside the Flatpak the name isn't reachable, so there is no registration;
    there the app creates the Inhibit portal's session monitor instead
    (`CreateMonitor` on `org.freedesktop.portal.Desktop`, `listen_to_session_monitor`, #355), with no new finish-arg,
    and acts only on its `StateChanged` with `session-state` 2 (query end) from that name's owner,
    closing as a shutdown does and answering `QueryEndResponse`.
    Only `xdg-desktop-portal` owns that name on the user's session bus:
    can such a signal do more than end the app early, keeping the input as pending changes?
  - On macOS, does a log out, restart or shutdown close the database as a shutdown does?
    A quit Apple Event whose `kAEQuitReason` is one of `SYSTEM_QUIT_REASONS`, or one after the power-off notice,
    is taken as the OS ending the session (`quit_source`, `ask_before_terminate`,
    `platform/macos.rs`) and closes without asking about unsaved changes (003 FR-039).
    Any process of the user can send a quit Apple Event with such a reason: can it do more than end the app (#107)?
  - On Windows, does a log off or shutdown (`WM_ENDSESSION` with its wParam set) close the database as a shutdown does,
    with `keep_session_end_from_loop` (`platform/windows.rs`) keeping tao's event loop up until that close (#349),
    and does a failure to subclass tao's window only log?
    The hidden `HoploDexSystemMessages` window takes power,
    session and end-session messages from any process of the user: can any of them do more than lock or end the app?
  - Is a "Lock now", screen lock, sleep or idle lock that comes while a database is opened,
    created, restored or upgraded still honored once it is installed (`Session::lock_generation`, `lifecycle::honor_locks`;
    code scanning alerts 98, 99)?
    Can a keyring that prompts after an open, upgrade or restore hold that lock off:
    is the passphrase saved only once the database is locked, and in a restore with none open (`Session::step_away`)?
  - On a lock, are the key dropped,
    the session's web-view state ended (`SessionScope.end()`) and late responses dropped (#69)?
  - Is a pending draft written only inside the encrypted file?
  - Does anything typed into or stored by the page outlive the run in a web view's profile?
    The main window is incognito (code scanning alert `plaintext-lifetime/cwe-922`):
    no localStorage, IndexedDB, cookies or cache on disk (WebKitGTK's ephemeral context,
    WKWebView's non-persistent store, WebView2's InPrivate profile), so the page's only preferences, its color mode,
    layout and the slideshow's two options (030), are in `machine.json` (`set_appearance`), beside the window's zoom (033, `zoom`).
    Its folder (`main-webview`) is securely deleted at every start (`main.rs`), with what earlier versions kept there:
    web storage, and WebView2's general autofill in `Web Data` (off since code scanning alert 109).
    `e2e/specs/databases.e2e.ts` checks that a typed serial number, also put in localStorage and IndexedDB,
    is in none of the folder's files after a clean quit, that a file planted there is gone after the next start,
    and that the page finds none of it then.
    On macOS an earlier version used WKWebView's persistent default store instead,
    so what it kept under `~/Library/WebKit/<bundle id>` and WebKit's caches under `~/Library/Caches/<bundle id>/WebKit` are securely deleted at every start too
    (`main.rs`, `app_dirs::earlier_webkit_folders`),
    and the same spec checks on macOS that a file planted in each is gone after the next start.
  - On macOS the main window's store is the one `main_navigation::web_view_configuration` sets,
    since wry keeps a given configuration's store whatever `incognito` says:
    is it still `nonPersistentDataStore`, and is that configuration the one the window is built from?
  - Is every block Rust frees zeroed first, in the app and both helpers, by a wipe the optimizer can't drop,
    and an old block on `realloc` too (`allocator.rs`)?
  - Is every block SQLite frees (decrypted pages and row values among them) filled with random bytes first,
    by SQLCipher's memory security, which `db::connect` turns on, for the whole process,
    before any connection reads (code scanning alert plaintext-lifetime/cwe-244/src-tauri/src/db/mod.rs#configure)?
    Does every build, the Flatpak's included, compile SQLCipher with `OMIT_MEMLOCK` (`.cargo/config.toml`,
    checked by `src-tauri/core/build.rs`)?
  - Does any copy of the passphrase or the derived key outlive the command that used it,
    in the app or a web view process, and after a lock?
    A typed passphrase never reaches the web view (`key-passphrase`;
    `e2e/specs/passphrase-dialog.e2e.ts` scans the web process on Linux);
    what the app process keeps is `key-passphrase`'s.
  - Are core dumps off, soft and hard limit, for the app and every process it starts on Linux and macOS,
    WebKit's web and network processes included on Linux (on macOS they are launchd's) (#166)?
    Inside the Flatpak, is the web process the portal starts
    (which doesn't inherit the app's limit) lowered at each page load of either web view, as the Flatpak check asserts?
  - On Linux, does a fatal signal end the app,
    its helpers and the probe at once with no core (`platform/core_dumps.rs`)? apport,
    the kernel's core handler on Ubuntu 24.04 and 26.04 (both desktops install `apport-core-dump-handler`,
    not systemd-coredump), reads a core whatever the limit.
    Does the `.deb` keep `/usr/bin/hoplodex`, and nothing else, on apport's ignore list?
  - On Linux, is the core dump filter 0 for the app and every process it starts,
    inherited through `fork` and `exec` (`turn_off_core_dumps`),
    so a report apport writes of WebKit's web or network process holds registers and the names of mapped files, not memory?
    That matters most on Ubuntu 24.04:
    does the web process run outside WebKit's sandbox there, which apport skips (#180)?
    Inside the Flatpak, the portal starts the sandboxed web process, not the app,
    so it doesn't inherit the filter and has only the lowered core limit:
    does that process still run in the user's `user.slice` cgroup, and does apport still skip its crash there,
    so that its memory reaches no report?
  - What else can keep a crashed process's memory on each OS:
    macOS crash reports (stacks and registers only), Windows Error Reporting and WebView2's crash reports?
  - On Windows, does every web view's environment have custom crash reporting on,
    are WebView2's Crashpad reports deleted at startup, close and exit,
    and does a panic end the app or a helper before abort's fail-fast reaches Windows Error Reporting?
    On Windows, does a failed allocation end the process with `TerminateProcess` rather than abort's fail-fast,
    which reaches Windows Error Reporting (`allocator.rs`)?
  - Regression: #69.
- **Accepted** ([008 research.md §22](../specs/008-hardening-batch/research.md)):
  - The last-saved version is recorded after the commit.
  - Notifications raised by the session layer (none today) would escape the keyed `ToastProvider`.
  - (2026-11-23, the owner's decision on code scanning alert plaintext-lifetime/cwe-244/src-tauri/src/db/mod.rs#configure) SQLCipher is built with `OMIT_MEMLOCK`,
    so it locks nothing in memory, its own key buffers included:
    the open database's derived key, and the passphrase while a database is keyed, can reach swap.
    Freed memory is still wiped.
    Memory security with `mlock` was measured in the Linux dev container's release `performance_test`.
    It made the suite about 6x slower (273 s, against 43-45 s without memory security and 96-102 s without `mlock`),
    with groupings of 10,000 accessories up to 189 ms against about 55 ms.
    Under heavy load it went over budget in both runs:
    accessories listed with no filter 550 ms and grouped by Make 636 ms (budget 500 ms),
    a delete with vacuum 1,161 ms (budget 1 s), and a suggestion 74 ms (budget 50 ms).
    Its locking also has gaps: freeing one block unlocks the whole pages it shares with live blocks,
    and past the locked-memory limit (8 MiB is a common Linux default) nothing more is locked.
  - After a delete, backups made while the database stays open can hold old copies of deleted text in the unused
    space of pages, until they rotate out (the owner's decision,
    [issue 417](https://github.com/exodious/HoploDex/issues/417)).
  - A lock of a database with a rewrite due keeps the key in memory until the rewrite finishes
    (about 16 s for a 1.28 GB database); a sleep or shutdown stops it and clears the key
    (the owner's decision, [issue 417](https://github.com/exodious/HoploDex/issues/417)).
  - With too little room on the database's volume for the rewrite's copy (and the close's backup, when it goes there),
    the rewrite is skipped and stays due, so the file keeps old copies of deleted text until a later close;
    the chooser says so (the owner's decision for [issue 417](https://github.com/exodious/HoploDex/issues/417)).

## document-copies: decrypted copies for another app (001 FR-035)

- **Code:** `src-tauri/core/src/commands/documents.rs`; `src-tauri/src/commands/documents.rs` (`OpenerRoute::Portal`); `src-tauri/core/src/services/consent.rs`; `src-tauri/src/services/consent.rs`; `src-tauri/core/src/services/document_types.rs`; `src-tauri/core/src/services/machine_settings.rs`; `src-tauri/core/src/services/sandbox.rs`; `src-tauri/src/app_dirs.rs`
- **Ask:**
  - Is each copy written under the session lock, into the session that asked (#65)?
  - Is it `0700`/`0600` from creation, following no link and entering no other owner's folder,
    with a protected DACL on Windows (#71)?
    Does it get the canonical extension and a `Zone.Identifier` or `com.apple.quarantine` mark?
  - Are copies cleared at close, on signals and at startup?
  - Is consent asked by the OS, never by the web view?
  - Does `classify` run at attach, preview and open?
    At attach, does `classify_header` judge the extension and first bytes before the rest of the file is read?
  - Is an OOXML or ODF package refused when a name is listed twice or (OOXML) equivalent,
    a local header disagrees with its central record on what decides the content, two entries overlap,
    or a local header sits where the directory lists none?
    Does the hand-written reading of a document's bytes (`unambiguous`, `local_span`, `zip64_values`,
    `ole_within_bounds`, `zip_archive`'s end-record scan) stay within the file's bytes?
  - `classify` parses a hostile document in the app's own process, unconfined:
    `cfb`'s directory walk (`is_plain_ole`, once `ole_within_bounds` has checked the header's FAT and DIFAT counts,
    that no FAT sector is listed twice and that the directory has at most `OLE_ENTRIES_LIMIT` entries,
    and to `OLE_DEPTH_LIMIT` storages deep),
    `zip`'s central directory (once `zip_archive` has held the end records it would try,
    and the Zip64 records each would read, to `END_RECORDS_LIMIT`,
    and a Zip64 record's entries to 65,535 and its length to `ZIP64_RECORD_LIMIT`) and the parts it inflates
    (`is_plain_ooxml`'s `[Content_Types].xml` and relationship parts,
    held to `CONTENT_TYPES_LIMIT` and `RELATIONSHIPS_LIMIT`;
    `is_plain_odf`'s `mimetype`), `quick-xml` (`relationships_stay_inside`) and the RTF search over the whole file
    (`rtf_loads_outside_content`).
    Is each bounded in time and memory against a crafted file (a cyclic or long sector chain,
    a huge compound-file directory, a ZIP with very many entries, a deep or long XML part, a large RTF), at attach,
    preview and open alike?
    What would a bug in one of those crates reach?
    Should the parsing move into a helper, as TIFF's decoding did?
  - Flatpak's OpenURI route counts no answer within 5 s, or a closed chooser, as opened (011 research.md §8).
    Is that acceptable?
  - Regression: #65, #71.
- **Accepted:**
  - [007 research.md §1](../specs/007-document-preview/research.md):
    once the user confirms the first, a compromised web view can open the session's other documents.
  - [007 research.md §1](../specs/007-document-preview/research.md):
    content checks are signature-level (XLM sheets, embedded objects, field codes, chart workbooks).
  - [011 research.md §20](../specs/011-flatpak/research.md):
    the Documents portal remembers a copy's path and name after it is deleted.

## document-preview: the PDF surface, TIFF and text preview

- **Code:** `src-tauri/core/src/services/preview/**`; `src-tauri/src/services/preview/**`; `src-tauri/src/main.rs` (the `hdpreview` scheme's registration: the web view label it passes to `protocol_handler::handle`, and the thread each answer is given on); `src-tauri/src/services/crash_reports.rs` (`web_view_environment`, `proxy_args`); `src-tauri/core/src/commands/preview.rs`; `src-tauri/src/commands/preview.rs`; `src/features/media/DocumentPreview.tsx`; `src/features/media/PreviewSurface.tsx`; `src-tauri/examples/pdf_surface_check.rs`; `src-tauri/examples/pdf_surface_dns.c`; `scripts/pdf-surface-check.sh`; `scripts/macos/pdf-surface-check.sh`; `scripts/windows/pdf-surface-check.ps1`
- **Ask** (007 research.md §4 to §8, §11):
  - Does the surface have no network, no disk and no running code?
    On Windows, does the environment HoploDex builds for it
    (`surface/windows.rs`'s `customize`) carry all of `browser_args` and the surface's own data folder?
    Do those arguments (`proxy_args`) keep WebRTC to the proxy and resolve no name,
    so a STUN, TURN or peer host name looks nothing up? The Windows surface check reads Chromium's network log for lookups.
  - Is the `hdpreview` token one-time, and refused to every web view but the preview's?
  - On macOS, are the WebKit SPI switches (`webkit_switches`) and their startup check,
    the watch and the `pdfPreviewHold` in place?
  - Is `tripwire.rs` intact?
  - Does `set_preview_bounds` refuse a `devicePixelRatio` that isn't a finite positive number,
    and bounds that aren't valid both as sent and once scaled to the window's logical pixels
    (`SurfaceBounds::in_window`), before anything reaches the surface?
  - Does `sandbox_probe.rs` fail closed and resist steering by the environment?
    (It skips only containers, and runs in Flatpak since 011.)
  - Does the main web view receive only PNGs HoploDex encoded?
    A render helper answers a page with raw pixels:
    does the app check them against the request (`helper_handle.rs`'s `fits_the_request`) before it encodes them,
    and is that all it reads of them, from a render helper a hostile attachment took over too?
  - The render helper hands a TIFF's JPEG strips to zune-jpeg, with every Extended XMP segment
    under another name (`render_page`, `without_extended_xmp`), and refuses a strip or tile of more than
    100 scans (`check_jpeg_scans`).
    Does a crafted page end within the render limit, and is a render under way ever in the way of
    a lock, sleep, shutdown or quit?
  - Is the text preview (`text.rs`'s `decode`) bounded by the document's admitted size,
    total over every byte it is given, and inert (control characters replaced),
    and is what it returns only ever shown as a React text child?
  - The app reads and encodes a helper's page outside the helper's memory cap,
    and encodes it after `exchange`'s time limit:
    what can a render helper a hostile attachment took over make it spend, from `read_frame_by_tag`,
    which holds each response to `max_response`'s limit before its payload is read,
    through `fits_the_request` and `encode_png`?
- **Accepted:**
  - [007 research.md §1](../specs/007-document-preview/research.md), macOS:
    WebKit's PDF code runs where Tauri injects IPC, and the ACL manifest is the guard.
  - [007 research.md §1](../specs/007-document-preview/research.md), Linux without WebKit's sandbox (a container,
    or where the system forbids it): a PDF exploit runs with the user's access.
  - [007 research.md §1](../specs/007-document-preview/research.md), Windows:
    Chromium's own sandbox is what contains Edge's viewer.
  - [011 research.md §9, §20](../specs/011-flatpak/research.md):
    inside Flatpak the sandbox is a layer, not a wall (the portal answers in the sub-sandbox).
- **Rerun:** the PDF surface check on each OS, and again after any web view engine update.

## helpers: the confined child processes

- **Code:** `src-tauri/core/src/services/helper/**`; `src-tauri/core/src/services/preview/helper.rs`; `src-tauri/core/src/services/preview/helper_handle.rs`; `src-tauri/core/src/services/preview/helper_protocol.rs`; `src-tauri/core/src/services/crash_reports.rs` (`quiet_error_reporting`, `end_process_on_panic`); `src-tauri/src/main.rs` (`--render-helper`, `--import-helper`, `--webkit-sandbox-probe`, the helper profile sweep)
- **Ask:**
  - Does no database, key or IPC reach a child?
    Are core dumps off, and on Windows are Windows Error Reporting's box,
    heap and snapshot off (`quiet_error_reporting`)?
    On Windows, does a child that hits its job's memory cap end without Windows Error Reporting (`allocator.rs`)?
  - Does the confinement below still hold on each OS?
    Linux: confining refuses to run beside another thread (counted in `/proc/self/task`),
    so Landlock holds for every thread of the helper;
    inherited descriptors closed from 3 up (`close_range`, or before Linux 5.9 the open ones listed in `/proc/self/fd`,
    and a helper that can read neither reads no document),
    then a seccomp filter (`confine.rs`) that allows by default and answers a list of calls with `EPERM`:
    sockets, other processes and their memory, a mapping that is shared or grows down like a stack (`MAP_SHARED`,
    `MAP_GROWSDOWN`), a file's owner, starting a program, namespaces and mounts, kernel interfaces, shared memory,
    metadata changes, opening files and path lookups.
    It refuses a call from another architecture or x32,
    holds for every thread of the helper (`SECCOMP_FILTER_FLAG_TSYNC`),
    and a helper that can't install it reads no document.
    It is installed so as to leave the CPU speculation settings as they were,
    which is what a filter does by default from Linux 5.16:
    before that a filter tied them to itself and a helper ran over three times slower.
    Under it, as a second layer, Landlock where the kernel has it (no opening a file to read or write it,
    no creating or removing one, no starting a program; TCP refused from ABI 4, kernel 6.7;
    abstract Unix sockets from ABI 6, kernel 6.12; pathname Unix sockets from ABI 9, kernel 7.1;
    below those, only the filter refuses them), `RLIMIT_DATA`, and `RLIMIT_AS` as the outer bound:
    the address space mapped at confinement, plus the data limit, plus a fixed headroom,
    which the helper can't raise. macOS:
    inherited descriptors closed from 3 up, then `sandbox_init` with the profile `(version 1)(deny default)`.
    Windows: an AppContainer with no capabilities, set by `CreateProcessW` before the helper's first instruction,
    with `LOCALAPPDATA` the only variable given and no fallback if it can't start, one container per helper,
    and that container's profile, made read-only to it before it starts (`read_only_profile`:
    its folder, files and registry keys), deleted when the helper ends,
    behind a bounded wait so a close or lock doesn't wait on it, or, if HoploDex ended first or the delete failed,
    at the next start (`sweep_profiles`), until which it stays on disk;
    a job object (kill on close, one process, UI limits, 2 GiB for the render helper and 512 MiB for the import helper);
    and process mitigations.
    - Known limits of the confinement ([007 research.md §11](../specs/007-document-preview/research.md),
      amended 2026-11-17, the owner's decision), Windows:
      a volume without ACLs (FAT32, exFAT, such as a USB stick holding backups) is open to a helper as to any process.
    - Known limits of the confinement ([007 research.md §11](../specs/007-document-preview/research.md),
      amended 2026-11-17, the owner's decision), Windows:
      whatever grants ALL APPLICATION PACKAGES (much of the registry, many system files,
      and the pipes and RPC or COM servers that admit any AppContainer) is open to a helper,
      since its AppContainer isn't a low-privilege one.
  - What can a render helper a hostile attachment took over still reach on each OS:
    files, file metadata, TCP and UDP, sockets, credential stores, and on kernels without Landlock?
    On Windows, can one helper reach another, and can a helper write anything in its AppContainer profile,
    its folder or its registry storage (the self-check's `profile` probe)?
  - On Windows the app, unconfined, deletes a helper's profile (`job.rs`:
    `Container`'s drop and `sweep_profiles`, both through `DeleteAppContainerProfile`).
    Can what a render helper a hostile attachment took over leaves there (a junction, a symbolic link,
    a hard link to a file outside, a file held open, a deep or wide tree) make that delete remove,
    change or follow anything outside the profile, or hold the app up beyond `DELETE_WAIT`?
    (Measured 2026-11: a junction is removed without being followed,
    which `deleting_a_profile_leaves_what_a_junction_in_it_points_to` keeps.)
    Can a folder another process plants under `Packages` steer `sweep_profiles` to delete a profile that isn't a gone helper's (#190)?
  - Does the filter's list cover the system calls of current kernels (a call it doesn't name is allowed),
    and does its allowance for `clone`, `mmap`, `fcntl`, `kill`,
    `tgkill` and `prlimit64` still hold only for what a helper needs?
  - Does a helper's memory bound (`RLIMIT_DATA` and `RLIMIT_AS` on Linux,
    the job's cap on Windows) end a render helper that a hostile attachment drives past it,
    or an import helper given an oversized spreadsheet, without a core or a Windows Error Reporting report,
    and with a clear error?
  - Does each child die with the app (`PR_SET_PDEATHSIG`, the job, `kqueue`)?
  - Are frames bounded both ways, and is each render-helper response refused from its length and tag alone
    (`helper_protocol::max_response` through `frames::read_frame_by_tag`) before its payload is read,
    from a render helper a hostile attachment took over too?
  - Can anything but the app start a helper mode
    (for example a desktop file or shell association passing `--import-helper`)?
    Is the mode harmless if one does?
- **Accepted:**
  - [008 research.md §22](../specs/008-hardening-batch/research.md): the macOS helper has no enforced memory cap.

## untrusted-images: photos

- **Code:** `src-tauri/core/src/models/photo.rs`; `src-tauri/core/src/services/photo_files.rs` (040: rewrites a picked JPEG or PNG and makes smaller copies); `src/features/databases/PhotoStorageChoices.tsx` (040); `src-tauri/core/src/commands/photos.rs`; `src-tauri/src/commands/photos.rs`; `src-tauri/core/src/services/attachments.rs`; `src/features/media/**`; `src/features/browse/FirearmThumbnail.tsx`; `src/features/firearms/FirearmRecordPage.tsx` (`PlateFigure`, the record pages' plate, which shows the designated photo's original); `src/features/slideshow/**` (030: shows every included photo's original, and draws it on a canvas to choose the caption's color); `src/features/restore/Comparison.tsx` (031: a backup's stored thumbnail); `src-tauri/core/src/services/restore/apply.rs` (`apply_with`: the caps on a photo or document copied from a backup or another database, or into an exported one, 031, 032, 037); `src-tauri/core/src/commands/restore.rs`; `src-tauri/src/commands/restore.rs` (`get_restore_thumbnail`, 031)
- **Ask:**
  - JPEG and PNG are decoded in the app's own process, unconfined (`models/photo.rs`,
    and `image` in `src-tauri/core/Cargo.toml`), with the `image` crate's 512 MiB budget for the decoded pixels,
    at most 16,384 pixels a side and `MAX_PHOTO_PIXELS` (134,217,728) in all,
    read from the header at add before any decode
    (a JPEG's from the frame marker `jpeg_frame` finds by passing over each segment by its stated length,
    which zune-jpeg's reading must equal), and for a JPEG over 64 megapixels,
    which zune-jpeg would decode through coefficient planes it allocates outside that budget if it were progressive or its first scan lacked a component,
    a decode of `baseline_copy`: one baseline frame whose first scan holds every component,
    with only the segments decoding needs, each exactly as long as it says (the other APPn and COM left out,
    since zune-jpeg reads some its own way), or a refusal.
    Is that bounded against decompression bombs and decoder bugs?
    zune-jpeg is handed every Extended XMP segment under another name (`without_extended_xmp`),
    and a decode runs without the session held (`add_photo_in_session`).
    Does every decode end, and can any keep a lock, sleep, shutdown or quit from completing?
    A JPEG of more than 100 scans is refused (`scan_count`, `MAX_JPEG_SCANS`):
    can zune-jpeg be made to decode more scans than that counts?
    Since no decode holds the session, are decodes still one at a time (`DECODING`), so their budgets don't add up
    when a compromised web view calls `add_photo` or `add_photo_from_path` repeatedly?
    Can zune-jpeg read `baseline_copy`'s copy, or a JPEG of 64 megapixels or fewer, other than as that walk does,
    and allocate planes past the budget?
    Should decoding move into the render helper as TIFF did?
  - Before it is stored, a picked photo is rewritten in the app's own process (040, `services/photo_files.rs`):
    its JPEG segments or PNG chunks are walked, EXIF, XMP, IPTC and Photoshop blocks are read for the location,
    compressed PNG text is inflated, and a video, or anything else appended that isn't a listed still picture, is cut.
    Is every length and offset a checked slice, every loop and recursion bounded (IFD chains, MPF entries,
    XML depth, inflated size, 1 MiB for all of one PNG's compressed text, camera data's values at twice its length), and can any input make it read past a segment, run without end or allocate
    without bound? Is location that is announced but can't be followed a refusal, never stored as picked,
    and can a location or a video be hidden where the walk doesn't look
    (a second block, extended XMP, text chunks, bytes after the picture)?
    Is the smaller copy decoded only through the caps below, and does it carry only what the setting keeps?
  - Viewing a still PNG with a rotation tag decodes it in the app's own process and writes a turned copy for
    the page (`view_photo`, `turned_png`), copying only the color chunks `iCCP`, `sRGB`, `gAMA`, `cHRM`,
    `cICP`, `mDCV`, `cLLI` and a fitting `sBIT` from it. Is it decoded only through the limits below, is the
    walk of its chunks bounded, are turns and adds one at a time (`DECODING`) with nothing of the photo held
    while waiting, when a compromised web view asks repeatedly, does no lock, sleep, shutdown or quit wait
    for one, and are no bytes sent once a close has begun?
  - Originals are shown in the main web view, which holds IPC.
    Is the type checked by content, not by name?
  - Does a list of photos, or a thumbnail, read no original (`PhotoSummary::COLUMNS`), so only the photo viewer,
    the record pages' plate (`PlateFigure`), the slideshow and export read one?
    Is every original the page shows given the type stored when it was checked by content (the slideshow,
    which has no summary, gives PNG or JPEG from the first byte, `useSlides.ts`), not left to the web view to guess?
    Does `get_photo_original` read a stored original's header and refuse one over `MAX_PHOTO_PIXELS` (134,217,728,
    512 MiB at 4 bytes a pixel in the web view), or one it can't read,
    before any of it leaves the backend (`check_shown`, which takes a JPEG's size from `jpeg_frame`)?
  - Is every stored thumbnail one HoploDex made (`Picture::thumbnail`, at most `THUMBNAIL_MAX_DIMENSION` a side),
    whatever photo it was made from, and does `get_photo_thumbnail` send the bytes as binary IPC,
    fetched once per photo however many browse tiles show it (`src/features/browse/FirearmThumbnail.tsx`)?
  - Beside the 50-per-owner cap (#98), is every photo and document judged against its byte cap (15 MiB,
    30 MiB) and its owner's 1 GiB total (a firearm's or an accessory's photos and documents together,
    a policy's documents alone: `require_total_room`,
    019 research.md §3) from the opened file's size before any of it is read, on every path (a drop's path,
    the picker's bytes, and `apply_restore`'s copy from a backup, 031, `apply_import`'s copy from another database,
    032, and `export_to_new_database`'s copy into the new one, 037, through the same `apply_with`,
    which holds each photo and document to the same caps and does not decode or classify it again),
    and is the read bounded at the size admitted (`services::attachments::read_attachment_file`)?
    Is a photo's type taken from its first bytes, not its name,
    and anything but JPEG or PNG refused before it is decoded?
  - Does `get_restore_thumbnail` (031) send only a stored thumbnail a backup holds, as binary IPC,
    and does the page show it only as an image (`src/features/restore/Comparison.tsx`)?

## database-files: opening, upgrading and restoring database files

- **Code:** `src-tauri/core/src/services/import_db/**`; `src-tauri/core/src/services/export_db.rs`; `src-tauri/core/src/commands/import_database.rs`; `src-tauri/src/commands/import_database.rs`; `src-tauri/core/src/commands/export_database.rs`; `src-tauri/src/commands/export_database.rs`; `src-tauri/core/src/db/mod.rs`; `src-tauri/core/src/db/upgrade.rs`; `src-tauri/core/src/db/migrations/**`; `src-tauri/core/src/db/raw_file.rs`; `src-tauri/core/src/services/rebuild.rs`; `src-tauri/core/src/session/rebuild.rs`; `src-tauri/core/src/session/upgrade.rs`; `src-tauri/core/src/session/pending.rs`; `src-tauri/core/src/commands/databases.rs`; `src-tauri/src/commands/databases.rs`; `src-tauri/core/src/commands/backups.rs`; `src-tauri/src/commands/backups.rs`; `src-tauri/core/src/services/backups.rs`; `src-tauri/core/src/services/machine_settings.rs`; `src-tauri/core/src/services/restore/**`; `src-tauri/src/lib.rs`; `src-tauri/core/src/services/file_permissions.rs`
- **Ask:**
  - Is the database an export makes (037, `services::export_db`) left as a closed, whole file: filled only through the save rules,
    its open marker cleared, no passphrase saved for it, and removed with its sidecars when the copy doesn't finish?
  - Does a file that takes a database's place get the old one's own permissions (`file_permissions::carry`, #420):
    the mode and POSIX or extended ACL on Linux and macOS, the DACL and its inheritance on Windows, never a null DACL,
    and never more than the old file allowed?
  - Does an open refuse a database a newer HoploDex wrote
    (an unknown `schema_migrations` name means `NewerVersion`) rather than upgrade or change it?
  - Does rotation delete only backups this computer recorded making of the open database,
    at its path and with its id (`machine.json`'s `madeBackups`, `MachineSettings::made_backups`,
    recorded by `make_backup` whether or not the database is in the recent list, and kept when it leaves the list;
    `locate_database` carries none to the new path, so a located database's earlier backups are never rotated)?
    A name carries only the first 8 digits of the id, and a copy keeps its database's id (a copy the user made,
    a backup opened as its own database, one from another of their computers),
    so neither may make another database's backups its own.
    Backups made on another computer or by 0.1.0 are listed and restorable (a restore still checks the id inside,
    `check_backup`) but never rotated.
    Does anything else delete or move files by the name's prefix without the user asking
    (`delete_all_backups` and a location change's `delete` or `move` take them at the user's request)?
  - Regression: code scanning alert 105
    (rotation deleting another database's backups by the first 8 digits of its id, or by a copied id).
  - Is a pending draft from another HoploDex version (#78) parsed safely?
  - Is the awaiting-upgrade slot unreachable by collection commands, and dropped on any open, lock,
    sleep, wake, shutdown or quit, and after this computer's idle time without input, with an upgrade under way left alone?
  - Does the before-upgrade backup's folder go through the `paths` checks,
    with an exclusive create and secure deletion of a partial file?
  - Restoring records (031): is a backup opened as a restore source only read-only
    (`SQLITE_OPEN_READ_ONLY` plus `query_only`, in SQLite's normal locking mode,
    so no journal is made beside it and another program can open it between reads), never written,
    and never held against another program?
    Is the open database's own file,
    a link to it and another name for it refused by file identity from `stat` before any open
    (closing any descriptor on it would drop SQLite's POSIX lock), and a file already open as a source refused?
    Is a backup of another database refused by its `database_id` (`RESTORE_NOT_THIS_DATABASE`), and does a damaged,
    truncated, empty, non-database,
    newer-layout or in-use file fail with its reason and leave the open database and its next save untouched?
    Is an older-layout backup read only through a copy made exclusively (`scratch::create`) in the app's cache folder,
    encrypted as the backup is, upgraded there, and securely deleted when its source closes,
    with the next start's sweep for a killed run (`restore::source::sweep`), and is free space checked first?
    It is only read, so it is checked without `cipher_integrity_check` (`db::check_read_copy`, #455):
    can damage in a page nothing reads matter?
    A copy just written from the open database (a passphrase change's, a new linked copy) and a restore's copy of
    a backup are checked without it too (`db::check_new_copy`), with `secure_delete` on, and an incoming changes
    file's database, whose signed length and hash are checked first, without it (`db::check_read_copy`).
    Does a lock, a sleep or a quit stop a restore only before its file is replaced, and *Move here* only before
    the copy's keys change (`remaining_waits_lock_test.rs`, `lock_test.rs`)?
    Can that sweep, run by a second copy of the app (single-instance),
    delete a copy another running instance still has open?
    At most five sources are open at once,
    and a sixth closes the one used least recently on the thread that installs it,
    its copy securely deleted off that thread, which a shutdown and a quit wait for (`Session::wait_restore_drops`);
    a process exit also waits, up to 30 seconds, for every such thread still running (`session::wait_for_tracked`;
    `session::spawn_tracked` covers the closed restore sources' secure deletes, the sources and comparison a screen lock or
    sleep takes out, the copy of a comparison or an older-layout open that a lock or sleep stopped, the half-made file of a passphrase change or a restore (moved to `.<file>.stopped` first) or a new linked copy that a lock or sleep stopped (a linked copy's is deleted on the thread making it when the app is exiting), and the first exchange cycle after a linked collection opens), since an exit under one that is using the
    database library crashes. Can a hung exchange folder or a slow secure delete keep an exit past 30 seconds, and does a
    `link-folder` thread (`apart`, not tracked) still running at exit touch the database library?
  - Importing from another database (032):
    is any HoploDex database, not only a backup of the open one, opened as the same read-only source (an `other` origin,
    `RESTORE_NOT_THIS_DATABASE` not applying), with the open database's own file still refused by file identity,
    so that the other file is never written, locked, journaled or held against another program by a list,
    a check or an apply, and its bytes and modification time are the same after a failed apply
    (`src-tauri/tests/import_db_sources_test.rs`, `import_db_apply_test.rs`)?
    Does a copy bring a record only through 031's apply,
    in one savepoint per batch that a refusal or a stop rolls back whole, through the save rules (limits,
    the 50-photo and 50-document caps, a nickname used here, the mount rules),
    and do malformed or crafted contents of the other file at most fail the import with a reason and never reach anything but that import's own savepoint?
    `RESTORE_NOT_THIS_DATABASE` is checked when a source opens, not when a command uses it:
    does anything depend on a source's origin after that (ipc-commands)?
  - Are test-only steps impossible in a shipped build (`upgrade-test-steps`, the `compile_error!` in `db/upgrade.rs` and the assertion in `src-tauri/src/lib.rs`)?
    Is `9000_e2e_upgrade_check` E2E-only?
  - Does a step that rebuilds a table (the first is `0004_policy_documents`, 019) keep every row, identifier and link,
    create every index and trigger again (the document-names index's among them),
    and run only inside the runner's transaction, after the backup in the older layout?
  - Can the page put in `machine.json` (recent paths, a recent entry's `exchangeFolder` (042, only from an `ExchangeFolder` pick),
    `backupLocations`, `madeBackups`, `pdfPreviewHold`,
    the opening setting, the log's `troubleshootingLog` and `troubleshootingLogNoticeShown`, the lock settings `lock`,
    `lockNoticeShown`, `passphrasePeriod` and a recent entry's `passphraseSavedAt` (044)) only what its commands admit
    (`set_appearance`'s two enums and the slideshow's two options, `zoom`'s steps, a location only from a pick,
    `update_lock_settings`' six times and a boolean, `update_passphrase_period`'s five lengths or none)?
    Does the migration `0016_remove_lock_settings` drop only the three lock columns, inside the runner's transaction,
    after the backup in the older layout?
    Does one an older or newer HoploDex wrote, or one left damaged, open no database,
    rotate no backup and use no folder the user didn't choose?
- **Accepted** ([009 research.md §19](../specs/009-upgrade-readiness/research.md)): an `fsync`-ignoring filesystem;
  the lock held while the upgrade question is open; the restored-from backup rotating out; case folding only for A to Z;
  a backup opened directly becoming its own database.
  These are integrity limits; reassess whether any is a security issue.

## linked-copies: changes files between linked copies (041)

- **Code:** `src-tauri/core/src/services/link/**`; `src-tauri/core/src/db/mod.rs` (`create_exchange`, the linked-copy refusal and the start of recording in `open_database`); `src-tauri/core/src/session/upgrade.rs` (the same after an upgrade); `src-tauri/core/src/db/upgrade.rs` (unlinking a backup opened directly, in the upgrade's transaction); `src-tauri/core/src/db/migrations/0015_linked_copies.sql`; `src-tauri/core/src/db/migrations/0018_content_digests.sql`; `src-tauri/core/src/services/restore/apply.rs` (`copy_photo`, `copy_document`, `restore_policy`); `src-tauri/core/src/commands/backups.rs` (no whole restore over a linked collection or of a linked backup); `src-tauri/core/Cargo.toml` (`ed25519-dalek`, `hpke`, `sha2`); `src-tauri/core/src/commands/error.rs` (`DATABASE_LINKED_ELSEWHERE`); `src-tauri/core/src/commands/linked_copies.rs` (the cycle, `compare_other_copy`, `apply_other_copy`: 042); `src-tauri/src/commands/linked_copies.rs`; `src-tauri/core/src/session/exchange.rs`; `src-tauri/core/src/session/mod.rs` (`let_waiters_in`, `anyone_waiting`, `trial_open`: a cycle's several holds of the mutex, and saving content hashes); `src/features/linked-copies/**` (names and dates other copies write are shown as text)
- **Ask:**
  - Is only the header, with any key replacement, read before the signature is checked,
    and is no database opened from a file that a current copy this one has accepted did not sign (041 FR-028)?
    Is a replaced signing key refused, but for what a moved copy wrote before its move?
    Are the header's counts and lengths checked against the file and its 16 MiB cap,
    and more than 64 key replacements refused as damaged before any signature is checked,
    and a link, folder or other non-regular file refused?
    Is each file opened once, following no link and never waiting (`scratch::open_no_follow`, so a FIFO put
    under a finished name can't hang a scan), with its type and length taken from that handle,
    and does a copy of its database take room checked first and no more than the signed database length (`folder.rs`)?
  - Is a header kept in memory only for a file of a copy this one knows, with a signature that verifies
    (`read::vouched`), so that planted headers of 16 MiB each use up nothing?
    Does it test whether a key replacement starts from a key the copy has had before it verifies any signature,
    so a header full of made-up replacements costs next to nothing,
    is each distinct replacement verified once in a read (`read::vouched`, `take_replacement`),
    does the writer refuse, taking no number, rather than write more than the 64 a header may carry (`write::replacements`),
    and does a read learning a copy from a notice read the folder again, so that copy's files are not refused as a stranger's?
    Does every scan read at most 1,000 files or 64 MiB of headers and list at most 100,000 names (`folder::scan_with`, `names`),
    and does a write that would act on a listing cut short (tidy, re-keying, pruning) refuse with `LINK_TOO_MANY_FILES` instead
    (`write::headers`)? Does a scan the desktop cycle runs (`folder::watching`) also read a writer's next 64 files,
    none below what is applied and none named for a writer this copy doesn't know, stop at every file when a lock, close or quit asks,
    and never read a file again while its size and time are unchanged (kept in memory only, in the open collection's `ExchangeState`,
    so a lock or close drops it and the next open starts empty; at most 100,000 files are remembered; a refusal for a signature
    stands only while the copies and notices it was checked against do; a file that could not be opened or read is not remembered, since that says nothing of its content) (042 FR-027)?
    Does the page list at most 100 refused files and count the rest?
    Is a waiting file of this copy's own told only by its name, its number and file id and this copy's own signature,
    and is one that doesn't open with its key passed over, never a reason a write fails (`write::own_waiting`, `reissue_without`)?
  - Can someone who reaches the exchange folder but is not linked read, alter, cut short, rename or plant a file
    that changes a collection, crashes or hangs a read, uses up memory or disk,
    or makes a write or a secure delete reach outside the folder?
  - Is each file's database keyed with its own random key, locked to each recipient
    and bound to the link, writer, number and file id, so it can't be moved to another file?
    Is any private key, or a waiting file's key, ever in a changes file or a new copy?
  - A backup of a linked copy holds that copy's keys: is it protected like the database itself,
    and unlinked when opened as a collection of its own (FR-008)?
    Do `check_backup`, `restore_backup` and the damaged-database restore refuse with `LINK_RESTORE_REFUSED`
    before anything is replaced, closed or written, when the open database, the database at the target path
    or the backup is linked; is that checked again at the apply;
    and does `refuse_replacing_linked`'s read-only keying of the target path with the backup's passphrase
    write nothing and keep no lock?
  - `compare_copy` and `apply_copy` (`link/mod.rs`, `open_other`) take another collection's file path and passphrase
    from the caller and copy that file beside the collection:
    is the other file only read (never written, locked or held), opened read-write only as the copy and securely deleted,
    and does its passphrase stay unstored?
  - Are the signing and receiving private keys (`link_self`) and each file key (`link_file`) read only where used,
    never logged, returned by a command or written to a changes file or a new copy?
    Are keys made only from the system's random source?
    Are the keys and copy names removed by an unlink, a removal, a key replacement or a backup opened on its own
    gone from the file and its journal as a deleted record is (FR-032)?
  - Do the exchange folder, a new copy's folder and another copy's file reach `services::link` only from a pick held under the
    session (`ExchangeFolder`, `CopyFolder`, `OtherCopy`), each checked with `Reach::check` (`WriteFolder`,
    `reachable_new_database`, `ReadFile`) and put back if refused, and is a new copy's file created exclusively (`scratch::create`)?
  - Is a key replacement taken only when signed by the replaced and the new signing key, once for a set of keys,
    and is a second, different one reported and held (FR-038, FR-039)?
  - Before a copy accepts a new, moved or removed copy, is nothing locked to it, applied from it, written or applied (FR-030, FR-036)?
    Are a removed copy's files refused, and are files it could read written again under new keys?
  - Does applying save only through the app's own save rules, in one savepoint that a refusal rolls back whole,
    and can a file do more than the app's own editing could? Names another copy gives are text to show as text.
    Does the veto asked just before the commit (`link::apply_unless`: a record form open in the session, or a folder file that
    wasn't there when the changes were listed) roll the whole apply back and leave the files waiting (`LINK_APPLY_VETOED`)?
    Is a change held back because it points at a declined one returned as a key, never applied, and left out of the summary?
    Before the passphrase window, `check_other_copy` (042) reads the picked file's metadata and, of a regular
    file that is whole 4,096-byte pages, its first 16 bytes: is nothing else read or written, is a pipe or a
    device never opened, and does the check run on the sandbox's reach first?
  - Is a photo's or document's saved content hash (`content_digest`, 042 SC-007) only ever made from the bytes this copy
    stores, never taken from a changes file, and dropped when those bytes change? Is a match check skipped only for a
    file whose database has no such table, asked after its signature is verified?
  - Is a cycle's work, now done in several holds of the session's mutex, still all on the session it began in, with a
    stop asked at the start of each, and is nothing applied that was compared before a save made between them?
  - Does an open refuse another installation's linked copy before anything is written, a move being the only way across?
  - Is the database of a file built beside the collection, never in the shared folder, and securely deleted,
    one a stopped process left included?
    Is a changes file securely deleted once no copy needs it, and all of them when the last copy unlinks (FR-033)?
  - The desktop half (042): does the exchange folder come only from a pick held under the session (`choose_exchange_folder`,
    `PickKind::ExchangeFolder`), checked with `Reach::check` and put back if refused, and never from a path the page names?
    Is the only thing written to check it a probe file (`.hoplodex-probe-<hex>`, created exclusively) that is deleted at once?
    Does the folder listing every 60 s only read names (`services::link::finished_names`), leaving each file to be opened under 041's rules,
    and does a cycle delete a changes file only through `link::write`'s tidy, of a file every copy has had or of a removed copy's,
    with `secure_delete_file`?
    Does a cycle run only as `OperationKind::Exchange` (at an open, a new file, a quiet stretch of 5 minutes after a save and
    `exchange_now`, the 1 s `exchange-clock` thread in `main.rs`), as do the writes the person asks for (making a copy as `OperationKind::MakeLinkedCopy`) and a comparison,
    stopped by a lock, a close, a sleep and a quit (the send at a close only by a sleep or shutdown),
    and can a slow or hung folder, or many files planted in it, hold the session's mutex or delay a lock or a close?
  - Is the summary of what changed, and the list of what applies with a settle (record labels, and a conflict's two field values, `Conflict.mine` and `theirs`, also held in `CompareHeld`'s rows), with each change's incoming value kept to tell a newer one (`ExchangeState`'s `others.seen` and `listed_others`: whole records for added ones, never sent to the page), kept in memory only, never in the database, the log or an event,
    and gone with the session (`session::exchange::ExchangeState`)?
    Do a close or lock write the unsent changes before the connection closes, only after the preview is ended and the page told to
    let go, and does a folder that can't be written never fail the close (`ops::send_at_close`, `ChooserNotice::ChangesNotSent`)?
    Does everything done in the exchange folder still run through `folder.rs`'s `apart`, so that a folder that hangs is given up on
    (at once on a stop, else after 3 or 20 s) and never holds up the clearing of the key (042 FR-011, 003 FR-037)? Does a thread
    left behind hold only paths and encrypted bytes, are no more than 32 left per folder, and does nothing forget a file's key when its
    removal was given up on?
    Over the scan limit, do a removal and an unlink delete by name only files named for a removed or known copy
    (`write::delete_named`, `delete_all`)?
    Does a sleep or shutdown that comes during that send stop it, even while another operation holds the slot (its own
    handle, `session::CloseSend`: no further chunk is copied into the changes file and nothing is published), so it
    never holds the database open and keyed into the sleep, and does the close then wait for a stopped exchange
    (a comparison's scratch copy and keyed connection) to unwind?
  - `move_linked_copy_here` takes a path only from the recent list or a pick held with nothing open (`PickKind::DatabaseFile`),
    and asks the passphrase in the native dialog; does it write nothing else before the passphrase is proved (`link::move_here`)?
  - Comparing with another copy (042 FR-022 to FR-026): is the file picked only through `choose_other_copy_file`'s grant,
    the open collection's own file refused by file identity, the copy made beside the collection under its own name
    (`.compare-<database id>-<hex>.hoplodex`, created exclusively) and securely deleted, its connection dropped first,
    on discard, apply, lock, close and quit, one a stopped process left included? Are only the file's contents copied (not its
    permissions), outside the session's lock, and nothing held if a lock, screen lock or sleep came meanwhile?
    Do they interrupt its check and upgrade (`db::stoppable`), and is a stopped copy's connection closed before the copy
    is deleted on a tracked thread? Is the other copy's passphrase typed only in the
    native dialog and never kept, and is a file under one page refused as unreadable?
  - Do logs stay free of copy names, record text and identifiers?
- **Accepted** ([041 spec, "Threat model and attack surface"](../specs/041-copy-changes/spec.md#threat-model-and-attack-surface),
  the owner's approval): whoever holds a linked copy and its passphrase can act as that copy until it is removed;
  removal takes nothing back that was already read; a false replacement of a new copy's first keys shows only when
  the real copy opens; anyone who reaches the folder sees identifiers, public keys, file numbers and sizes.
  Secure deletion is best effort where the folder keeps versions ([041 spec, "Deleted is gone"](../specs/041-copy-changes/spec.md#deleted-is-gone)).

## flatpak: the Flatpak sandbox and its portals

- **Code:** `flatpak/io.github.exodious.HoploDex.yml`; `scripts/flatpak/manifest.test.ts`; `scripts/flatpak/contents.mjs`; `src-tauri/core/src/services/sandbox.rs`; `src-tauri/src/services/chooser.rs` (`SandboxChooser`, `uses_the_portal`); `src-tauri/src/main.rs` (`native_chooser`); `src-tauri/core/src/services/keyring/portal.rs`; `src-tauri/src/platform/linux.rs`; `src-tauri/src/services/preview/sandbox_probe.rs`; `src-tauri/core/src/commands/error.rs`; `src-tauri/src/commands/documents.rs` (`portal_open_directory`, `portal_open_uri`)
- **Ask:**
  - Does the manifest grant no permission beyond 011 research.md §4's table, as `manifest.test.ts` enforces?
  - Does Show log file reach only `OpenURI.OpenDirectory`,
    with a read-only descriptor of the log file (`commands/documents.rs`, `portal_open_directory`)?
  - Is `OpenURI.OpenURI` (`portal_open_uri`, through `Opener::open_url`) reached only by `open_project_page`,
    with only `ProjectPage`'s fixed addresses and no options,
    and does it need no permission beyond 011 research.md §4's table (#256)?
  - Is every write location checked against `Reach` first?
    Can `HostPaths`' mapping of a Documents-portal path be steered outside the grants?
  - Does every chooser Rust opens but the import's files and the export's folder open GTK's own (`SandboxChooser`),
    which sees only the sandbox and makes no Documents-portal grant,
    so no grant is made where `Reach` can only refuse the path,
    leaving the portal to those two and the web view's file input for an attached photo or document?
  - Whether the keyring uses the Secret portal, never the Secret Service, is `key-passphrase`'s.
  - Is the Inhibit portal reached only by `listen_to_session_monitor` (`platform/linux.rs`, #355):
    one `CreateMonitor` with fixed tokens and no window, then `QueryEndResponse` for that monitor's session,
    with no inhibition taken and no permission beyond 011 research.md §4's table?
  - Does the web process match 011 research.md §9's arguments with the sandbox on?
  - Does the bundle carry only what `contents.mjs` allows?
- **Accepted** ([011 research.md §20](../specs/011-flatpak/research.md)):
  - What a compromised process reaches:
    `<Documents>/HoploDex`, the drives, its own saved passphrases, logind and the screen savers.
  - A user's `flatpak override` widens that.
  - The Documents portal remembers copies.
  - Each file or folder picked through the Documents portal's chooser (an import's spreadsheets, an export's folder,
    an attached photo or document, picked in the web view's file input) is granted to the app for good:
    read and write, a folder's whole tree, through restarts, logouts and reboots, adding up over time,
    all listed under `/run/user/<uid>/doc/` to code in the app's or the network process (not the web process),
    and passable to another Flatpak app.
    The app can't revoke a grant (the portal refuses it);
    the user can, with `flatpak permission-reset io.github.exodious.HoploDex` and a log out and in,
    as the release notes say (code scanning alert `flatpak/cwe-272` on `Reach::check_portal`).
  - The runtime ends with GNOME 51 (#129).
  - The `.flatpak` file is unsigned (#19).
- **Rerun:** the Flatpak check (`docs/development/flatpak.md`, "The Flatpak check").

## single-instance: one running instance

- **Code:** `src-tauri/src/main.rs` (the `tauri_plugin_single_instance` plugin, `show_main_window`, the `RunEvent::Reopen` arm and `setup()`'s start-up sweeps); `src-tauri/src/hand_off.rs`; `src-tauri/Cargo.toml` (`tauri-plugin-single-instance`); `scripts/single-instance-check.py`; `scripts/flatpak/single-instance-check.sh`
- **Ask:**
  - Does a second start exit in the plugin's setup,
    before anything at start-up touches a web view's data folder (the main web view folder's `secure_delete_dir`,
    `surface::clear_data_directory`, macOS's earlier WebKit folders) or the opened documents' cache (#231)?
    Does the single-instance check (`scripts/single-instance-check.py`, run on the Linux,
    Windows and Flatpak release builds in CI, #274) fail when it doesn't?
    Can the check reach anything of a real user's:
    does it give the app on Linux only throwaway folders and a private session bus that starts no service,
    does it refuse on Windows (where a release build uses the account's own folders) when HoploDex is running or its settings or cache folder exists for the account,
    and delete only those two, and does its Flatpak wrapper refuse anywhere but the dev container or an opted-in runner?
  - Does the running instance ignore what a second start sends (its arguments and working folder),
    and only ask for the main window to come to the front?
    A second start that hands off while the first is still starting is only held until the window can be brought forward (`hand_off`, #410).
    (A Wayland compositor that blocks focus stealing may show a notice instead,
    since the plugin doesn't pass on the launcher's activation token.)
  - Who can reach each OS's channel,
    and what can they do through it beyond bringing the window forward or keeping a second HoploDex from starting?
    On Linux, the session bus name `io.github.exodious.HoploDex.SingleInstance` (a process of the user's session;
    inside the Flatpak the app owns it under its own app id, with no permission beyond 011 research.md §4's table).
    On Windows, the session's named mutex and a hidden window found by its class and title, sent `WM_COPYDATA`.
  - Is the plugin in every shipped Linux and Windows build, the Flatpak's included,
    and left out only of E2E and debug builds (`tauri dev`,
    human testing)? macOS builds leave it out and have no single-instance channel:
    macOS reuses the running app when it is opened again,
    and `RunEvent::Reopen` calls `show_main_window` to restore a minimized window.
    What does a second macOS copy started with `open -n`, or by running the binary inside the `.app`,
    do to the running one when its `setup()` clears the web view data folders and runs the start-up sweeps
    (`backups::sweep_unfinished`, `restore::source::sweep`, `MachineSettings::sweep_hold_leftovers`):
    does it reach anything beyond those folders and its own leftovers (the database,
    a backup the running copy is still writing, a restore source's upgraded copy it has open, a decrypted copy,
    the opened documents' cache, a keyring entry)?

## logging: what the log carries

- **Code:** `src-tauri/core/src/logging.rs` (and every `log::` call in the backend); `src-tauri/core/src/logging/**`; `src-tauri/core/src/commands/troubleshooting_log.rs`; `src-tauri/src/commands/troubleshooting_log.rs`; `src-tauri/core/src/models/troubleshooting_log.rs`; `src-tauri/tests/log_contents_test.rs`; `src-tauri/tests/log_lines_test.rs`; `src-tauri/core/src/commands/documents.rs`; `src-tauri/src/commands/documents.rs` (`Opener::reveal`); `README.md` (what it says about the log); `flatpak/io.github.exodious.HoploDex.metainfo.xml` (what it says about the log); `src/features/app/TroubleshootingLogSection.tsx`; `src/features/databases/DatabaseChooser.tsx` (the log's notice)
- **Ask:**
  - Do the linked copies' log lines (042: `exchanging changes`, `exchanged changes` with a `Cycle` code, `changes could not be sent at a close`,
    `a copy to compare couldn't be made`, `a scratch copy couldn't be deleted`) carry only fixed text, a code or OS error text,
    never a copy name, a label or a path?
  - Do the restore commands' log lines (031) and the import commands' (032:
    `opening an import source`) carry only fixed text, durations and a path's shape,
    never a backup's or another database's name or path, a record's value,
    a count of the user's records or a passphrase?
  - Does each line hold only fixed text, HoploDex's own codes, OS error text and codes,
    durations and path shapes (013 FR-016)?
    `tests/log_lines_test.rs` catches a path printed the usual ways and `tests/log_contents_test.rs` covers the journey it walks;
    for every other line, and every failure path neither reaches, what can each interpolated `{err}` or value print?
    Could any carry a record's value, a name of a database, backup, folder, photo or document, a user name,
    a draft's text, a passphrase, a count of records or a row id?
  - Do serde errors go through `logging::json_error`, database errors through `logging::db_error`,
    `OpenError::for_log` or `UpgradeError::for_log`, and paths through `logging::place`?
    Can `place`'s shape show a name:
    a user name under a kept root, a server's or share's name, an extension off its short list?
  - Does the file take only HoploDex's own targets, whatever the level,
    and do debug lines stay out of standard error and the journal (013 FR-019, FR-026)?
  - With no `HOPLODEX_LOG`, can a failed start write to or delete the log's files before the saved choice is read
    (`logging::start_for_variable`)?
    What can a failed `setup`'s error print through `logging::startup_failed`?
  - Does each line about a portal's reply, and the Secret portal's reason that the keyring logs,
    give only fixed text and the D-Bus error's name (`logging::portal_error`, `DesktopPortal::retrieve_secret`),
    and never a path, a secret or an error's message?
    Does any line repeat once per record, which would count them?
  - Does a release build's panic reach every output as its location alone (`logging::panic_location_only`,
    first in `main()`), with no hook that prints its message and, on Windows, still ending the process (013 FR-027)?
  - Can the default outlive 0.x (`logging::default_on`), or a raise save a choice or outlast the run (013 FR-001,
    FR-004, contracts/tauri-commands.md)?
  - Are the file's limits kept: at most 2 MiB and one rotated file, with no line longer than 4 KiB,
    deleted 14 days after it was made, deleted when turned off and at a start with the log off?
    Is it created exclusively and never followed through a planted link?
    Is it created only readable by this user on Unix?
  - Do the troubleshooting log's three commands (unscoped) touch no database,
    return a state and a path but never the file's contents,
    and leave `show_troubleshooting_log` no choice of what it shows?
    It takes no argument, and the only path is Rust's.
  - Is the file out of every backup and export?
  - Outside a Flatpak, does Show log file reach only `tauri_plugin_opener::reveal_item_in_dir`
    (`FileManager1.ShowItems` on Linux, the OS's file manager on macOS and Windows) or,
    on Linux and macOS where that fails, the log's folder through `xdg-open` or `open`, with only Rust's path?
    On any route, can a link planted at the log's name make it show or hand over anything else?
  - `HOPLODEX_LOG` is read from the environment at each start and outranks the saved choice for that run,
    `off` included (`logging::decide`).
    Can it save a choice or delete a file?
    Who else can set it (a launcher, a desktop file, `flatpak override --env`),
    and what do they gain from a raised level the user turned off and isn't told about?
  - Do the helpers and the sandbox probe log nothing,
    open no file and not receive `HOPLODEX_LOG` (`env_clear` in `services/helper/handle.rs`)?
    The parent logs for them (013 FR-031).
  - Does what the app, the README and the store listing say about the log stay no wider than the tests and this review support:
    what it is designed to leave out, not what it never contains (013 FR-021, FR-022)?
- **Accepted** ([013 research.md §9](../specs/013-troubleshooting-log/research.md);
  standard error and the journal since [011 research.md §20](../specs/011-flatpak/research.md)):
  - The log reaches standard error or the journal on every OS.
  - The file is plain text, readable by the same OS user and anything running as them.
  - OS error text is written as it comes, with only the home folder replaced.
  - A compromised main web view can turn the log on or off and raise the level, without reading it.
  - A file's age is checked only at a start, so one past 14 days stays while the app is closed or a run is left open,
    and through a run under `HOPLODEX_LOG=off`.
    Where the file system doesn't record when a file was made, each start's new lines reset its age.
    The notice's and store listing's "up to 14 days" doesn't say so;
    the README says only that an old file goes at the next start.

## shipped-build: what only test and E2E builds may contain

- **Code:** `src-tauri/Cargo.toml` (`[features]`, `[patch.crates-io]`); `src-tauri/core/Cargo.toml` (`[features]`); `src-tauri/build.rs`; `src-tauri/core/build.rs`; `src-tauri/src/lib.rs` (the refusals of `mock-keyring`, `test-kdf` and `upgrade-test-steps`); `src-tauri/core/src/lib.rs` (the `*_FEATURE` values they read); `src-tauri/core/src/db/cipher.rs`; `src-tauri/core/src/db/upgrade.rs`; `src-tauri/src/app_dirs.rs`; `src-tauri/core/src/session/idle.rs`; `src-tauri/core/src/services/keyring.rs`; `src-tauri/core/src/services/chooser.rs` (`E2eChooser`); `src-tauri/core/src/services/disk_space.rs` (`HOPLODEX_E2E_NETWORK_FOLDER`); `src-tauri/core/src/services/consent.rs` (`E2eConsent`); `src-tauri/core/src/commands/documents.rs` (`E2eOpener`); `src-tauri/src/commands/documents.rs` (the `app_opener` cfg `build.rs` sets); `src-tauri/core/src/services/passphrase_dialog/e2e.rs` (`E2eDialog`); `src-tauri/core/src/services/preview/availability.rs`; `src-tauri/src/services/preview/availability.rs` (`HOPLODEX_E2E_PDF_PREVIEW`); `src-tauri/src/pinch.rs` (`pinch`); `src-tauri/core/src/session/upgrade.rs` (`phase_wait`); `src-tauri/core/src/services/backups.rs` (`e2e_hold`, `HOPLODEX_E2E_COPY_DELAY_MS`); `src-tauri/src/main.rs` (the `e2e`-only `tauri://drag-drop` listener, which hands the specs' drops to `drops::record`, the `e2e`-only `e2e-emit` capability, which grants the page `core:event:allow-emit`, the `e2e`-only `e2e-pinch` listener, which pinches the main web view on every OS through `pinch::pinch`, and the `cfg` that picks `E2eChooser` or `native_chooser`'s `SandboxChooser` or `NativeChooser`); `src-tauri/vendor/**`; `scripts/check-no-webdriver.mjs`; `scripts/check-package.mjs`; `scripts/build-appimage.sh`
- **Ask:**
  - Does the app still build `hoplodex-core` with its default `desktop` feature,
    which holds the OS keyring store and the helpers' confinement?
    A build of the core without it saves passphrases to whatever store the calling program set in `keyring-core`,
    and has no helper entry points.
  - Is `e2e` still the only thing that brings `tauri-plugin-wdio-webdriver` (`cargo tree`)?
    `flatpak-check` and `keychain-check` (the E2E build with the OS keyring, for the real-keychain journey) imply it.
  - Is every marker absent from every shipped binary and installer, on each OS?
    The package jobs check the release binary they built on each OS (#19).
    Is every published package built by a job that runs one of these checks?
  - Should the markers in `check-no-webdriver.mjs` cover every E2E-only `HOPLODEX_E2E_*` name in the backend
    (`app_dirs.rs`'s `HOPLODEX_E2E_CONFIG_HOME`, `_CACHE_HOME`, `_DOCUMENTS` and `_HOME` among them)?
  - Are `E2eConsent` (which answers every consent without the native dialog), `E2eOpener`, `E2eDialog`
    (`passphrase_dialog/e2e.rs`, which reads a queue file and logs what it shows),
    `phase_wait`'s and `e2e_hold`'s holds and every `HOPLODEX_E2E_*` read built only with `e2e` (or, for `E2eOpener`,
    only where `build.rs` leaves out `app_opener`)?
  - Are the E2E chooser (`E2eChooser`, which answers every chooser Rust opens from a queue file),
    the stand-in share (`HOPLODEX_E2E_NETWORK_FOLDER`,
    which only makes an export there ask) and the listener that hands the page's own `tauri://drag-drop` events to `drops::record` as drops
    (`main.rs`) and the `e2e-pinch` listener with `pinch::pinch` (`main.rs`, `pinch.rs`) built only with `e2e`?
    Either in a shipped build would let the page choose what the backend reads or writes.
  - Does `mock-keyring` alone still refuse Tauri's `custom-protocol` at compile time
    (the assertion in `src-tauri/src/lib.rs`), so its in-memory keyring reaches a packaged build only with `e2e`,
    which the checks above refuse?
  - Do `test-kdf` (1,000 iterations; the `compile_error!` in `db/cipher.rs` and the assertions in `src-tauri/src/lib.rs`) and `upgrade-test-steps` still refuse `custom-protocol` and `e2e` at compile time?
    `tauri build` turns on Tauri's `custom-protocol` alone, not the app's,
    so the guards test `not(dev)` (tauri-build's cfg for it):
    does every packaged build still fail to compile with either feature?
    `tests/feature_guards_test.rs` checks the library with all three and Tauri's `custom-protocol`, on Linux,
    and fails unless each guard stops it.

## unsafe-ffi: unsafe Rust and platform FFI

- **Code:** (every backend file with `unsafe`) `src-tauri/core/src/allocator.rs`; `src-tauri/core/src/commands/documents.rs`; `src-tauri/core/src/db/cipher.rs`; `src-tauri/core/src/db/raw_file.rs`; `src-tauri/core/src/services/backups.rs`; `src-tauri/core/src/services/crash_reports.rs`; `src-tauri/core/src/services/disk_space.rs`; `src-tauri/core/src/services/file_permissions.rs`; `src-tauri/core/src/services/helper/confine.rs`; `src-tauri/core/src/services/helper/job.rs`; `src-tauri/core/src/services/preview/helper.rs`; `src-tauri/core/src/services/rebuild.rs`; `src-tauri/core/src/services/sandbox.rs`; `src-tauri/core/src/services/scratch.rs`; `src-tauri/core/src/services/secure_delete.rs`; `src-tauri/core/src/session/mod.rs`; `src-tauri/src/commands/documents.rs`; `src-tauri/src/drops/linux.rs`; `src-tauri/src/drops/macos.rs`; `src-tauri/src/drops/windows.rs`; `src-tauri/src/pinch.rs`; `src-tauri/src/platform/core_dumps.rs`; `src-tauri/src/platform/macos.rs`; `src-tauri/src/platform/windows.rs`; `src-tauri/src/services/chooser.rs`; `src-tauri/src/services/crash_reports.rs`; `src-tauri/src/services/main_navigation.rs`; `src-tauri/src/services/passphrase_dialog/native/appkit.rs`; `src-tauri/src/services/passphrase_dialog/native/gtk.rs`; `src-tauri/src/services/passphrase_dialog/native/win32.rs`; `src-tauri/src/services/preview/availability.rs`; `src-tauri/src/services/preview/sandbox_probe.rs`; `src-tauri/src/services/preview/surface/linux.rs`; `src-tauri/src/services/preview/surface/macos.rs`; `src-tauri/src/services/preview/surface/windows.rs`; `src-tauri/src/window_controls/macos.rs`; `src-tauri/src/window_controls/windows.rs`
- **Ask:**
  - Does each `unsafe` block's `SAFETY` comment hold?
  - `session::Tracked::start` registers `wait_for_tracked` once through the C runtime's `atexit` (declared `unsafe extern "C"`,
    since `libc` is Unix-only): does the callback only read a static counter and sleep, never unwind or touch the database,
    a lock or the allocator, wait at most `EXIT_WAIT` (30 seconds), and run before SQLCipher's teardown on each OS?
    Does the global allocator (`allocator.rs`) only pass `System` the caller's layout,
    and wipe no byte outside the block it is freeing?
  - Check ObjC and WebKit SPI on macOS;
    COM and Win32 (DACLs, including `job.rs`'s `read_only_profile` and the `LocalFree` of what `GetNamedSecurityInfoW` and `SetEntriesInAclW` allocate;
    registry keys, `read_only_key`'s `RegEnumKeyExW` into its 256-unit buffer; job objects, AppContainers, WebView2;
    `platform/windows.rs`'s `SetWindowSubclass` and `DefSubclassProc` on tao's window,
    `EnumThreadWindows` with its `found` counter, and `ShutdownBlockReasonCreate`);
    GTK and WebKitGTK (including `SandboxChooser`'s `FileChooserDialog`, destroyed in its own response handler);
    and libc (Landlock, the seccomp filter, `prctl`, descriptors,
    the `NonNull` in `db/raw_file.rs` from CodeQL alert 68, and `services/rebuild.rs`'s `sqlite3_memory_used`).
  - `main_navigation::link_preconnect_off` (Linux) looks up seven WebKitGTK functions by name with `dlsym(RTLD_DEFAULT, …)`
    and `transmute_copy`s each to a hand-written `extern "C"` type
    (`webkit_settings_get_all_features`, `webkit_feature_list_get_length`, `webkit_feature_list_get`,
    `webkit_feature_get_identifier`, `webkit_settings_set_feature_enabled`, `webkit_settings_get_feature_enabled`,
    `webkit_feature_list_unref`).
    Does each declared signature match WebKitGTK 2.42's (`gsize` as `usize`, `gboolean` as `i32`,
    a list owned by the caller until `unref`, a feature valid only while the list lives),
    does a missing symbol return `Err` before any pointer is used,
    and is `settings` the live main web view's, on the main thread?
    On macOS, does `webkit_switches::link_preconnect_off` send each SPI selector
    (`_features`, `_setEnabled:forFeature:`, `_isEnabledForFeature:`) only after `respondsToSelector:`?
  - The drag refusal (`drops`): does Linux's `drag-data-received` emission hook read only the values GLib passes for that signal,
    and write no byte beyond the selection data's own `length` in a buffer GTK owns?
    On macOS, is `performDragOperation:`'s replacement installed once,
    with wry's implementation saved before the swap and called with the same signature?
    On Windows, does `wrap` take its own reference to the target in `OleDropTargetInterface` before `RevokeDragDrop`,
    and does `AppDragFilter` pass OLE's arguments and out-parameters to wry's target unchanged?
    On Windows, `wrap` reads `OleDropTargetInterface` from windows WebView2's browser and GPU processes own,
    which another process can set:
    is the pointer there followed only once `ours` shows it is this executable's own COM object,
    and can a value another process planted (any heap word that points into the image) pass `ours`?
  - Does `disk_space::on_network` pass `statfs` (Linux, macOS) a NUL-terminated path and read the struct only after a 0,
    and `GetDriveTypeW` (Windows) a NUL-terminated root that outlives the call?
  - Is `set_var` called only before any thread starts?

## build-ci: what can change what ships, or the repository

- **Code:** `.github/workflows/**`; `.github/actions/**`; `.github/dependabot.yml`; `.github/codeql/**`; `.github/release-notes.md`; `scripts/ai-security-review.mjs`; `scripts/check-package.mjs`; `scripts/check-linux-install.sh`; `scripts/release.mjs`; `src-tauri/tauri.conf.json` (`bundle`: `targets`, `linux`, `macOS`); `src-tauri/tauri.bundle.conf.json`; `src-tauri/tauri.linux-packages.conf.json`; `src-tauri/packaging/hoplodex.desktop`; `src-tauri/build.rs`; `src-tauri/core/build.rs`; `src-tauri/core/Cargo.toml`; `.cargo/config.toml`; `vite.config.ts`; `scripts/licenses/*.mjs` (`vitePlugin.mjs` and what it imports, which run `git` and `cargo` while the page is built and write `notices.json` and its `program` block, the build's commit, read from git or from `notices.mjs`'s `COMMIT_FILE`); `scripts/build-appimage.sh`; `flatpak/**`; `scripts/flatpak/build.sh`; `scripts/flatpak/check.sh`; `scripts/flatpak/checkManifest.mjs`; `scripts/flatpak/guard.mjs`; `scripts/flatpak/env.sh`; `scripts/single-instance-check.py` and `scripts/flatpak/single-instance-check.sh` (run in the Linux, Windows and Flatpak package jobs after the build, before the package is kept); what `scripts/flatpak/check.sh` runs in the release Flatpak job: `scripts/flatpak/keyring-daemon.sh`, `scripts/flatpak/openuri_mock.py`, and the E2E files `e2e/support/flatpak.ts` (`buildAndInstallCheck`, `makeBundle`, `exportNewCommit`), `e2e/support/build.ts`, `e2e/run-e2e.mjs`, `e2e/wdio.conf.ts` and `e2e/specs/flatpak.e2e.ts`, and what they import, and the examples they build: `src-tauri/examples/flatpak_keyring_read.rs` (which `buildKeyringReader` builds and the journey runs) and `src-tauri/examples/human_seed.rs` with `src-tauri/examples/support/*.rs` (which `buildApp` builds); `scripts/flatpak/sources.mjs`; `scripts/flatpak/sources.test.ts`; `scripts/ci-actions.test.ts`; `tools/plate-tuner/**`; `package.json` (scripts, `allowScripts`, `overrides`), `package-lock.json`; `audit-ci.jsonc`; `audit-deprecated.json`; `audit-openssl.json`; `scripts/check-openssl-advisories.mjs`; `scripts/check-npm-deprecated.mjs`; `scripts/check-npm-licenses.mjs`; `Dockerfile` (`NODE_VERSION`, `NPM_VERSION`, `FLATPAK_BUILDER_TOOLS_COMMIT`); `scripts/windows/vcpkg/vcpkg.json`; `src-tauri/deny.toml`; `src-tauri/core/deny.toml`; `site/**` (what `pages.yml` publishes)
- **Ask:**
  - Do workflows take least privilege, avoid `pull_request_target`, receive untrusted input only through `env`,
    pin actions (#72), set `persist-credentials: false`, and expose no secrets on pull request events?
  - Can no code change skip the audit (`audit.yml`'s skip rule, #142),
    or `ci.yml`'s jobs (`.github/actions/scope`'s Markdown-only rule),
    including the packages jobs' `check-no-webdriver.mjs`?
    Does `FLATPAK_PATHS` still cover what the Flatpak check protects (the Flatpak's keyring store `services/keyring/`,
    the troubleshooting log's `logging` and its command included),
    and the list in `docs/development/flatpak.md` that `scripts/ci-actions.test.ts` checks it against?
  - Are caches saved only by pushes to `main` (`.github/actions/setup`)?
    Do the runs that only restore them (a pull request,
    the release workflow's tag run and its `workflow_dispatch` dry run) restore only what `main` saved,
    so no pull request or other branch can plant a dependency, toolchain or OpenSSL build that `main` or a release uses?
    Is the Windows OpenSSL that `main` cached all a published package takes from a cache?
    Is vcpkg fetched and built only at the commit `builtin-baseline` pins (`scripts/windows/vcpkg/vcpkg.json`)?
  - CodeQL doesn't scan workflows (no `actions` language), `vite.config.ts`,
    `vitePlugin.mjs` or `scripts/` (`.github/codeql/codeql-config.yml`).
    Does this review cover them?
  - Does every dev server that can write to the tree need a per-run token and bind to `localhost` (#70)?
  - Is the vendored crate built only under `e2e`?
  - `package.json`'s `allowScripts` names the dependencies whose install scripts npm runs (`esbuild`, at exact versions;
    `edgedriver` and `geckodriver`, which only download browser drivers the E2E runs don't use, are left out).
    Does every `npm ci` that builds or tests run under an npm that honors it, so no other dependency's script runs?
    Does each named one still need its script,
    what does each script fetch or run at `npm ci` beyond what the lockfile's integrity covers,
    and does any of it reach a job that builds a published package?
  - `.github/actions/setup` installs the exact npm the `Dockerfile`'s `NPM_VERSION` names,
    moved by hand like the actions (#72), in every job that uses it,
    the release workflow's package jobs included (`scripts/ci-actions.test.ts` fails on a range).
    Does any job that builds a published package run another npm, or take one the registry serves at run time?
  - In the release Flatpak job, `test:flatpak` (`scripts/flatpak/check.sh`) builds and installs the check variant
    (`flatpak-check`, which brings WebDriver) after `bundle:flatpak` built the shipped bundle and before "Keep the Flatpak" uploads it.
    Can the check variant, or anything `check.sh` and what it runs write,
    reach the uploaded `flatpak/out/HoploDex-*-x86_64.flatpak` or `build.sh`'s repository and build folder?
    Are the variant's repository, its bundles and its remote kept apart (`$state/check`),
    and does the `flatpak-builder` state they share matter?
  - The single-instance check (#274) runs the release binary, or the installed Flatpak through `flatpak run`,
    in the Linux, Windows and Flatpak jobs after the build and before their "Keep" steps upload the package,
    a release run's included.
    Can it, or the app it starts, write to what those steps upload (the `.deb`, `.rpm`, NSIS installer,
    `flatpak/out/HoploDex-*-x86_64.flatpak`) or to `build.sh`'s repository and build folder?
    Does its `single-instance` apt set (`.github/actions/apt`), installed before the build, change what the build links?
  - Does `codeql.yml`'s empty macOS result (a `security-events: write` job that uploads SARIF, #485)
    run on pull requests only, so it can't close the macOS alerts on `main`,
    and does `ai-security-review.mjs reviewed` refuse a release commit whose only macOS analysis is such a result?
  - Is the Flatpak built offline from the committed source lists?
    Does `scripts/flatpak/sources.mjs`
    (run on the committed lists by `npm test` through `scripts/flatpak/sources.test.ts`) still accept only the `inline`,
    `script` and `shell` entries the pinned generators write, where they write them,
    and every package's source only where its generator puts it,
    so no entry writes into the checkout or runs a command they don't?
  - Does `scripts/ai-security-review.mjs` change code scanning only as the skill says:
    uploads only to a branch or `refs/pull/<n>/head`, under the fixed `TOOL` and `CATEGORY`,
    with only introduced findings on a pull request (its annotations are public);
    dismissals only through `carry-dismissal`, from an alert already dismissed?
    Does `upload` report an open alert an upload left out (which closes it)?
    Does `gate` count every tool's open critical and high alerts, Dependabot,
    secret scanning and draft or triage advisories,
    exempting only a draft whose every vulnerability is patched in exactly the version being released,
    and printing no advisory's text but its GHSA id?
  - The release workflow (`release.yml`, #19):
    does it draft a release only on a `v*` tag,
    which only the repository's admins can create (a `workflow_dispatch` run, a dry run or a promotion rehearsal,
    drafts nothing), and never publish it?
    Do only its draft and promote jobs hold `contents: write`, the draft job only after every other job passed,
    and the promote job only after the review and the audit passed?
    Does it refuse to draft unless `ai-security-review.mjs reviewed` finds the release review's upload for exactly the tagged commit,
    on `main` (the one branch CodeQL analyzes), as the newest review there,
    with a real CodeQL scan of its macOS Rust on `main` (#485),
    with the commit still `main`'s head and no critical or high code scanning or Dependabot alert open?
    Does `ci.yml`'s `release` input change only what `docs/development/ci.md` says (the E2E profile, the refusal tests,
    one retry of a failed macOS spec file, both Flatpak checks, keeping the packages)?
    Do a pull request's own `pr-packages-*` uploads (7 days, unsigned,
    so someone can try a change before merging) stay separate from the release's `packages-*` artifacts,
    so the draft job can never take one, and hold nothing but what the package jobs built?
    Does every published file come from a package job of this run, never a cache,
    the draft job taking only the artifacts those jobs keep,
    each by the id its upload returned through `ci.yml`'s outputs, and stopping on a missing one, or,
    for a final tag on a published release candidate's commit, from that candidate's immutable, attested release,
    each file uploaded by `github-actions[bot]`, passing `gh release verify-asset`,
    from a release run of the candidate's tag that passed on the same commit, and matching its `SHA256SUMS`,
    with any failure stopping before the draft?
    Can anything but a published release make a final tag promote (a draft candidate, one on another commit,
    a rehearsal's input)?
  - Does `scripts/release.mjs` tag only in its last step,
    after every earlier step passed on a clean tree at that commit,
    the commit itself passed the workflow's tag check and `reviewed` accepted it, and, for a final version,
    the commit has no published release candidate of it and none is on another commit, and make no GitHub release?
    Does its `promote` tag only a final version, from a clean tree at that commit, on the commit of a published,
    immutable release candidate of it (the newest there, which is the one the workflow promotes;
    `--rc` may name only that one), after its files passed the promote job's checks (exactly a release's files,
    each uploaded by `github-actions[bot]`, from a release run of its tag that passed on that commit,
    matching its `SHA256SUMS`, each passing `gh release verify-asset`) and the tag check, `reviewed`,
    `gate` and `npm run audit` passed?
  - Is `.cargo/config.toml` the only cargo config in the repository,
    and does it set only `[env]`'s `LIBSQLITE3_FLAGS` (no `force`, `[source]`, `[patch]`, `[target]` linker or runner,
    `rustflags` or `[build]`)?
    Cargo also reads `.cargo/config`, which wins over `config.toml` beside it,
    and `src-tauri/.cargo/config.toml` and `src-tauri/.cargo/config`,
    which outrank the root's for a build run from `src-tauri`
    (`scripts/attack-surface.mjs` makes any of them be placed).
    An environment variable outranks `[env]`:
    does any workflow, `.github/actions/**`,
    the `Dockerfile` or the Flatpak manifest's `build-options.env` set `LIBSQLITE3_FLAGS` or `LIBSQLITE3_SYS_USE_PKG_CONFIG`?
    `src-tauri/core/build.rs` refuses a value whose last `OMIT_MEMLOCK` flag isn't a `-D`, and pkg-config's system SQLite.
  - The Pages workflow (`pages.yml`) publishes the showcase site:
    does it run only on a push to `main` or by hand, never on a pull request,
    and does a run by hand on another branch publish nothing (its deploy job runs only on `main`)?
    Does it publish only `site/`, `docs/showcase/`'s images and the app's icon?
    Does only its deploy job hold `pages: write` and `id-token: write`, and does that job run no repository code?
    Does the site load no script and nothing from another origin,
    and does every download link lead to this repository's releases?
  - Regression: #70, #72; code scanning alerts 95, 96 and 97 (an npm taken by range,
    list entries the generators don't write, and paths missing from `FLATPAK_PATHS`).

## not-surface: checked and left out

- **Code:** `src-tauri/tests/**`; `src-tauri/examples/**`; `e2e/**`; `src/**/*.test.*`; `scripts/windows/setup-*.ps1`; `scripts/windows/gui.ps1`; `scripts/tart-vm.sh`; `scripts/macos/vnc-keys.swift`; `scripts/proxmox-vm.sh`; `scripts/node-in-home.sh`; `scripts/human-testing.sh`; `scripts/os-keyring-test.sh`; `scripts/dev-container.sh`; `.claude/**`; `tools/icons/**`; `docs/**`; `specs/**`; `src-tauri/fuzz/**`
- **Why:** test and test-machine code, agent tooling, and documentation.
  None of it ships or builds what ships.
  The fuzz harness (`src-tauri/fuzz/`, #372) is a separate crate outside the app's dependency tree, run by hand.
  Tests and E2E run in CI only in jobs that hold `contents: read` and publish nothing,
  except what `scripts/flatpak/check.sh` runs from `e2e/` and `src-tauri/examples/` in the release Flatpak job,
  and what that imports, which `build-ci` names.
  The check programs under `src-tauri/examples/` that a surface depends on are named in that surface.
  Test isolation from real data is constitution principle II's, not this review's.
  The Windows test machine's remote session (`scripts/windows/gui.ps1`,
  #138) is reached only over that machine's own sshd, and is not in the app, its build or the repository's CI.
  The macOS test VM's VNC client (`scripts/macos/vnc-keys.swift`) runs only on the Mac host, by `scripts/tart-vm.sh`,
  and connects only to tart's VNC server on that host's loopback.
  The pre-release session check on the Proxmox test VMs (`scripts/proxmox-vm.sh`) holds a Proxmox API token,
  limited to powering, reading and typing at those VMs, only on the host that runs it.
