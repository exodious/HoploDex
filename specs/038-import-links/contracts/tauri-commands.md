# Contract: Import links (commands)

No command or input changes, and no new error code. `resolve_import_conflicts`' result gains `replacedWarnings: RowError[]`: earlier warnings, each exactly as it was reported, that a mount made again for a duplicate no longer gives. The caller drops them before adding `warnings`. It is empty otherwise. The new mount warnings arrive in `ImportResult.warnings` and `ResolveResult.warnings` as 006's do ([006 tauri-commands.md](../../006-accessory-links/contracts/tauri-commands.md), "Mount warnings"), each naming its row (table and number).

| Case | Message |
|------|---------|
| a cell that is neither a record ID nor the label of a row | "Mounted on {cell}: it isn't a record ID, and no row of this import has this label. Imported unmounted." |
| the row with the label failed | "Mounted on {cell}: the row with this label wasn't imported ({Table}, row {n}). Imported unmounted." |
| several rows have the label | "Mounted on {cell}: more than one row has this label ({Table}, row {n}, {Table}, row {m}). Imported unmounted." Past two rows: "…, {Table}, row {m} and {k} more)". |
| a disposed host or item, a loop, 16 levels | 006's messages with `{cell}` (as typed) for `{id}`: "Mounted on {cell}: that firearm is disposed.", "…a disposed firearm is never mounted.", "…it would be mounted on itself through {name}.", "…Mounts can't stack more than 16 levels deep." Each ends "Imported unmounted." |

`{Table}` is "Firearms" or "Accessories", `{n}` the row's number in its sheet as a spreadsheet tool shows it (001 FR-019, issue #360), and `{cell}` the text of the `mounted_on` cell, trimmed.

_Replaces 006's "Mounted on {value}: not a record ID. Imported unmounted.", which a cell that is not an ID no longer gets._
