# Tauri Commands: How a Database Stores Photos

## `update_photo_settings` (new, scoped)

```ts
input: { size: "full" | "smaller" | null; details: "keep" | "removeLocation" | "remove" | null }
output: CollectionSettings // as get_database_status's settings
```

`null` leaves that answer as it is. A change to the collection, so it counts toward the next backup. A value outside those listed is refused by the command's argument parsing, and nothing is changed.

## `CollectionSettings` (amended, 003 contracts/tauri-commands.md)

Gains `photos: PhotoSettings` ([data-model.md](../data-model.md#across-ipc)), so `get_database_status` and every command that returns the settings carry it.

## `add_photo` and `add_photo_from_path` (amended, 001 contracts/tauri-commands.md)

Inputs and the `PhotoSummary` output are unchanged. What is stored is what the answers make of the file (spec FR-009 to FR-020), and the thumbnail is upright.

| Code | When |
|---|---|
| `PHOTO_STORAGE_UNDECIDED` | either answer is not chosen. Nothing is stored. `details`: `{ size, details, hasPhotos }`, the answers as saved and whether any record has a photo |
| `VALIDATION_ERROR` | also: the location or details the answer removes can't be removed safely; nothing is stored. Message: "{name}: HoploDex couldn't remove the details saved inside this photo, so it wasn't added." |

`add_photo` checks the owner, the limits and the type first, then the answers. `add_photo_from_path` checks the answers before the drop is taken, so a drop refused for them can be added once they are saved; the other checks follow as before.
