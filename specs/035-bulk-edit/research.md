# Research: Bulk Edit the Selected Records

## 1. Reuse the form's checks, don't copy them

**Decision**: split the checks out of `update_firearm_excusing` and `update_accessory_excusing` into `check_firearm_save` / `check_accessory_save` (validation of the input against the stored record, the type-applies check, the action check, the identity-uniqueness check and the storage-location check), which each update function calls first, as now. The bulk edit calls the same function for its counts and then the same update function to write.

**Rationale**: SC-001 says a bulk edit gives the form's result. Sharing the function makes that true by construction, and a later change to a form rule reaches the bulk edit with no edit here. The original-marks warning (`check_original_marks_warning`) is about fields a bulk edit never sets, and a record that already trips it must not stop an unrelated edit, so the bulk edit passes `confirmed_warnings: true`.

**Alternatives**: rewrite the rules for the 14 fields in the bulk edit (two copies to keep in step); call the update and roll back for the preview (takes the write lock for a count, and the fingerprint refresh treats it as a write).

## 2. One classification, three outputs

**Decision**: each selected record is classified once: *left out* (disposed; lacks every ticked field; refused by a check, with the check's message), *unchanged* (the new values equal the stored ones), or *changing*. The preview returns the counts; apply writes the changing records and returns the same counts. A per-field count says how many records lack a ticked field and how many have a value a clear will remove.

**Rationale**: FR-008 and SC-002 need the counts to be what apply does. One function, two callers.

## 3. Wire format: a list of field changes

**Decision**: `fields` is a list of `{ field, value }` items (an adjacent-tagged enum, one variant per field of FR-003, `value` null for "Not recorded" where the field can be cleared). A field named twice, or an empty list, is refused.

**Rationale**: it distinguishes "leave alone" (absent) from "clear" (null) without a double option, which serde can't tell apart, and it makes the allowed fields a closed set Rust checks, so a compromised page can set nothing else (attack surface).

**Alternatives**: a struct of options (can't express clear); a map of strings (open set).

## 4. Atomic apply

**Decision**: apply runs inside `mounts::atomically`. A record the checks refuse is left out and counted; any other error (a database error, a record that has gone) rolls the whole edit back and is returned.

**Rationale**: FR-009 and the owner's choice 10.

## 5. Undo

**Decision**: apply returns, for each record it changed, a `previous` object holding the value each ticked field had, and the list of fields it changed. `restore_bulk_edit` writes exactly those columns back, for exactly those records, in one atomic step, checking that each record exists first, as `restore_storage_locations` does. No form check is re-run: the values are ones the record held.

**Rationale**: the pattern of 023 and 029; Undo must not be refused because a rule changed.

## 6. Type change and its dependents (open: FR-011)

**Interim**: a Type change is checked as the form saves it, so a record whose recorded Action, Barrel length or Capacity the new type doesn't use is refused by the type-applies check and left out, with the form's message. That is the owner's option B and needs no code beyond §1.

**If the owner chooses clear (A)**: apply clears the dependents the new type omits (and an Action it doesn't allow) before the checks; `fields` then names them too, so Undo restores them, and the counts gain "clears Action on N records". If they choose C: a boolean on the input selects between the two.

## 7. Caliber and Cartridge (open: FR-012)

**Interim**: the dialog's Caliber and Cartridge are the form's entry fields with suggestions and snapping; the dialog reuses `caliberReducer` as the form does, so ticking Cartridge and choosing a round fills or suggests the Caliber exactly as the form's field does (option A, the form's behavior, which the owner asked for). The backend sets the values it is given. If the owner prefers per-record derivation (B), a mode is added to the input and the backend derives per record; nothing else changes.

## 8. Make and Model on accessories (open: FR-013)

**Interim**: offered for both kinds (the recommended option); the field list is one table keyed by kind, so firearms-only is a one-line change.

## 9. Performance

The form's update runs about a dozen small queries per record. For 10,000 records that is on the order of the 1 s budget. The budget test measures both the counts and the apply at 10,000 selected records. If either is over, the per-record queries that don't depend on the record (the type table, the action mapping, the storage-location existence) are loaded once per edit and passed in, and the identity check is skipped unless Make or Model is a ticked field. The dialog shows it is working while the counts are computed, and the Apply button shows pending while the apply runs (constitution IV).

## 10. The dialog's counts while the user edits

**Decision**: the dialog calls `preview_bulk_edit` after each change to the ticked fields or their values, waits 250 ms for typing to stop, and ignores a response that isn't for the latest request. Apply is unavailable while a count is pending.

## 11. Logging

Nothing is logged by the three commands beyond the existing command-level line (name, duration, code), which holds no values (013 FR-016).
