# Phase 1 Data Model: Firearms Collection Inventory

Derived from the Key Entities section of [spec.md](./spec.md) and the
functional requirements (FR-001–FR-039). All tables live in the single
encrypted SQLCipher database described in [research.md](./research.md).
Every table below is a real SQL table (or virtual table for FTS5) — none of
this is mocked for testing; `cargo test` integration tests run against a
real temporary SQLCipher database with this schema applied.

_Amended by [spec 003](../003-database-protection-management/data-model.md): the database is one passphrase-keyed file per collection, in a folder the user chooses, and there may be several._

## Entity: FirearmType (lookup)
_Amended by [spec 005](../005-regulated-item-types/spec.md): adds four registration columns and the `registration_classes` table._

_Amended by [spec 005](../005-regulated-item-types/spec.md): adds the Suppressor row, three flags saying which of action, barrel length and capacity the type has, and a fourth, `caliber_from_cartridge`, saying whether its caliber is worked out from the cartridge (0 for Suppressor)._


Structured, extensible list backing FR-012's grouping and the generic
thumbnail requirement (FR-009).

| Field | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `name` | TEXT, unique, not null | e.g. "Handgun", "Rifle", "Shotgun", "Other" |
| `generic_thumbnail_key` | TEXT, not null | key into bundled app-resource images (research.md §10) |

Seeded at first run with Handgun/Rifle/Shotgun/Other per spec Assumptions;
users may add new types later (out of scope for this feature to expose a
management UI beyond what's needed to satisfy FR-012's "at minimum type,
caliber, make").

_Amended by [spec 004](../004-cartridges-action-types/data-model.md): the seed also creates the `action_types`
lookup and the type-to-action mapping for these types (`0003_seed_firearm_types.sql`)._

## Entity: Firearm

_Amended by [spec 006](../006-accessory-links/data-model.md#entity-firearm-extended): `FirearmSummary` and `Firearm` gain `mountedOn`; a `uid` column carries the record identifier; mounts are stored in the added `mounts` table._

_Amended by [spec 008](../008-hardening-batch/data-model.md): free-text fields have maximums: 100 characters for make, model, cartridge and caliber (unchanged), 200 for the other short text, 4,000 for notes and accessories (008 research.md §10; the list is in 008's data-model.md "Validation: free-text field maximums")._

_Amended by [spec 023](../023-value-and-audit-dates/data-model.md#firearm-and-accessory-extended): `value_updated_on` and `verified_on` columns are added, and `firearms_fts`'s update trigger fires only for the columns it indexes._

Primary record; corresponds directly to the spec's **Firearm** entity.

_Amended by [spec 002](../002-firearm-identification/data-model.md): seven
columns added (`origin`, `year_of_manufacture`, `country_of_manufacture`,
`importer_name`, `original_make`, `original_model`,
`original_serial_number`) — see that document's "Entity: Firearm
(extended)". The identity-uniqueness backstop below also changes: see its
"Indexes and triggers"._

_Amended by [spec 004](../004-cartridges-action-types/data-model.md): a `cartridge` column and a nullable
`action_type_id` reference to the new `action_types` lookup are added; `caliber`
stays required and may be derived from the cartridge._

| Field | Type | Notes / validation |
|---|---|---|
| `id` | INTEGER PK | |
| `make` | TEXT, not null | structured field (FR-012, grouping) |
| `model` | TEXT, not null | structured field |
| `serial_number` | TEXT, nullable | FR-001, FR-029: null if and only if `no_serial_attested = true`; a blank value is stored as null |
| `no_serial_attested` | BOOLEAN, not null, default false | FR-029: explicit attestation that the firearm has no serial number; save is blocked in the app layer if `serial_number IS NULL AND no_serial_attested = false` or if both are set; the DB CHECK enforces exactly one |
| `nickname` | TEXT, nullable | FR-031: optional free-form label to tell similar records apart; blank input stored as null; unique (case-insensitive, trimmed) among `status = 'active'` rows only, so a disposed firearm releases it; not part of the identifying key (FR-030), not used in import matching; indexed by FTS5; not a grouping field |
| `caliber` | TEXT, not null | structured field |
| `firearm_type_id` | INTEGER FK → FirearmType, not null | structured field |
| `notes` | TEXT, nullable | free-form (FR-002), indexed by FTS5 |
| `barrel_length_hundredths` | INTEGER, nullable | FR-039: barrel length in inches × 100 (`1625` = 16.25 in), `CHECK (barrel_length_hundredths IS NULL OR barrel_length_hundredths > 0)`; integer so no float error, in line with amounts (FR-037) |
| `overall_length_hundredths` | INTEGER, nullable | FR-039: overall length in inches × 100, `CHECK (overall_length_hundredths IS NULL OR overall_length_hundredths > 0)` |
| `weight_tenths_oz` | INTEGER, nullable | FR-039: unloaded weight in ounces × 10 (`405` = 40.5 oz, shown "2 lb 8.5 oz"), `CHECK (weight_tenths_oz IS NULL OR weight_tenths_oz > 0)` |
| `capacity` | INTEGER, nullable | FR-039: rounds of the magazine or cylinder, `CHECK (capacity IS NULL OR capacity >= 1)` |
| `finish` | TEXT, nullable | FR-039: free-form finish/color; blank stored as null; indexed by FTS5 |
| `condition` | TEXT, nullable | FR-039: closed list `new_in_box`, `like_new`, `excellent`, `good`, `fair`, `poor` (displayed "New in box", "Like new", …), enforced by a `CHECK` on those values; distinct from the free-form `notes`; not indexed by FTS5 and not a grouping field |
| `accessories` | TEXT, nullable | free-form list (FR-002), stored as delimited text or JSON array, indexed by FTS5 |
| `status` | TEXT, not null, default 'active' | enum: `active`, `disposed` (FR-023, FR-025) |
| `estimated_value` | INTEGER (whole dollars, ≥ 0), nullable | FR-005; null/0 treated as "no value set" for warning purposes (Edge Cases) |
| `acquisition_source` | TEXT, nullable | FR-003 |
| `acquisition_date` | TEXT (ISO 8601 date), nullable | FR-003 |
| `acquisition_price` | INTEGER (whole dollars, ≥ 0), nullable | FR-003 |
| `disposition_type` | TEXT, nullable | enum: `sold`, `traded`, `gifted`, `destroyed`, `lost_stolen`; required when `status = disposed` (FR-004) |
| `disposition_recipient` | TEXT, nullable | FR-004 |
| `disposition_date` | TEXT (ISO 8601 date), nullable | FR-004 |
| `disposition_price` | INTEGER (whole dollars, ≥ 0), nullable | FR-004 |
| `thumbnail_photo_id` | INTEGER FK → Photo, nullable | FR-008; null ⇒ use FirearmType's generic thumbnail (FR-009) |
| `insurance_policy_id` | INTEGER FK → InsurancePolicy, nullable | FR-014, FR-027: set only when the firearm is individually scheduled under that policy; null ⇒ unscheduled, covered by the blanket policy in force (computed, never stored per firearm, FR-036) |
| `scheduled_coverage_amount` | INTEGER (whole dollars, ≥ 0), nullable | FR-014, FR-024: set iff `insurance_policy_id` is set |
| `created_at` / `updated_at` | TEXT (ISO 8601 datetime), not null | audit trail, also drives "last updated" ordering if needed |

**Validation rules** (enforced in `services::firearms` / command layer, not
just at the DB level, so import validation (FR-020) can produce per-row
human-readable errors):

- Exactly one of `serial_number IS NOT NULL` and `no_serial_attested = true`
  holds: neither is blocked (Acceptance Scenario US1.7), and so is both (the
  form disables the serial field while the box is checked, FR-029). Backstop:
  `CHECK ((serial_number IS NOT NULL) <> (no_serial_attested = 1))`.
- `status = disposed` requires all four disposition fields set
  (Acceptance Scenario US1.4); `status = active` requires them null.
- `insurance_policy_id` and `scheduled_coverage_amount` are either both set
  (individually scheduled) or both null (unscheduled). Blanket coverage is
  never stored on the firearm; see Insurance Coverage below (FR-036).
- **Amounts (FR-037)**: every price, value, coverage amount, and limit is a
  whole number of U.S. dollars, `>= 0` (`CHECK (col IS NULL OR col >= 0)`); the
  columns hold dollars, not cents, so sums and comparisons are exact. Cents
  are never stored. Thousands separators exist only in display formatting.
  Input parsing accepts digits only (a pasted "$", commas, or spaces are
  dropped; a fractional part is rejected, not rounded, and on import a zero
  fraction such as "450.00" is accepted).
  _Amended 2026-10-09 (#67): every amount is also capped at $99,999,999 (`MAX_AMOUNT_DOLLARS` in `src-tauri/src/models/rules.rs`, `MAX_DOLLARS` in `src/lib/money.ts`; the two must agree). A larger one is refused with a field error ("Estimated value can't be more than $99,999,999."); on import it is a row error naming the column. Totals are summed overflow-safe and saturate at 2^53 - 1 rather than fail, since a row from before the cap may be larger._
- **Physical details (FR-039)**: all six columns are optional for every
  firearm type. The columns hold scaled integers (inches × 100, ounces × 10),
  so a measurement is never a float. The input layers (form and import) round
  any extra decimal places half up to the nearest storable unit (hundredths
  of an inch, tenths of an ounce); the form's weight takes pounds and/or
  ounces and converts the exact total the same way; the command layer rejects any value `<= 0` (capacity `< 1`)
  and any `condition` outside the list with `VALIDATION_ERROR` and a
  `fieldErrors` entry. A blank `finish` is stored as null. Dispose, reverse
  disposition and coverage changes start from the stored record, so these
  columns carry through unchanged.
- **Dates (FR-003, FR-004)**: `acquisition_date` and `disposition_date`,
  when set, must not be later than the user's current local date (today is
  allowed); `disposition_date` must not be earlier than `acquisition_date`
  when both are set. Both may be null. Checked on create, update, dispose,
  and every import row.
- **Nickname uniqueness (FR-031)**: `nickname` must not equal (ignoring
  case and surrounding whitespace) the nickname of any other
  `status = 'active'` firearm. Backstop: partial unique index on
  `nickname COLLATE NOCASE WHERE status = 'active' AND nickname IS NOT NULL`.
- **Identity uniqueness (FR-032)**: among other `status = 'active'`
  firearms, compare `(make, model, serial_number)` ignoring case and
  surrounding whitespace, only when `serial_number IS NOT NULL`. A match →
  `VALIDATION_ERROR` (blocked). Matches against disposed rows are ignored,
  and a record with no serial number is never compared. Backstop: partial
  unique index on `(make, model, serial_number)` with NOCASE collation
  `WHERE status = 'active' AND serial_number IS NOT NULL`.
  The app is unreleased, so no compatibility with earlier development
  databases is required; the migration may create the index directly.
  _Amended by [spec 002](../002-firearm-identification/data-model.md):
  a match is accepted, not blocked, when both records carry a year of
  manufacture and the years differ (FR-007/FR-008); the backstop is now a
  non-unique index plus `BEFORE INSERT`/`UPDATE` triggers, since a unique
  index can't express that exception._
- The two uniqueness checks are also re-run when a disposition is reversed
  (a disposed record returning to `active` may now clash with a record
  created in the meantime) and on every import row.
- Deleting a Firearm cascades to delete its Photos, DocumentAttachments, and DispositionHistory rows
  (spec Assumption: "Deleting a firearm record also removes its
  uniquely-associated photographs and document attachments").

**State transitions**: `active → disposed` (dispose, FR-004) and
`disposed → active` (reverse disposition, FR-033). Reversal requires the
user's explicit choice of `keep` or `discard` for the current disposition:
- `keep`: insert one `DispositionHistory` row copied from
  `disposition_type/recipient/date/price`, then null the four `Firearm`
  disposition columns.
- `discard`: null the four columns; nothing is stored.
Both set `status = 'active'` in the same transaction, after re-running the
nickname and make/model/serial checks (FR-031, FR-032) against currently
active firearms; a clash aborts the whole reversal with nothing changed.
_Amended by [spec 002](../002-firearm-identification/data-model.md): the
make/model/serial check now allows a match distinguished by year of
manufacture, and reversal also re-runs the FR-009 original-marks warning,
resolved with `confirmedWarnings: true`._
Because the `Firearm` columns always hold only the *current* disposition,
the rule "`status = active` requires them null" is unchanged. Disposal is
never a deletion (FR-023). Deletion is a distinct, separate action
available from either state (FR-006), requiring confirmation.

## Entity: DispositionHistory

_Amended by [spec 006](../006-accessory-links/data-model.md#entity-photo-document-attachment-disposition-history-owner-extended): the owner is a firearm or an accessory (`firearm_id` or `accessory_id`)._

Retained past dispositions of a firearm that was restored to active
(FR-033). Written only by `reverse_disposition` with `keep`; never edited.

| Field | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `firearm_id` | INTEGER FK → Firearm, not null, on delete cascade | real deletion with the firearm (constitution V) |
| `disposition_type` | TEXT, not null | same enum as `Firearm.disposition_type` |
| `disposition_recipient` | TEXT, not null | |
| `disposition_date` | TEXT (ISO 8601 date), not null | |
| `disposition_price` | INTEGER (whole dollars, ≥ 0), nullable | |
| `reversed_at` | TEXT (ISO 8601 datetime), not null | when the user reversed it |

Not indexed by FTS5 and not included in the spreadsheet export/import (one
row per firearm; see contracts/spreadsheet-format.md).

## Entity: Photo

_Amended by [spec 006](../006-accessory-links/data-model.md#entity-photo-document-attachment-disposition-history-owner-extended): the owner is a firearm or an accessory (`firearm_id` or `accessory_id`)._

_Amended 2026-10-11: an owner has at most 50 photos (`MAX_PHOTOS_PER_RECORD`, [spec FR-007](spec.md)), checked by `add_photo` before the row is inserted._

_Amended by [spec 040](../040-photo-storage/data-model.md#photos-unchanged): `original_bytes` and `mime_type` hold what the database's two photo answers make of the picked file, which may be a smaller JPEG copy._

| Field | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `firearm_id` | INTEGER FK → Firearm, not null, on delete cascade | |
| `original_bytes` | BLOB, not null | original file, in its original format (for export, FR-018) |
| `original_filename` | TEXT, not null | preserved for export |
| `mime_type` | TEXT, not null | |
| `thumbnail_bytes` | BLOB, not null | pre-generated small JPEG (research.md §4) |
| `sort_order` | INTEGER, not null | order added; first photo (`sort_order = 0`) is the default thumbnail candidate (FR-008) |
| `created_at` | TEXT (ISO 8601 datetime), not null | |

`Firearm.thumbnail_photo_id` is the source of truth for *which* photo is
the thumbnail; `sort_order = 0` is only the default at insert time (US4
Acceptance Scenario 1–2).

## Entity: DocumentAttachment

_Amended by [spec 007](../007-document-preview/data-model.md#entity-documentattachment-stored-as-before-rules-amended): only document types are stored, recognized by content, and `original_filename` is also indexed by `document_names_fts`._

_Amended by [spec 006](../006-accessory-links/data-model.md#entity-photo-document-attachment-disposition-history-owner-extended): the owner is a firearm or an accessory (`firearm_id` or `accessory_id`)._

_Amended 2026-10-11: an owner has at most 50 documents (`MAX_DOCUMENTS_PER_RECORD`, [spec FR-010](spec.md)), checked by `add_document` before the row is inserted._

| Field | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `firearm_id` | INTEGER FK → Firearm, not null, on delete cascade | |
| `file_bytes` | BLOB, not null | e.g. PDF receipt/appraisal (FR-010) |
| `original_filename` | TEXT, not null | |
| `mime_type` | TEXT, not null | |
| `created_at` | TEXT (ISO 8601 datetime), not null | |

## Entity: InsurancePolicy

| Field | Type | Notes |
|---|---|---|
| `id` | INTEGER PK | |
| `name` | TEXT, not null | user-assigned (FR-027) |
| `policy_number` | TEXT, not null | |
| `insurance_company` | TEXT, not null | |
| `company_contact` | TEXT, nullable | phone/email/address, free text |
| `agent_name` | TEXT, nullable | |
| `agent_contact` | TEXT, nullable | |
| `notes` | TEXT, nullable | FR-027: optional free-form notes; blank input stored as null (as `company_contact`); no length cap; not indexed by FTS5 (search covers firearms only, FR-013) and not exported. _Amended by [spec 008](../008-hardening-batch/data-model.md): at most 4,000 characters, and the policy's name, number, company, contact and agent fields at most 200._ |
| `blanket_coverage_limit` | INTEGER (whole dollars, ≥ 0), nullable | FR-027, FR-036: set ⇒ this is a blanket policy, and the limit is shared by all unscheduled firearms while the policy is in force; null ⇒ schedule-only policy. _Amended 2026-10-09 (#67): at most $99,999,999 on entry; see Amounts above._ |
| `effective_start_date` | TEXT (ISO 8601 date), not null | |
| `effective_end_date` | TEXT (ISO 8601 date), not null | drives 30-day and expired warnings (FR-028) |
| `created_at` / `updated_at` | TEXT (ISO 8601 datetime), not null | |

**Validation rules**:

- `effective_end_date > effective_start_date`.
- **At most one blanket policy in force (FR-036)**: for any two policies with
  a non-null `blanket_coverage_limit`, `A.start < B.end AND B.start < A.end`
  must be false, so their dates may share one boundary day (`A.end = B.start`)
  but no more. Checked on create and on every update that changes a policy's
  dates or blanket limit. Enforced in the command/service layer, since SQLite
  has no range-exclusion constraint.
- Deleting a policy that has firearms scheduled under it (FR-034) requires
  the caller to resolve them first, in the same transaction as the deletion:
  `move` sets `insurance_policy_id` to the chosen target policy on every
  affected firearm and leaves `scheduled_coverage_amount` unchanged;
  `unschedule` sets both `insurance_policy_id` and
  `scheduled_coverage_amount` to null. `unschedule` on a non-expired policy
  additionally needs an explicit confirmation flag. The foreign key stays
  `ON DELETE RESTRICT` as a backstop so a bug can never silently un-insure
  firearms; an unresolved deletion fails with `POLICY_HAS_FIREARMS`. Blanket
  firearms need no handling: their coverage is computed.

**Derived status** (not stored, computed by `services::insurance_status`):

- `is_expired`: `effective_end_date < today`.
- `is_expiring_soon`: `effective_end_date` within 30 days of today and not
  yet expired.
- `is_in_force`: `effective_start_date <= today <= effective_end_date`.
- `blanket_in_force`: the policy with a non-null `blanket_coverage_limit`
  that `is_in_force` (on a shared boundary day, the one with the later
  `effective_start_date`); null if there is none.
- FR-028 warning suppression for blanket policies: no expiring warning while
  another blanket policy starts no later than the day after this one ends;
  no expired warning once a blanket policy with a later start date exists.
  `is_expired` and `is_expiring_soon` stay facts about the dates (a firearm
  scheduled on an expired policy is uninsured either way); the suppression
  applies to the derived `expiring_warning` / `expired_warning` flags the
  backend returns with each policy, so the frontend never re-derives it.

## Entity: Insurance Coverage (derived, not a table)

Only *individually-scheduled* coverage is a per-firearm fact, stored as
`Firearm.insurance_policy_id` + `scheduled_coverage_amount` (one-to-many,
since FR-027 allows each firearm at most one scheduled policy). *Blanket*
coverage is never stored per firearm: `services::insurance_status` computes
it from policy dates (FR-036), so adding a firearm, renewing a policy, or
replacing one never touches firearm rows.

- **Individually-scheduled coverage**: `scheduled_coverage_amount` vs.
  `Firearm.estimated_value` (FR-024, US3 Acceptance Scenario 2–3). Uninsured
  if the policy `is_expired` (US3 Acceptance Scenario 8).
- **Blanket coverage**: let `B` be `blanket_in_force`. `SUM(estimated_value)`
  of every *active* firearm with `insurance_policy_id IS NULL` is compared
  against `B.blanket_coverage_limit` (FR-017, FR-024, US3 Acceptance Scenario
  4). If there is no `B`, every active unscheduled firearm is uninsured
  (US3 Acceptance Scenario 13). Disposed firearms never count (FR-025).

## Virtual table: firearms_fts (FTS5)
_Amended by [spec 005](../005-regulated-item-types/spec.md): the index gains `registered_as`, `registration_form` and `registered_to`._


External-content FTS5 table over `Firearm`, kept in sync via `AFTER INSERT
/ UPDATE / DELETE` triggers, indexing: `make`, `model`, `nickname`, `serial_number`,
`caliber`, `notes`, `accessories`, `finish` (FR-039), and the joined `FirearmType.name`.
Satisfies FR-013 (search across all recorded information including
free-form notes) and US2 Acceptance Scenarios 3–4.

_Amended by [spec 004](../004-cartridges-action-types/data-model.md): the index also covers `cartridge` and the
joined `action_types.name`._

## Entity relationships (summary)

```text
FirearmType (1) ──< (many) Firearm
Firearm (1) ──< (many) Photo
Firearm (1) ──< (many) DocumentAttachment
Firearm (1) ──< (many) DispositionHistory
Firearm (1) ── thumbnail_photo_id ──> (1) Photo            [nullable]
InsurancePolicy (1) ──< (many) Firearm  [insurance_policy_id, nullable]
Firearm ──< firearms_fts (FTS5 shadow index, external-content)
```

_Amended by [spec 003](../003-database-protection-management/data-model.md): three single-row tables join these, `collection_settings`, `app_state` and `pending_changes`._

## Import row shape (not persisted as an entity)

Export/import spreadsheets (FR-018/019, [contracts/spreadsheet-format.md](./contracts/spreadsheet-format.md))
use one row per Firearm with all `Firearm` fields above (minus photo/
document BLOBs, per FR-019's "without photographs") plus resolved
`insurance_policy` fields by name/number for readability. Import matching
(FR-026, FR-030) keys on `(make, model, serial_number)` when
`no_serial_attested = false`; rows with `no_serial_attested = true` are
always treated as new inserts, never matched.
