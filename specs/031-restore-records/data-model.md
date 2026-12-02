# Data Model: Restore Individual Records from Backups

**No schema change.** Nothing here is stored. The shapes below live in memory for the life of an open session, and the page receives only the serialized forms in [contracts/tauri-commands.md](contracts/tauri-commands.md).

## RestoreSource (kept in `OpenDatabase::restore_sources`)

One backup, opened for reading while the database is open.

| Field | Meaning |
|---|---|
| `source_id` | A counter that only goes up within the run; `0` is never issued. A request naming another is refused with `RESTORE_SOURCE_CLOSED`. |
| `conn` | The read-only, hardened, keyed connection (`query_only` on). For an older-layout backup it is the connection to the temporary upgraded copy. |
| `temp` | `Option<TempCopy>`: the path of the temporary copy, whose `Drop` securely deletes it. |
| `identity` | The backup file's identity (device and inode, or volume and file index), to refuse a second open of the same file and the open database's own. |
| `made_at` | From the backup's stamp or file name, for display; `None` if unknown. |
| `size_bytes` | The backup file's length, for display. |
| `opened_with_upgrade` | Whether it needed the temporary copy, for the dialog's note. |

`RestoreSources` is the `Vec` of these (at most 5, each with when it was last used, so a sixth closes the least recently used), with `open`, `get(source_id)`, `close_all`. It is created empty with the `OpenDatabase` and dropped with it. It holds no passphrase and no backup path: the dialog's list of backups comes from `list_backups`, and a picked file is held by the existing `Pick` mechanism until it is opened.

**Lifecycle.** Created by `open_restore_source` (installed only if no lock, screen lock or sleep came while it was opened, and the `SessionId` is unchanged); read by the compare and apply commands; ended by `close_restore_sources`, by `restore_sources.close_all()` at a screen lock or sleep, and by dropping the `OpenDatabase` for every other end ([research.md §7](research.md)).

## Difference

One choice in a comparison. `key` is the string the page sends back.

| Kind | `key` | Shows | Applies |
|---|---|---|---|
| Field or tied group | `field:<group>` | the group's label, the value now and in the backup, in the record page's words | the backup's values for every column in the group |
| Photo | `photo:<backup row id>` | a thumbnail, name, date; present only in the backup | inserts the row with its `uid` |
| Document | `document:<backup row id>` | name, date, size; present only in the backup | inserts the row with its `uid` |
| Main photo | `main-photo` | which photo now and in the backup | `thumbnail_photo_id`, by photo uid |
| Mount | `mount` | the host now and in the backup, named | `mounts::set_mount` |
| Coverage | `coverage` | the policy and amount now and in the backup | sets, or unschedules when the policy has ended (a note says so) |
| Mounted item (deleted record) | `mounted-item:<kind>:<backup row id>` | the item, where it is now | mounts it on the restored record |
| Policy's record (policy) | `policy-record:<kind>:<backup row id>` | the record, its backup amount, where it is now | schedules it on the policy |

Only what differs is a Difference. Photos and documents present only now are listed as "stays" and have no key.

### Tied groups (spec FR-010)

A group is the unit of choice. The test `restore_compare_test.rs` checks that every column of `FirearmInput`, `AccessoryInput` and `InsurancePolicyInput` is in exactly one group, so a column added later fails it until it is placed.

Firearm:

| Group | Columns |
|---|---|
| Serial number | `serial_number`, `no_serial_attested` |
| Type | `firearm_type_id`, `action_type_id`, `barrel_length_hundredths`, `capacity` (where the type changes which apply: `check_fields_apply`, `check_action_allowed`) |
| Origin | `origin`, `year_of_manufacture`, `country_of_manufacture`, `importer_name`, `original_make`, `original_model`, `original_serial_number` |
| Registration | `registration_class_id`, `registration_form`, `registration_approved`, `registered_to` |
| Status | `status`, `disposition_type`, `disposition_recipient`, `disposition_date`, `disposition_price` |
| Estimated value | `estimated_value`, `value_updated_on` |
| Acquired | `acquisition_type`, `acquisition_source`, `acquisition_date`, `acquisition_price` (027's rules tie them; confirmed against the validator when `tasks.md` is done) |
| Each of the rest, alone | `make`, `model`, `caliber`, `cartridge`, `nickname`, `notes`, `accessories`, `overall_length_hundredths`, `weight_tenths_oz`, `finish`, `condition`, `verified_on` |

Accessory: the same where the column exists (serial number is alone: it has no attestation; its kind is alone) and Status, Estimated value, Acquired.

Coverage (`insurance_policy_id` with `scheduled_coverage_amount`) is not a tied group: it is its own `coverage` choice, outside the groups, for a firearm and an accessory.

_Amended 2026-12-02: coverage is the `coverage` choice, not a group; mounted-item and policy-record keys carry the record's kind (`<kind>` is `firearm`, `accessory` or `policy`)._

Policy: `effective_start_date` with `effective_end_date` (its save rule orders them); `blanket_coverage_limit` with `limit_per_record`, `mounted_accessories_share_limit` and `covers_unattached_accessories` (026's save rule needs them together; the group reads "Unscheduled coverage"); the rest each alone: `name`, `policy_number`, `insurance_company`, `company_contact`, `agent_name`, `agent_contact`, `notes`.

_Amended 2026-12-01: the unscheduled-coverage settings from #261 join the unscheduled coverage limit's group._

## RestoreComparison

What `compare_restore` returns for one record or policy (serialized in the contract).

- `kind`: `firearm`, `accessory` or `policy`
- `mode`: `changed` (the record exists now) or `deleted` (it exists only in the backup)
- `heldInBackup`: false when the backup does not hold the record, with no differences
- `label`: the record's name for the heading (make, model and nickname)
- `differences`: the list above, in the page's order, each with its `key`, `label`, `now`, `backup` and `chosenAtFirst` (true only for a deleted record's photos, documents and mounted items that start chosen, and a policy's unscheduled records, per spec)
- `staying`: photos and documents present only now
- `insuranceQuestion`: `null` or `{ policyName, canRestorePolicy, reason }` ([research.md §10](research.md))
- `notes`: what the window says without asking (an ended policy, a mount that can't be offered because the host is gone)
- `nicknameTaken`: for a deleted firearm, whether an active firearm has its nickname, so the dialog asks for another
- `fields`: for a deleted record, its fields as it comes back
- `refusal`: `null`, or why the restore is refused (a clashing active firearm named, or a photo, document or size limit the chosen attachments would pass: recomputed on apply)

_Amended 2026-12-02: `identityClash` and `limitProblem` are the single `refusal` text._

## Result

`apply_restore` returns `{ recordId, kind, restored: <counts by kind of difference> }`: the id of the record or policy now in the database (for the dialog to navigate to), and fixed counts, never text from a record.

## Not stored

Nothing about a restore is written to the database: no history row, no setting, no pending change. The only trace is the changed rows themselves and the backup-due mark every change makes (spec FR-020).
