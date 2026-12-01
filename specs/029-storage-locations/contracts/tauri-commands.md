# Contract: Tauri commands (delta)

On top of spec 026's contract. Every command is session-scoped, listed in `commands_list.rs` and `capabilities/default.json`.

## New: `commands/storage_locations.rs`

| Command | Input | Output |
|---|---|---|
| `list_storage_locations` | none | `{ locations: [{ id, name, notes, firearmCount, accessoryCount, value, disposedCount }], unassigned: { firearmCount, accessoryCount, value } }`, by name. Counts and values are of active records. |
| `create_storage_location` | `{ name, notes }` | the location. `VALIDATION_ERROR` with `fieldErrors.name` or `.notes`. |
| `update_storage_location` | `{ id, name, notes }` | as above; `NOT_FOUND`. |
| `get_storage_location_deletion_impact` | `{ id }` | `{ counts, disposedCounts, policies: [{ id, name }], onlyLocationOf: [{ id, name }] }` |
| `delete_storage_location` | `{ id, moveRecordsTo: id \| null }` | `{ movedCount }`. `STORAGE_LOCATION_ONLY_FOR_POLICY`, whose message names the policies; `NOT_FOUND`; `VALIDATION_ERROR` when `moveRecordsTo` is the deleted location. |
| `move_to_storage_location` | `{ records: RecordRef[], storageLocationId: id \| null }` (1 to 50,000) | `{ changes: [{ record, previous }], movedCount, mountedCount, mountedLeftOut, disposedLeftOut }`. `mountedCount` counts records that followed a moved host. `VALIDATION_ERROR` when nothing can move. |
| `restore_storage_locations` | `{ changes }` | `{ restoredCount }`. A change whose record is now mounted is skipped; `NOT_FOUND` when a record or an earlier location is gone. |

## Changed

- **Records**: `Firearm`, `Accessory`, their inputs and their list summaries gain `storageLocationId`.
- **`list_firearms`, `list_accessories`** (and export's filtered scope): `groupBy` gains `"storage_location"` (groups by name, "No storage location" last); new `storageLocation`: `"any"` (default) \| `"none"` \| `{ "at": id }`; search also matches a location's name.
- **`InsuranceWarning`** gains `"locations_not_recorded"`.
- **`get_value_summary`**: `blanket` becomes `unscheduled: BlanketSummary[]`, by policy name, each with 026's fields plus `coversEveryStorageLocation: bool | null` and `storageLocationIds`. New `coveringByLocation: [{ storageLocationId: id | null, policyId }]`, one entry per location (and "none") that a policy covers.
- **Policies**: `InsurancePolicy` and its input gain `coversEveryStorageLocation` and `storageLocationIds`. The overlap refusal stays a field error on `effectiveStartDate`, reading: "These dates overlap the unscheduled coverage of {name} ({start} to {end}) at {location \| every location}. Only one policy with unscheduled coverage can be in force at a storage location on any day, though one may start on the day another ends."
- **`get_policy_deletion_impact`**: `unscheduleOutcome` gains `"mixed"`: some scheduled records would fall to another unscheduled policy and some would be uninsured. `delete_policy`'s confirmation message says the same.
- **`get_export_scope`**: new `includesStorageLocations`.
- **Import**: the report gains `importedStorageLocationCount`.
