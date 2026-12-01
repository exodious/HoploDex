# Research: Acquisition Details

## §1 The upgrade step

**Decision**: `0007_acquisition_type` adds the column with `ALTER TABLE … ADD COLUMN` and its `CHECK`, which SQLite allows for a nullable column, so neither record table is rebuilt and no existing row is rewritten. It drops and recreates `firearms_fts` and `accessories_fts` with their triggers (an FTS5 table's columns cannot be altered) and fills each from its table with one `INSERT … SELECT` whose expressions are the triggers', since an external-content index's `'delete'` must be given exactly what was indexed. FTS5's own `'rebuild'` can't be used: both indexes hold columns (the type's name) their content table doesn't have.

**Alternatives**: a table rebuild (more risk, nothing gained); a separate index over the two acquisition values (a third `OR` arm in each search, and unlike how every other record field is searched).

## §2 Values

**Decision**: stored `bought`, `traded`, `gifted`, `inherited`, `built`, `other`, as disposition's are stored and exported; "Gift" is `gifted`'s label. The label is spelled in SQL (the triggers, the short search's `LIKE`) and in `AcquisitionType::label()`, kept in step as `Origin`'s is (002 research.md §6); a test searches every label.

## §3 Acquired from as an entry field

**Decision**: add `EntryField::AcquisitionSource` (IPC `acquisitionSource`, column `acquisition_source`) so suggestions, snapping, the import's sheet vote and its report come from the code 004 already has. Its maximum is 200 (`MAX_SHORT_TEXT_CHARS`), so the maximum becomes `EntryField::max_chars()`; the other fields keep 100. No catalog.

008's maximum stays non-exempt for a stored value (008 research.md §10); the entry rules' exemption for an unchanged value then matters only for a control character (FR-011).

**Alternatives**: a second suggestion path for one field (duplicates 004).

## §4 Suggestion cost

Each table's vocabulary query needs a covering index in order (`every_suggestion_query_reads_a_covering_index_without_sorting`), so the step adds a partial index on `acquisition_source` to each table, as `idx_accessories_caliber` is.

## §5 Search and grouping

**Decision**: the two values join each page's trigram index and its short-search `LIKE` list. Grouping computes its key from two more selected columns: How acquired in the enum's order, Acquired from by stored text (byte order on the collection page, as "Registered to"; case-folded on the Accessories page, as its other text groupings are). Variants stay apart, as for cartridge (004 research.md §11).

## §6 Kept drafts

**Decision**: neither form's draft version changes. `resumedValues` merges a kept draft over the form's starting values key by key, so a draft from 0.1.x lacks `acquisitionType` and takes the record's (FR-007). Raising `FORM_VERSION` would discard such drafts.

## §7 Import

**Decision**: `acquisition_type` accepts a stored value or the shown name (so `gifted` or Gift), any letter case (FR-016), and a missing column reads as blank, so 0.1.x exports import unchanged. A Replace takes the sheet's value, as for every optional column.
