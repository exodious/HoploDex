-- 027 FR-001, FR-007 (027 data-model.md): how a firearm or an accessory was
-- acquired. A new nullable column, so no table is rebuilt and no existing row
-- changes: Acquired from (`acquisition_source`) keeps every value as typed,
-- and `acquisition_type` starts NULL, nothing guessed.
ALTER TABLE firearms ADD COLUMN acquisition_type TEXT
    CHECK (acquisition_type IS NULL
           OR acquisition_type IN ('bought', 'traded', 'gifted', 'inherited', 'built', 'other'));

-- Suggestions read each table's values in order from a covering index
-- (027 research.md §4).
CREATE INDEX idx_firearms_acquisition_source ON firearms (acquisition_source)
    WHERE acquisition_source IS NOT NULL;

ALTER TABLE accessories ADD COLUMN acquisition_type TEXT
    CHECK (acquisition_type IS NULL
           OR acquisition_type IN ('bought', 'traded', 'gifted', 'inherited', 'built', 'other'));

-- Suggestions read each table's values in order from a covering index
-- (027 research.md §4).
CREATE INDEX idx_accessories_acquisition_source ON accessories (acquisition_source)
    WHERE acquisition_source IS NOT NULL;

-- 027 FR-012 (027 research.md §1): both full-text indexes also hold Acquired from
-- and the How acquired label (kept in step with `AcquisitionType::label`). An
-- FTS5 table's columns can't be altered, so each is made again, as
-- 0002_fts5 made it plus those, and filled with the triggers' own
-- expressions, since a trigger's 'delete' must give exactly what was indexed.
-- Each update trigger fires only for the columns its body reads, as
-- 0006_review_dates left it (023 research.md §4), the two new ones included.
DROP TRIGGER firearms_fts_after_insert;
DROP TRIGGER firearms_fts_after_delete;
DROP TRIGGER firearms_fts_after_update;
DROP TABLE firearms_fts;

CREATE VIRTUAL TABLE firearms_fts USING fts5(
    make,
    model,
    nickname,
    serial_number,
    caliber,
    notes,
    accessories,
    finish,
    firearm_type_name,
    origin,
    year_of_manufacture,
    country_of_manufacture,
    importer_name,
    original_make,
    original_model,
    original_serial_number,
    cartridge,
    action_type_name,
    registered_as,
    registration_form,
    registered_to,
    acquisition_source,
    acquisition_type_name,
    content = 'firearms',
    content_rowid = 'id',
    tokenize = 'trigram remove_diacritics 1'
);

INSERT INTO firearms_fts (
    rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
    origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
    cartridge, action_type_name, registered_as, registration_form, registered_to,
    acquisition_source, acquisition_type_name
)
SELECT
    r.id,
    r.make,
    r.model,
    r.nickname,
    r.serial_number,
    r.caliber,
    r.notes,
    r.accessories,
    r.finish,
    (SELECT name FROM firearm_types WHERE id = r.firearm_type_id),
    CASE r.origin WHEN 'domestic' THEN 'Domestic' WHEN 'imported' THEN 'Imported' WHEN 'reimported' THEN 'Re-imported' END,
    r.year_of_manufacture,
    CASE WHEN r.origin = 'reimported' THEN 'United States' ELSE r.country_of_manufacture END,
    r.importer_name,
    r.original_make,
    r.original_model,
    r.original_serial_number,
    r.cartridge,
    (SELECT name FROM action_types WHERE id = r.action_type_id),
    (SELECT name FROM registration_classes WHERE id = r.registration_class_id),
    r.registration_form,
    r.registered_to,
    r.acquisition_source,
    CASE r.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
FROM firearms AS r;

CREATE TRIGGER firearms_fts_after_insert AFTER INSERT ON firearms
BEGIN
    INSERT INTO firearms_fts (
        rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
        origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
        cartridge, action_type_name, registered_as, registration_form, registered_to,
        acquisition_source, acquisition_type_name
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
        new.registered_to,
        new.acquisition_source,
        CASE new.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
END;

CREATE TRIGGER firearms_fts_after_delete AFTER DELETE ON firearms
BEGIN
    INSERT INTO firearms_fts (
        firearms_fts, rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
        origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
        cartridge, action_type_name, registered_as, registration_form, registered_to,
        acquisition_source, acquisition_type_name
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
        old.registered_to,
        old.acquisition_source,
        CASE old.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
END;

CREATE TRIGGER firearms_fts_after_update AFTER UPDATE OF accessories, acquisition_source, acquisition_type, action_type_id, caliber, cartridge, country_of_manufacture, finish, firearm_type_id, importer_name, make, model, nickname, notes, origin, original_make, original_model, original_serial_number, registered_to, registration_class_id, registration_form, serial_number, year_of_manufacture ON firearms
BEGIN
    INSERT INTO firearms_fts (
        firearms_fts, rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
        origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
        cartridge, action_type_name, registered_as, registration_form, registered_to,
        acquisition_source, acquisition_type_name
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
        old.registered_to,
        old.acquisition_source,
        CASE old.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
    INSERT INTO firearms_fts (
        rowid, make, model, nickname, serial_number, caliber, notes, accessories, finish, firearm_type_name,
        origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number,
        cartridge, action_type_name, registered_as, registration_form, registered_to,
        acquisition_source, acquisition_type_name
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
        new.registered_to,
        new.acquisition_source,
        CASE new.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
END;

DROP TRIGGER accessories_fts_after_insert;
DROP TRIGGER accessories_fts_after_delete;
DROP TRIGGER accessories_fts_after_update;
DROP TABLE accessories_fts;

CREATE VIRTUAL TABLE accessories_fts USING fts5(
    kind_name,
    make,
    model,
    serial_number,
    caliber,
    cartridge,
    acquisition_source,
    notes,
    acquisition_type_name,
    content = 'accessories',
    content_rowid = 'id',
    tokenize = 'trigram remove_diacritics 1'
);

INSERT INTO accessories_fts (
    rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes,
    acquisition_type_name
)
SELECT
    r.id,
    (SELECT name FROM accessory_kinds WHERE id = r.accessory_kind_id),
    r.make,
    r.model,
    r.serial_number,
    r.caliber,
    r.cartridge,
    r.acquisition_source,
    r.notes,
    CASE r.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
FROM accessories AS r;

CREATE TRIGGER accessories_fts_after_insert AFTER INSERT ON accessories
BEGIN
    INSERT INTO accessories_fts (
        rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes,
        acquisition_type_name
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
        new.notes,
        CASE new.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
END;

CREATE TRIGGER accessories_fts_after_delete AFTER DELETE ON accessories
BEGIN
    INSERT INTO accessories_fts (
        accessories_fts, rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes,
        acquisition_type_name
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
        old.notes,
        CASE old.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
END;

CREATE TRIGGER accessories_fts_after_update AFTER UPDATE OF accessory_kind_id, acquisition_source, acquisition_type, caliber, cartridge, make, model, notes, serial_number ON accessories
BEGIN
    INSERT INTO accessories_fts (
        accessories_fts, rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes,
        acquisition_type_name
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
        old.notes,
        CASE old.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
    INSERT INTO accessories_fts (
        rowid, kind_name, make, model, serial_number, caliber, cartridge, acquisition_source, notes,
        acquisition_type_name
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
        new.notes,
        CASE new.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END
    );
END;
