# Research: Bulk Edit the Selected Records

## 1. Reuse the form's checks, don't copy them

**Decision**: split the checks out of `update_firearm_excusing` and `update_accessory_excusing` into `check_firearm_save` / `check_accessory_save` (validation of the input against the stored record, the type-applies check, the action check, the identity-uniqueness check and the storage-location check), which each update function calls first, as now. The bulk edit calls the same function for its counts and for each record it will write, then sets only the ticked columns (and `updated_at`): `update_firearm` also reconciles mounts, the storage location and the value date, none of which a bulk edit touches.

**Rationale**: SC-001 says a bulk edit gives the form's result. Sharing the function makes that true by construction, and a later change to a form rule reaches the bulk edit with no edit here. The original-marks warning (`check_original_marks_warning`) is about fields a bulk edit never sets, and a record that already trips it must not stop an unrelated edit, so the bulk edit passes `confirmed_warnings: true`.

**Alternatives**: rewrite the rules for the 14 fields in the bulk edit (two copies to keep in step); call `update_*` to write (its side effects on mounts, location and value date).

## 2. One classification, three outputs

**Decision**: each selected record is classified once: *left out* (disposed; lacks every ticked field; refused by a check, with the check's message), *unchanged* (the new values equal the stored ones), or *changing*. The preview returns the counts; apply writes the changing records and returns the same counts. A per-field count says how many records lack a ticked field and how many have a value a clear will remove.

**Rationale**: FR-008 and SC-002 need the counts to be what apply does. One function, two callers.

## 3. Wire format: a list of field changes

**Decision**: `fields` is a list of `{ field, value }` items (an adjacent-tagged enum, one variant per field of FR-003, `value` null for "Not recorded" where the field can be cleared). A field named twice, or an empty list, is refused.

**Rationale**: it distinguishes "leave alone" (absent) from "clear" (null) without a double option, which serde can't tell apart, and it makes the allowed fields a closed set Rust checks, so a compromised page can set nothing else (attack surface).

**Alternatives**: a struct of options (can't express clear); a map of strings (open set).

## 4. Atomic apply and the preview

**Decision**: one pass, `ops::run`, judges each record in the order sent and writes the changing ones inside a savepoint, so a later record is judged against the earlier writes (two records can't both become the same make, model and serial). The preview runs the same pass on a trial open and rolls it back, so its counts are the apply's by construction. A record the checks refuse is left out and counted; any other error (a database error, a record that has gone) rolls the whole edit back and is returned.

**Rationale**: FR-008, FR-009 and the owner's choice 10.

## 5. Undo

**Decision**: apply returns, for each record it changed, `previous`: a list of `FieldChange` holding the value each ticked field (and each dependent a Type change cleared) had. `restore_bulk_edit` checks that each record exists and is named once, then checks each record as the form would save it with those values put back (the record's own stored values are excused, as in an edit), writes exactly those columns, and does so in one atomic step: a value the form would refuse, or a field named twice, refuses the whole Undo and changes nothing.

**Rationale**: the pattern of 023 and 029. Unlike them, the values come from the page, which a compromised page could set to anything, so Undo writes no more than an edit would (a finding of the pull request's security review). A rule that changed since the edit, or another record that now clashes, can still refuse an Undo, with the form's message.

## 6. Type change and its dependents (FR-011, owner's 13 A)

**Decision**: a Type change clears, per record, an Action the new type omits or doesn't allow and a Barrel length or Capacity it omits, unless the same edit sets that field to a value. The cleared values are part of `previous` and counted under `clearing`.

## 7. Caliber and Cartridge (FR-012, owner's 14 A)

**Decision**: the dialog's Caliber and Cartridge are the form's entry fields with suggestions and snapping and `caliberReducer`, so choosing a round fills or suggests the Caliber exactly as the form's field does. The backend sets the values it is given: Cartridge alone never changes a caliber.

## 8. Make and Model on accessories (FR-013, owner's 15 A)

**Decision**: offered for both kinds; the field list is one table keyed by kind.

## 9. Performance

**Measured** (release build, 10,000 firearms and 10,000 accessories, Condition and Date acquired ticked): the counts 0.94 s, the apply 0.92 s and the Undo 0.76 s for all 20,000 records, so 10,000 records take about half. Getting there took caching the statements of the form's checks and of the write (the checks fell from about 45 µs to under 10 µs a record).

**Searchable fields**: a field the search index holds (Make, Model, Caliber, Cartridge, Finish, Type, Action, How acquired, Acquired from, an accessory's Kind) has its search row rewritten for each record by the existing triggers, about 0.2 ms a record: 10,000 firearms take 1.8 s (Finish) to 2.6 s (Make). The edit can't skip that. The dialog shows it is working while the counts are computed, and the Apply button shows pending while the apply runs (constitution IV); the owner chose to keep it as is (16 A): asynchronous with the working indicator, no new limit.

## 10. The dialog's counts while the user edits

**Decision**: the dialog calls `preview_bulk_edit` after each change to the ticked fields or their values, waits 250 ms for typing to stop, and ignores a response that isn't for the latest request. Apply is unavailable while a count is pending.

## 11. Logging

Nothing is logged by the three commands beyond the existing command-level line (name, duration, code), which holds no values (013 FR-016).
