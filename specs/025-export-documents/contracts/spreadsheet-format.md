# Contract: spreadsheet format changes

Amends [006's two tables](../../006-accessory-links/contracts/spreadsheet-format.md#two-tables) and [016's three tables](../../016-policy-import-export/contracts/spreadsheet-format.md#three-tables).

## `document_filenames`

Export only; import ignores it, and the blank import spreadsheet (015) leaves it out.

| Table | Position |
|---|---|
| Firearms | last, after `photo_filenames` |
| Accessories | last, after `photo_filenames` |
| Policies | last, after `notes` |

The cell lists the record's written document names, separated by `;`, in the record page's order; blank when the record has none. A CSV cell is guarded against formula injection like every other cell (a written name starts with `n_`, `an_` or `pn_`, so no guard applies).

## The documents folder

`{base}_documents/`, beside `{base}_photos/`, made by every export and reserved with the other names: a `{base}` is free only when all of its outputs are. Files in it are the stored documents, byte for byte, named as [data-model.md](../data-model.md) says, and marked as from elsewhere on Windows and macOS where the folder can hold the mark.

No written photo or document name holds `;`.
