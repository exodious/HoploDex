# Data Model: How a Database Stores Photos

## `collection_settings` (migration `0013_photo_storage.sql`)

| Column | Type | Values | Meaning |
|---|---|---|---|
| `photo_size` | TEXT, nullable | `full`, `smaller` | NULL: not chosen yet |
| `photo_details` | TEXT, nullable | `keep`, `remove_location`, `remove` | NULL: not chosen yet |

An existing database gets both NULL. No other table changes, and no stored photo is touched.

**States**: each setting goes from NULL to a value, by the question or by Database settings, and from one value to another by Database settings. Nothing sets it back to NULL. Changing one counts toward the next backup.

## `photos` (unchanged)

`original_bytes` holds what the answers make of the picked file; `mime_type` is the stored bytes' type, so a PNG re-saved as a smaller copy is `image/jpeg`. `original_filename` stays the picked name. `thumbnail_bytes` is made upright.

## Across IPC

`PhotoSettings`, in `CollectionSettings.photos`:

```ts
{ size: "full" | "smaller" | null; details: "keep" | "removeLocation" | "remove" | null }
```
