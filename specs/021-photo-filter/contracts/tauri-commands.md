# Contract: Tauri Commands (Photo Filter)

Changes to existing commands only; no new command. Session gating, error codes and transaction behavior are unchanged.

## `list_firearms` (001 contracts/tauri-commands.md, amended)

- **Input** gains `photos?: "any" | "with" | "without"` (default `"any"`): the firearms whose own photos meet the choice (spec FR-001 to FR-003). Any other value is refused by deserialization, as an unknown `groupBy` is.
  _Amended by [spec 023](../../023-value-and-audit-dates/spec.md): the input also gains `valueUpdated?` and `lastVerified?`, each `"any" | "over"` (023 contracts/tauri-commands.md)._
- **Output** gains `shownValue: number`, whole dollars: the value of what the response lists, as spec FR-010 defines it (research.md §3). It is `0` for an empty list.
- **Performance**: within 500 ms at 10,000 firearms for every combination of `photos`, `query`, `groupBy` and `includeDisposed` (spec FR-014).

## `list_accessories` (006 contracts/tauri-commands.md, amended)

- **Input** gains `photos?: "any" | "with" | "without"` (default `"any"`), as `list_firearms`'s, over the accessory's own photos (spec FR-013). The output is unchanged.
  _Amended by [spec 023](../../023-value-and-audit-dates/spec.md): the same two date filters as `list_firearms` (023 contracts/tauri-commands.md)._

## `get_export_scope` and `export_collection` (001, amended)

- No shape change: `filter` is a `ListFirearmsInput`, so it carries `photos`, and `"filtered"` counts and exports exactly the firearms `list_firearms` lists for it, with what is mounted on them (spec FR-012).

_Amended by [spec 034](../../034-documents-filter/contracts/tauri-commands.md): `list_firearms` and `list_accessories` also take `documents?: "any" | "with" | "without"`, by the record's own documents, as `photos` is by its photos._
