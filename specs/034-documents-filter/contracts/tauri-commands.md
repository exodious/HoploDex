# Contract: Commands (Documents Filter)

Only inputs change. Each new field is optional on the wire and defaults to `"any"`, so every current caller keeps its meaning.

## `list_firearms` (001 contracts/tauri-commands.md; 021 contracts/tauri-commands.md)

`ListFirearmsInput` gains `documents?: "any" | "with" | "without"`: keep the firearms by whether a document is attached to the firearm's own record (spec FR-002). It combines by AND with `query`, `includeDisposed`, `photos`, `valueUpdated`, `lastVerified` and `storageLocation`; `groupBy` and `sort` apply to what is left. The output is unchanged in shape; `shownValue` and `narrowed` follow the filtered list. The export's `filter` is this input (spec FR-010).

## `list_accessories` (006 contracts/tauri-commands.md; 021 contracts/tauri-commands.md)

`ListAccessoriesInput` gains `documents?`, as above, for the accessory's own record.

## `list_insurance_policies` (024 contracts/tauri-commands.md)

Gains `documents?: "any" | "with" | "without"` beside `query?`. The command returns the policies, in the same order and shape, that meet both: `query` as today (024 FR-007) and, for `with` / `without`, that a document is / is not attached to the policy (019). With neither a query nor a choice it returns every policy, as today.

An unknown value is refused as any malformed input is (`VALIDATION_ERROR`). Nothing else about the commands changes: no new command, no new error code.
