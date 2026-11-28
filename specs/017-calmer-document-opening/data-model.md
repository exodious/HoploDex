# Data Model: Calmer Document Opening

No stored data changes: no table, column, migration, setting or keyring entry, and no command or IPC type changes shape (spec.md Assumptions).

The one in-memory shape that changes is in Rust, and not across IPC:

- **`ConsentRequest`** (`services::consent`): its variants and fields are unchanged (`Document { name, kind, first_of_session_with_external }`, `Setting`, `NetworkExport { folder, records }`). It gains `dialog_kind()`: informational for `Document` and `Setting`, a warning for `NetworkExport` (research.md §3). `body()` builds 017 FR-006 and FR-008's text, and `kind` is lower-cased in the sentence where 007's rule says (research.md §2).

The page's `DocumentSummary` (`previewKind`, `previewAvailable`, `openable`) is read exactly as before. It now decides the row's menu items in place of its buttons ([contracts/ui-document-opening.md](contracts/ui-document-opening.md) §1).
