# Data Model: Export Attached Documents

No schema change, so no migration step. Export reads `document_attachments` (one owner: `firearm_id`, `accessory_id` or `policy_id`) in the record page's order (`created_at`, `id`).

| Owner | Written name | Row |
|---|---|---|
| firearm `n` | `n_{name}` | firearm table |
| accessory `n` | `an_{name}` | accessory table |
| policy `n` | `pn_{name}` | policy table |

`{name}` is `safe_basename(original_filename, "document")` with `;` replaced by `_` and, when the whole name passes 240 bytes, its stem shortened to fit; a name already in the folder gets `-2`, `-3`, … before the extension.
