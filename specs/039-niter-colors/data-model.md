# Data Model: Niter Colors

No table, column or migration changes (no `db/migrations/` step, so no `release_upgrade_test.rs` case).

## Derived: `verification_due`

Each `FirearmSummary` and `AccessorySummary` (the rows of `list_firearms` and `list_accessories`) gains `verification_due: bool`: the record's `verified_on` is none, or before the verification cutoff. It is computed with the cutoff the Last verified filter already uses (023 FR-014; `review_dates::verification_due`, beside `value_overdue`), per row, from the dates the statement already reads. Unlike `value_overdue`, a record needs no value to be due.

_Amended by this spec: 023's contract once listed `verificationDue` and 2026-12-06 removed it, since nothing read it. The highlight (FR-009) reads it._

## Derived in the page: the summary

Nothing is stored or fetched for the coverage summary. It reads the active firearm and accessory summaries the collection store already holds, takes each record's `insuranceWarning` and `estimatedValue`, and the shortfall from `coverageShortfall(summary)` as the Insurance page does.
