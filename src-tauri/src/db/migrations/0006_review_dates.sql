-- 023 FR-001, FR-005, FR-013, FR-019 (023 research.md §1): when each record's
-- estimated value was last updated, when it was last physically verified, and
-- how old each may get before it is out of date. Days are `YYYY-MM-DD`, so
-- text order is day order; NULL is "not recorded" and "never verified". Every
-- existing record starts with both NULL and every database with both periods at
-- a year. ADD COLUMN writes no row and SQLite checks each CHECK against the
-- rows already there, which all pass with NULL.

ALTER TABLE firearms ADD COLUMN value_updated_on TEXT
    CHECK (value_updated_on IS NULL OR (length(value_updated_on) = 10
        AND value_updated_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'))
    -- 023 FR-001: no value, no value date.
    CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL);
ALTER TABLE firearms ADD COLUMN verified_on TEXT
    CHECK (verified_on IS NULL OR (length(verified_on) = 10
        AND verified_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'));

ALTER TABLE accessories ADD COLUMN value_updated_on TEXT
    CHECK (value_updated_on IS NULL OR (length(value_updated_on) = 10
        AND value_updated_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'))
    CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL);
ALTER TABLE accessories ADD COLUMN verified_on TEXT
    CHECK (verified_on IS NULL OR (length(verified_on) = 10
        AND verified_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'));

-- 023 FR-013: in months; collection data, as the lock settings are.
ALTER TABLE collection_settings ADD COLUMN value_review_months INTEGER NOT NULL DEFAULT 12
    CHECK (value_review_months IN (3, 6, 12, 24, 36, 60));
ALTER TABLE collection_settings ADD COLUMN verification_review_months INTEGER NOT NULL DEFAULT 12
    CHECK (verification_review_months IN (3, 6, 12, 24, 36, 60));
