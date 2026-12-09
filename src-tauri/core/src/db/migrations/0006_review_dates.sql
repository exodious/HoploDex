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

-- 023 research.md §4: a date change re-indexed every row it touched, which kept
-- a 20,000-record Undo of Mark verified over the 1s action budget. The two
-- full-text update triggers now fire only when a column their bodies read is
-- set: the bodies are 0002_fts5.sql's word for word, and the column lists are
-- every old./new. column they name but id.

DROP TRIGGER firearms_fts_after_update;
CREATE TRIGGER firearms_fts_after_update AFTER UPDATE OF accessories, action_type_id, caliber, cartridge, country_of_manufacture, finish, firearm_type_id, importer_name, make, model, nickname, notes, origin, original_make, original_model, original_serial_number, registered_to, registration_class_id, registration_form, serial_number, year_of_manufacture ON firearms
BEGIN
    INSERT INTO firearms_fts (
        firearms_fts, rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
        origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
        cartridge, action_type_name, registered_as, registration_form, registered_to
    )
    VALUES (
        'delete',
        old.id,
        old.make,
        old.model,
        old.nickname,
        old.serial_number,
        old.caliber,
        old.notes,
        old.accessories,
        old.finish,
        (SELECT name FROM firearm_types WHERE id = old.firearm_type_id),
        CASE old.origin WHEN 'domestic' THEN 'Domestic' WHEN 'imported' THEN 'Imported' WHEN 'reimported' THEN 'Re-imported' END,
        old.year_of_manufacture,
        CASE WHEN old.origin = 'reimported' THEN 'United States' ELSE old.country_of_manufacture END,
        old.importer_name,
        old.original_make,
        old.original_model,
        old.original_serial_number,
        old.cartridge,
        (SELECT name FROM action_types WHERE id = old.action_type_id),
        (SELECT name FROM registration_classes WHERE id = old.registration_class_id),
        old.registration_form,
        old.registered_to
    );
    INSERT INTO firearms_fts (
        rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
        origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
        cartridge, action_type_name, registered_as, registration_form, registered_to
    )
    VALUES (
        new.id,
        new.make,
        new.model,
        new.nickname,
        new.serial_number,
        new.caliber,
        new.notes,
        new.accessories,
        new.finish,
        (SELECT name FROM firearm_types WHERE id = new.firearm_type_id),
        CASE new.origin WHEN 'domestic' THEN 'Domestic' WHEN 'imported' THEN 'Imported' WHEN 'reimported' THEN 'Re-imported' END,
        new.year_of_manufacture,
        CASE WHEN new.origin = 'reimported' THEN 'United States' ELSE new.country_of_manufacture END,
        new.importer_name,
        new.original_make,
        new.original_model,
        new.original_serial_number,
        new.cartridge,
        (SELECT name FROM action_types WHERE id = new.action_type_id),
        (SELECT name FROM registration_classes WHERE id = new.registration_class_id),
        new.registration_form,
        new.registered_to
    );
END;

DROP TRIGGER accessories_fts_after_update;
CREATE TRIGGER accessories_fts_after_update AFTER UPDATE OF accessory_kind_id, acquisition_source, caliber, cartridge, make, model, notes, serial_number ON accessories
BEGIN
    INSERT INTO accessories_fts (
        accessories_fts, rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes
    )
    VALUES (
        'delete',
        old.id,
        (SELECT name FROM accessory_kinds WHERE id = old.accessory_kind_id),
        old.make,
        old.model,
        old.serial_number,
        old.caliber,
        old.cartridge,
        old.acquisition_source,
        old.notes
    );
    INSERT INTO accessories_fts (
        rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes
    )
    VALUES (
        new.id,
        (SELECT name FROM accessory_kinds WHERE id = new.accessory_kind_id),
        new.make,
        new.model,
        new.serial_number,
        new.caliber,
        new.cartridge,
        new.acquisition_source,
        new.notes
    );
END;
