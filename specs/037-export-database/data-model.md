# Data Model: Export Records to a New HoploDex Database

No table, column or migration changes. The shapes are the wire's and the backend's.

## ExportDatabaseInput (page to backend)

| Field | Meaning |
|-------|---------|
| `name` | The new database's name, also its file's (`<name>.hoplodex`), checked as Create's is. |
| `folderToken` | `choose_export_database_folder`'s token for the folder; the folder never leaves Rust. |
| `scope` | `all` or `filtered`, as `export_collection` takes them. |
| `filter` | The collection page's search and filters, for `filtered`. |

## ExportDatabaseResult (backend to page)

`path`, `name`, `firearms`, `accessories`, `policies`, `storageLocations`, `photos`, `documents` (counts of what was written) and `unmounted`, one line per item that arrived unmounted, with why. No record's content, only labels the page already shows.

## What the new database holds

A database in the current layout made by `db::create_database`: a fresh database identifier, the default `collection_settings`, no saved passphrase, `open_machine_*` cleared, and the scope's `storage_locations`, policies, firearms and accessories with their photos, documents, dispositions and mounts, each with the `uid` and the created and "value updated" and "verified" dates it had. Its recent-databases entry is `touch_recent` with `passphrase_saved` false, then moved just below the open database's (`list_below`).

_Amended 2026-12-07: the entry is made by `list_unopened`, just below the open database's and with no last-opened time; `list_below` is gone ([spec FR-012](spec.md))._
