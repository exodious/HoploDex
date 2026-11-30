# Contract: Tauri command changes

## `export_collection`

Input unchanged. The result gains:

| Field | Type | Meaning |
|---|---|---|
| `documentsFolderPath` | string | the export's `{base}_documents` folder |
| `exportedDocumentCount` | number | firearm, accessory and policy documents written |

Errors: `ATTACHMENT_TOO_LARGE` now also names a document too large to read and its record. No new command or error code.
