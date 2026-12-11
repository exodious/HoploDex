-- 406: a record's number is never given to a later record. SQLite hands the
-- next new row the number of the newest row once that is deleted, unless the
-- table is AUTOINCREMENT, which it cannot become in place, so the four tables
-- a command names a record by are rebuilt in the order SQLite documents
-- (README.md, "Changing a table: the rebuild"): `storage_locations`,
-- `insurance_policies`, `firearms` and `accessories`. Every row keeps its id, so
-- every link to it stays valid; the copy makes SQLite keep each table's largest
-- number in `sqlite_sequence`. Nothing else changes: the columns, `CHECK`s,
-- indexes and triggers (the full-text triggers too) are the ones the steps up to
-- `0013_photo_storage.sql` left. The full-text indexes are keyed by the same
-- ids and keep their words, so they are not rebuilt. `photos`,
-- `document_attachments`, `disposition_history` and `mounts` are not rebuilt,
-- so no photo or document is copied.
--
-- Every trigger that names one of the four tables is dropped first and made
-- again at the end: SQLite checks every trigger when a table is renamed, and
-- one on `accessories` that names `firearms` fails while `firearms` is between
-- its drop and its rename. They are dropped here, in one place, rather than
-- with each table, since triggers of the four tables name each other, and
-- `mounts_active_*` and the policy-location triggers name them from other
-- tables.


DROP TRIGGER firearms_active_identity_insert;
DROP TRIGGER firearms_active_identity_update;
DROP TRIGGER firearms_action_allowed_insert;
DROP TRIGGER firearms_action_allowed_update;
DROP TRIGGER firearms_fields_apply_insert;
DROP TRIGGER firearms_fields_apply_update;
DROP TRIGGER firearms_uid_fixed;
DROP TRIGGER accessories_uid_fixed;
DROP TRIGGER accessories_uid_distinct;
DROP TRIGGER firearms_uid_distinct;
DROP TRIGGER insurance_policies_uid_fixed;
DROP TRIGGER mounts_active_insert;
DROP TRIGGER mounts_active_update;
DROP TRIGGER firearms_disposed_unmounted;
DROP TRIGGER accessories_disposed_unmounted;
DROP TRIGGER firearms_marks_backup_due_after_insert;
DROP TRIGGER firearms_marks_backup_due_after_update;
DROP TRIGGER firearms_marks_backup_due_after_delete;
DROP TRIGGER insurance_policies_marks_backup_due_after_insert;
DROP TRIGGER insurance_policies_marks_backup_due_after_update;
DROP TRIGGER insurance_policies_marks_backup_due_after_delete;
DROP TRIGGER accessories_marks_backup_due_after_insert;
DROP TRIGGER accessories_marks_backup_due_after_update;
DROP TRIGGER accessories_marks_backup_due_after_delete;
DROP TRIGGER insurance_policies_fts_after_insert;
DROP TRIGGER insurance_policies_fts_after_delete;
DROP TRIGGER insurance_policies_fts_after_update;
DROP TRIGGER firearms_fts_after_insert;
DROP TRIGGER firearms_fts_after_delete;
DROP TRIGGER firearms_fts_after_update;
DROP TRIGGER accessories_fts_after_insert;
DROP TRIGGER accessories_fts_after_delete;
DROP TRIGGER accessories_fts_after_update;
DROP TRIGGER storage_locations_uid_fixed;
DROP TRIGGER storage_locations_marks_backup_due_after_insert;
DROP TRIGGER storage_locations_marks_backup_due_after_update;
DROP TRIGGER storage_locations_marks_backup_due_after_delete;
DROP TRIGGER insurance_policy_storage_locations_marks_backup_due_after_insert;
DROP TRIGGER insurance_policy_storage_locations_marks_backup_due_after_update;
DROP TRIGGER insurance_policy_storage_locations_marks_backup_due_after_delete;
DROP TRIGGER firearms_marks_rebuild_due;
DROP TRIGGER accessories_marks_rebuild_due;
DROP TRIGGER insurance_policies_marks_rebuild_due;
DROP TRIGGER storage_locations_marks_rebuild_due;

-- storage_locations
CREATE TABLE new_storage_locations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- A permanent hidden identifier, made at creation and never changed, as
    -- policies, records, photos and documents have (029 data-model.md): what a
    -- restore from a backup matches a location by (029 FR-016). No IPC output
    -- carries it.
    uid TEXT NOT NULL UNIQUE CHECK (
        length(uid) = 36
        AND uid GLOB '????????-????-4???-????-????????????'
        AND substr(uid, 20, 1) IN ('8', '9', 'a', 'b')
        AND NOT (replace(uid, '-', '') GLOB '*[^0-9a-f]*')
    ),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

INSERT INTO new_storage_locations (id, uid, name, notes, created_at, updated_at)
    SELECT id, uid, name, notes, created_at, updated_at FROM storage_locations ORDER BY id;

DROP TABLE storage_locations;
ALTER TABLE new_storage_locations RENAME TO storage_locations;

CREATE UNIQUE INDEX idx_storage_locations_name ON storage_locations (trim(name) COLLATE NOCASE);

-- insurance_policies
CREATE TABLE new_insurance_policies (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- 009 FR-001 (009 research.md §1): a random version 4 UUID, set at
    -- creation and never changed, as firearms.uid. No IPC output carries it.
    uid TEXT NOT NULL UNIQUE CHECK (
        length(uid) = 36
        AND uid GLOB '????????-????-4???-????-????????????'
        AND substr(uid, 20, 1) IN ('8', '9', 'a', 'b')
        AND NOT (replace(uid, '-', '') GLOB '*[^0-9a-f]*')
    ),
    name TEXT NOT NULL,
    policy_number TEXT NOT NULL,
    insurance_company TEXT NOT NULL,
    company_contact TEXT,
    agent_name TEXT,
    agent_contact TEXT,
    -- 001 FR-027: optional free-form notes; blank input is stored as null.
    notes TEXT,
    -- 001 FR-027/FR-036: set => a blanket policy, whose limit is shared by every
    -- firearm not individually scheduled while the policy is in force.
    blanket_coverage_limit INTEGER CHECK (blanket_coverage_limit IS NULL OR blanket_coverage_limit >= 0),
    effective_start_date TEXT NOT NULL,
    effective_end_date TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL, limit_per_record INTEGER
    CHECK (limit_per_record IS NULL OR limit_per_record >= 0), mounted_accessories_share_limit INTEGER
    CHECK (mounted_accessories_share_limit IS NULL OR mounted_accessories_share_limit IN (0, 1)), covers_unattached_accessories INTEGER
    CHECK (covers_unattached_accessories IS NULL OR covers_unattached_accessories IN (0, 1)), covers_every_storage_location INTEGER
    CHECK (covers_every_storage_location IS NULL OR covers_every_storage_location IN (0, 1)),
    CHECK (effective_end_date > effective_start_date)
);

INSERT INTO new_insurance_policies (id, uid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact, notes, blanket_coverage_limit, effective_start_date, effective_end_date, created_at, updated_at, limit_per_record, mounted_accessories_share_limit, covers_unattached_accessories, covers_every_storage_location)
    SELECT id, uid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact, notes, blanket_coverage_limit, effective_start_date, effective_end_date, created_at, updated_at, limit_per_record, mounted_accessories_share_limit, covers_unattached_accessories, covers_every_storage_location FROM insurance_policies ORDER BY id;

DROP TABLE insurance_policies;
ALTER TABLE new_insurance_policies RENAME TO insurance_policies;

CREATE UNIQUE INDEX idx_insurance_policies_name ON insurance_policies (trim(name) COLLATE NOCASE);

-- firearms
CREATE TABLE new_firearms (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- 006 FR-019/FR-022 (006 data-model.md "Entity: Record
    -- Identifier"): a random version 4 UUID, lowercase and hyphenated, set at
    -- creation and never changed. No IPC output carries it.
    uid TEXT NOT NULL UNIQUE CHECK (
        length(uid) = 36
        AND uid GLOB '????????-????-4???-????-????????????'
        AND substr(uid, 20, 1) IN ('8', '9', 'a', 'b')
        AND NOT (replace(uid, '-', '') GLOB '*[^0-9a-f]*')
    ),
    make TEXT NOT NULL,
    model TEXT NOT NULL,
    serial_number TEXT,
    nickname TEXT,
    no_serial_attested INTEGER NOT NULL DEFAULT 0 CHECK (no_serial_attested IN (0, 1)),
    caliber TEXT NOT NULL,
    -- 004 FR-001: the exact round, free text
    -- (NULL = none). Stored on the record, never looked up in the catalog
    -- (004 FR-004). The 100-character cap applies on entry only (004 FR-015), so it
    -- has no CHECK: an existing longer value stays valid.
    cartridge TEXT,
    firearm_type_id INTEGER NOT NULL REFERENCES firearm_types (id),
    -- 004 FR-017: NULL = not specified. Must
    -- be allowed for the type (the triggers below).
    action_type_id INTEGER REFERENCES action_types (id),
    notes TEXT,
    accessories TEXT,
    -- 001 FR-039: optional physical details. Lengths are stored in hundredths of
    -- an inch, weight in tenths of an ounce, so they stay exact integers.
    barrel_length_hundredths INTEGER CHECK (barrel_length_hundredths IS NULL OR barrel_length_hundredths > 0),
    overall_length_hundredths INTEGER CHECK (overall_length_hundredths IS NULL OR overall_length_hundredths > 0),
    weight_tenths_oz INTEGER CHECK (weight_tenths_oz IS NULL OR weight_tenths_oz > 0),
    capacity INTEGER CHECK (capacity IS NULL OR capacity >= 1),
    finish TEXT,
    condition TEXT
        CHECK (condition IS NULL OR condition IN ('new_in_box', 'like_new', 'excellent', 'good', 'fair', 'poor')),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disposed')),
    estimated_value INTEGER CHECK (estimated_value IS NULL OR estimated_value >= 0),
    acquisition_source TEXT,
    acquisition_date TEXT,
    acquisition_price INTEGER CHECK (acquisition_price IS NULL OR acquisition_price >= 0),
    disposition_type TEXT
        CHECK (
            disposition_type IS NULL
            OR disposition_type IN ('sold', 'traded', 'gifted', 'destroyed', 'lost_stolen')
        ),
    disposition_recipient TEXT,
    disposition_date TEXT,
    disposition_price INTEGER CHECK (disposition_price IS NULL OR disposition_price >= 0),
    thumbnail_photo_id INTEGER REFERENCES photos (id) ON DELETE SET NULL,
    insurance_policy_id INTEGER REFERENCES insurance_policies (id) ON DELETE RESTRICT,
    scheduled_coverage_amount INTEGER CHECK (scheduled_coverage_amount IS NULL OR scheduled_coverage_amount >= 0),
    -- specs/002-firearm-identification: how the firearm is identified and
    -- marked. `origin` NULL means not specified. See 002 data-model.md's
    -- "Entity: Firearm (extended)".
    origin TEXT,
    year_of_manufacture INTEGER,
    country_of_manufacture TEXT,
    importer_name TEXT,
    original_make TEXT,
    original_model TEXT,
    original_serial_number TEXT,
    -- 005 FR-007/FR-009: what the item is
    -- registered as (NULL = none) and the optional details of that
    -- registration. The text fields carry no length CHECK: 004's entry rules
    -- apply on entry only.
    registration_class_id INTEGER REFERENCES registration_classes (id),
    registration_form TEXT,
    registration_approved TEXT,
    registered_to TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL, value_updated_on TEXT
    CHECK (value_updated_on IS NULL OR (length(value_updated_on) = 10
        AND value_updated_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'))
    -- 023 FR-001: no value, no value date.
    CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL), verified_on TEXT
    CHECK (verified_on IS NULL OR (length(verified_on) = 10
        AND verified_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')), acquisition_type TEXT
    CHECK (acquisition_type IS NULL
           OR acquisition_type IN ('bought', 'traded', 'gifted', 'inherited', 'built', 'other')), storage_location_id INTEGER
    REFERENCES storage_locations (id) ON DELETE RESTRICT,
    -- 001 FR-029: a serial number, or the attestation that there is none; never both.
    CHECK ((serial_number IS NOT NULL) <> (no_serial_attested = 1)),
    -- 001 FR-014/FR-036: scheduled under a policy with its own amount, or not
    -- scheduled at all. Blanket coverage is computed, never stored here.
    CHECK ((insurance_policy_id IS NULL) = (scheduled_coverage_amount IS NULL)),
    -- 002 FR-001 to FR-004
    CHECK (origin IS NULL OR origin IN ('domestic', 'imported', 'reimported')),
    CHECK (year_of_manufacture IS NULL OR year_of_manufacture BETWEEN 1400 AND 9999),
    CHECK (country_of_manufacture IS NULL OR origin = 'imported'),
    CHECK (
        (importer_name IS NULL AND original_make IS NULL
         AND original_model IS NULL AND original_serial_number IS NULL)
        OR origin IN ('imported', 'reimported')
    ),
    -- 005 FR-009: no details without a classification.
    CHECK (
        registration_class_id IS NOT NULL
        OR (registration_form IS NULL AND registration_approved IS NULL AND registered_to IS NULL)
    )
);

INSERT INTO new_firearms (id, uid, make, model, serial_number, nickname, no_serial_attested, caliber, cartridge, firearm_type_id, action_type_id, notes, accessories, barrel_length_hundredths, overall_length_hundredths, weight_tenths_oz, capacity, finish, condition, status, estimated_value, acquisition_source, acquisition_date, acquisition_price, disposition_type, disposition_recipient, disposition_date, disposition_price, thumbnail_photo_id, insurance_policy_id, scheduled_coverage_amount, origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number, registration_class_id, registration_form, registration_approved, registered_to, created_at, updated_at, value_updated_on, verified_on, acquisition_type, storage_location_id)
    SELECT id, uid, make, model, serial_number, nickname, no_serial_attested, caliber, cartridge, firearm_type_id, action_type_id, notes, accessories, barrel_length_hundredths, overall_length_hundredths, weight_tenths_oz, capacity, finish, condition, status, estimated_value, acquisition_source, acquisition_date, acquisition_price, disposition_type, disposition_recipient, disposition_date, disposition_price, thumbnail_photo_id, insurance_policy_id, scheduled_coverage_amount, origin, year_of_manufacture, country_of_manufacture, importer_name, original_make, original_model, original_serial_number, registration_class_id, registration_form, registration_approved, registered_to, created_at, updated_at, value_updated_on, verified_on, acquisition_type, storage_location_id FROM firearms ORDER BY id;

DROP TABLE firearms;
ALTER TABLE new_firearms RENAME TO firearms;

CREATE INDEX idx_firearms_type ON firearms (firearm_type_id);

CREATE INDEX idx_firearms_caliber ON firearms (caliber);

CREATE INDEX idx_firearms_cartridge ON firearms (cartridge);

CREATE INDEX idx_firearms_registered_to ON firearms (registered_to) WHERE registered_to IS NOT NULL;

CREATE INDEX idx_firearms_registration_form ON firearms (registration_form) WHERE registration_form IS NOT NULL;

CREATE INDEX idx_firearms_make ON firearms (make);

CREATE INDEX idx_firearms_make_model ON firearms (make, model);

CREATE INDEX idx_firearms_status ON firearms (status);

CREATE INDEX idx_firearms_insurance_policy ON firearms (insurance_policy_id);

CREATE UNIQUE INDEX idx_firearms_active_nickname
    ON firearms (nickname COLLATE NOCASE)
    WHERE status = 'active' AND nickname IS NOT NULL;

CREATE INDEX idx_firearms_active_identity
    ON firearms (make COLLATE NOCASE, model COLLATE NOCASE, serial_number COLLATE NOCASE)
    WHERE status = 'active' AND serial_number IS NOT NULL;

CREATE INDEX idx_firearms_identity_key
    ON firearms (lower(trim(make)), lower(trim(model)), lower(trim(serial_number)));

CREATE INDEX idx_firearms_original_serial
    ON firearms (original_serial_number COLLATE NOCASE)
    WHERE status = 'active' AND original_serial_number IS NOT NULL;

CREATE INDEX idx_firearms_acquisition_source ON firearms (acquisition_source)
    WHERE acquisition_source IS NOT NULL;

CREATE INDEX idx_firearms_storage_location ON firearms (storage_location_id)
    WHERE storage_location_id IS NOT NULL;

-- accessories
CREATE TABLE new_accessories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uid TEXT NOT NULL UNIQUE CHECK (
        length(uid) = 36
        AND uid GLOB '????????-????-4???-????-????????????'
        AND substr(uid, 20, 1) IN ('8', '9', 'a', 'b')
        AND NOT (replace(uid, '-', '') GLOB '*[^0-9a-f]*')
    ),
    accessory_kind_id INTEGER NOT NULL REFERENCES accessory_kinds (id),
    -- 006 FR-001: make and model required, as a firearm's, so every accessory
    -- has a name of its own (006 FR-005); the rest optional. 004's entry rules
    -- apply on entry only, so no length CHECK (an existing longer value
    -- stays valid).
    make TEXT NOT NULL,
    model TEXT NOT NULL,
    serial_number TEXT,
    caliber TEXT,
    cartridge TEXT,
    notes TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disposed')),
    estimated_value INTEGER CHECK (estimated_value IS NULL OR estimated_value >= 0),
    acquisition_source TEXT,
    acquisition_date TEXT,
    acquisition_price INTEGER CHECK (acquisition_price IS NULL OR acquisition_price >= 0),
    disposition_type TEXT
        CHECK (
            disposition_type IS NULL
            OR disposition_type IN ('sold', 'traded', 'gifted', 'destroyed', 'lost_stolen')
        ),
    disposition_recipient TEXT,
    disposition_date TEXT,
    disposition_price INTEGER CHECK (disposition_price IS NULL OR disposition_price >= 0),
    thumbnail_photo_id INTEGER REFERENCES photos (id) ON DELETE SET NULL,
    insurance_policy_id INTEGER REFERENCES insurance_policies (id) ON DELETE RESTRICT,
    scheduled_coverage_amount INTEGER CHECK (scheduled_coverage_amount IS NULL OR scheduled_coverage_amount >= 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL, value_updated_on TEXT
    CHECK (value_updated_on IS NULL OR (length(value_updated_on) = 10
        AND value_updated_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'))
    CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL), verified_on TEXT
    CHECK (verified_on IS NULL OR (length(verified_on) = 10
        AND verified_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')), acquisition_type TEXT
    CHECK (acquisition_type IS NULL
           OR acquisition_type IN ('bought', 'traded', 'gifted', 'inherited', 'built', 'other')), storage_location_id INTEGER
    REFERENCES storage_locations (id) ON DELETE RESTRICT,
    CHECK ((insurance_policy_id IS NULL) = (scheduled_coverage_amount IS NULL))
);

INSERT INTO new_accessories (id, uid, accessory_kind_id, make, model, serial_number, caliber, cartridge, notes, status, estimated_value, acquisition_source, acquisition_date, acquisition_price, disposition_type, disposition_recipient, disposition_date, disposition_price, thumbnail_photo_id, insurance_policy_id, scheduled_coverage_amount, created_at, updated_at, value_updated_on, verified_on, acquisition_type, storage_location_id)
    SELECT id, uid, accessory_kind_id, make, model, serial_number, caliber, cartridge, notes, status, estimated_value, acquisition_source, acquisition_date, acquisition_price, disposition_type, disposition_recipient, disposition_date, disposition_price, thumbnail_photo_id, insurance_policy_id, scheduled_coverage_amount, created_at, updated_at, value_updated_on, verified_on, acquisition_type, storage_location_id FROM accessories ORDER BY id;

DROP TABLE accessories;
ALTER TABLE new_accessories RENAME TO accessories;

CREATE INDEX idx_accessories_kind ON accessories (accessory_kind_id);

CREATE INDEX idx_accessories_status ON accessories (status);

CREATE INDEX idx_accessories_insurance_policy ON accessories (insurance_policy_id);

CREATE INDEX idx_accessories_make ON accessories (make);

CREATE INDEX idx_accessories_make_model ON accessories (make, model);

CREATE INDEX idx_accessories_caliber ON accessories (caliber) WHERE caliber IS NOT NULL;

CREATE INDEX idx_accessories_cartridge ON accessories (cartridge) WHERE cartridge IS NOT NULL;

CREATE INDEX idx_accessories_acquisition_source ON accessories (acquisition_source)
    WHERE acquisition_source IS NOT NULL;

CREATE INDEX idx_accessories_storage_location ON accessories (storage_location_id)
    WHERE storage_location_id IS NOT NULL;

-- The triggers again.

CREATE TRIGGER firearms_active_identity_insert BEFORE INSERT ON firearms
WHEN NEW.status = 'active' AND NEW.serial_number IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'active firearm with the same make, model and serial number exists')
    WHERE EXISTS (
        SELECT 1 FROM firearms
        WHERE status = 'active'
          AND make COLLATE NOCASE = NEW.make
          AND model COLLATE NOCASE = NEW.model
          AND serial_number COLLATE NOCASE = NEW.serial_number
          AND NOT (
              NEW.year_of_manufacture IS NOT NULL AND year_of_manufacture IS NOT NULL
              AND year_of_manufacture <> NEW.year_of_manufacture
          )
    );
END;

CREATE TRIGGER firearms_active_identity_update BEFORE UPDATE ON firearms
WHEN NEW.status = 'active' AND NEW.serial_number IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'active firearm with the same make, model and serial number exists')
    WHERE EXISTS (
        SELECT 1 FROM firearms
        WHERE id <> NEW.id
          AND status = 'active'
          AND make COLLATE NOCASE = NEW.make
          AND model COLLATE NOCASE = NEW.model
          AND serial_number COLLATE NOCASE = NEW.serial_number
          AND NOT (
              NEW.year_of_manufacture IS NOT NULL AND year_of_manufacture IS NOT NULL
              AND year_of_manufacture <> NEW.year_of_manufacture
          )
    );
END;

CREATE TRIGGER firearms_action_allowed_insert BEFORE INSERT ON firearms
WHEN NEW.action_type_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'action type not allowed for this firearm type')
    WHERE EXISTS (SELECT 1 FROM firearm_type_actions WHERE firearm_type_id = NEW.firearm_type_id)
      AND NOT EXISTS (
          SELECT 1 FROM firearm_type_actions
          WHERE firearm_type_id = NEW.firearm_type_id AND action_type_id = NEW.action_type_id
      );
END;

CREATE TRIGGER firearms_action_allowed_update BEFORE UPDATE OF action_type_id, firearm_type_id ON firearms
WHEN NEW.action_type_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'action type not allowed for this firearm type')
    WHERE EXISTS (SELECT 1 FROM firearm_type_actions WHERE firearm_type_id = NEW.firearm_type_id)
      AND NOT EXISTS (
          SELECT 1 FROM firearm_type_actions
          WHERE firearm_type_id = NEW.firearm_type_id AND action_type_id = NEW.action_type_id
      );
END;

CREATE TRIGGER firearms_fields_apply_insert BEFORE INSERT ON firearms
WHEN NEW.action_type_id IS NOT NULL OR NEW.barrel_length_hundredths IS NOT NULL OR NEW.capacity IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'a field that does not apply to this firearm type has a value')
    FROM firearm_types t
    WHERE t.id = NEW.firearm_type_id
      AND ((NEW.action_type_id IS NOT NULL AND t.action_type_applies = 0)
        OR (NEW.barrel_length_hundredths IS NOT NULL AND t.barrel_length_applies = 0)
        OR (NEW.capacity IS NOT NULL AND t.capacity_applies = 0));
END;

CREATE TRIGGER firearms_fields_apply_update BEFORE UPDATE OF firearm_type_id, action_type_id, barrel_length_hundredths, capacity ON firearms
WHEN NEW.action_type_id IS NOT NULL OR NEW.barrel_length_hundredths IS NOT NULL OR NEW.capacity IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'a field that does not apply to this firearm type has a value')
    FROM firearm_types t
    WHERE t.id = NEW.firearm_type_id
      AND ((NEW.action_type_id IS NOT NULL AND t.action_type_applies = 0)
        OR (NEW.barrel_length_hundredths IS NOT NULL AND t.barrel_length_applies = 0)
        OR (NEW.capacity IS NOT NULL AND t.capacity_applies = 0));
END;

CREATE TRIGGER firearms_uid_fixed BEFORE UPDATE OF uid ON firearms
WHEN NEW.uid IS NOT OLD.uid
BEGIN SELECT RAISE(ABORT, 'a record identifier never changes'); END;

CREATE TRIGGER accessories_uid_fixed BEFORE UPDATE OF uid ON accessories
WHEN NEW.uid IS NOT OLD.uid
BEGIN SELECT RAISE(ABORT, 'a record identifier never changes'); END;

CREATE TRIGGER accessories_uid_distinct BEFORE INSERT ON accessories
BEGIN
    SELECT RAISE(ABORT, 'record identifier already used by a firearm')
    WHERE EXISTS (SELECT 1 FROM firearms WHERE uid = NEW.uid);
END;

CREATE TRIGGER firearms_uid_distinct BEFORE INSERT ON firearms
BEGIN
    SELECT RAISE(ABORT, 'record identifier already used by an accessory')
    WHERE EXISTS (SELECT 1 FROM accessories WHERE uid = NEW.uid);
END;

CREATE TRIGGER insurance_policies_uid_fixed BEFORE UPDATE OF uid ON insurance_policies
WHEN NEW.uid IS NOT OLD.uid
BEGIN SELECT RAISE(ABORT, 'a record identifier never changes'); END;

CREATE TRIGGER mounts_active_insert BEFORE INSERT ON mounts
BEGIN
    SELECT RAISE(ABORT, 'a mount needs an active item and an active host')
    WHERE COALESCE((SELECT status FROM firearms WHERE id = NEW.item_firearm_id),
                   (SELECT status FROM accessories WHERE id = NEW.item_accessory_id)) IS NOT 'active'
       OR COALESCE((SELECT status FROM firearms WHERE id = NEW.host_firearm_id),
                   (SELECT status FROM accessories WHERE id = NEW.host_accessory_id)) IS NOT 'active';
END;

CREATE TRIGGER mounts_active_update BEFORE UPDATE ON mounts
BEGIN
    SELECT RAISE(ABORT, 'a mount needs an active item and an active host')
    WHERE COALESCE((SELECT status FROM firearms WHERE id = NEW.item_firearm_id),
                   (SELECT status FROM accessories WHERE id = NEW.item_accessory_id)) IS NOT 'active'
       OR COALESCE((SELECT status FROM firearms WHERE id = NEW.host_firearm_id),
                   (SELECT status FROM accessories WHERE id = NEW.host_accessory_id)) IS NOT 'active';
END;

CREATE TRIGGER firearms_disposed_unmounted BEFORE UPDATE OF status ON firearms
WHEN NEW.status = 'disposed'
BEGIN
    SELECT RAISE(ABORT, 'a disposed record cannot be mounted or carry mounts')
    WHERE EXISTS (SELECT 1 FROM mounts WHERE item_firearm_id = NEW.id OR host_firearm_id = NEW.id);
END;

CREATE TRIGGER accessories_disposed_unmounted BEFORE UPDATE OF status ON accessories
WHEN NEW.status = 'disposed'
BEGIN
    SELECT RAISE(ABORT, 'a disposed record cannot be mounted or carry mounts')
    WHERE EXISTS (SELECT 1 FROM mounts WHERE item_accessory_id = NEW.id OR host_accessory_id = NEW.id);
END;

CREATE TRIGGER firearms_marks_backup_due_after_insert AFTER INSERT ON firearms
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER firearms_marks_backup_due_after_update AFTER UPDATE ON firearms
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER firearms_marks_backup_due_after_delete AFTER DELETE ON firearms
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policies_marks_backup_due_after_insert AFTER INSERT ON insurance_policies
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policies_marks_backup_due_after_update AFTER UPDATE ON insurance_policies
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policies_marks_backup_due_after_delete AFTER DELETE ON insurance_policies
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER accessories_marks_backup_due_after_insert AFTER INSERT ON accessories
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER accessories_marks_backup_due_after_update AFTER UPDATE ON accessories
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER accessories_marks_backup_due_after_delete AFTER DELETE ON accessories
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policies_fts_after_insert AFTER INSERT ON insurance_policies
BEGIN
    INSERT INTO insurance_policies_fts (
        rowid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact, notes
    )
    VALUES (
        new.id, new.name, new.policy_number, new.insurance_company, new.company_contact,
        new.agent_name, new.agent_contact, new.notes
    );
END;

CREATE TRIGGER insurance_policies_fts_after_delete AFTER DELETE ON insurance_policies
BEGIN
    INSERT INTO insurance_policies_fts (
        insurance_policies_fts, rowid, name, policy_number, insurance_company, company_contact,
        agent_name, agent_contact, notes
    )
    VALUES (
        'delete', old.id, old.name, old.policy_number, old.insurance_company, old.company_contact,
        old.agent_name, old.agent_contact, old.notes
    );
END;

CREATE TRIGGER insurance_policies_fts_after_update AFTER UPDATE ON insurance_policies
BEGIN
    INSERT INTO insurance_policies_fts (
        insurance_policies_fts, rowid, name, policy_number, insurance_company, company_contact,
        agent_name, agent_contact, notes
    )
    VALUES (
        'delete', old.id, old.name, old.policy_number, old.insurance_company, old.company_contact,
        old.agent_name, old.agent_contact, old.notes
    );
    INSERT INTO insurance_policies_fts (
        rowid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact, notes
    )
    VALUES (
        new.id, new.name, new.policy_number, new.insurance_company, new.company_contact,
        new.agent_name, new.agent_contact, new.notes
    );
END;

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

CREATE TRIGGER storage_locations_uid_fixed BEFORE UPDATE OF uid ON storage_locations
WHEN NEW.uid IS NOT OLD.uid
BEGIN SELECT RAISE(ABORT, 'a record identifier never changes'); END;

CREATE TRIGGER storage_locations_marks_backup_due_after_insert AFTER INSERT ON storage_locations
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER storage_locations_marks_backup_due_after_update AFTER UPDATE ON storage_locations
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER storage_locations_marks_backup_due_after_delete AFTER DELETE ON storage_locations
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policy_storage_locations_marks_backup_due_after_insert
    AFTER INSERT ON insurance_policy_storage_locations
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policy_storage_locations_marks_backup_due_after_update
    AFTER UPDATE ON insurance_policy_storage_locations
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER insurance_policy_storage_locations_marks_backup_due_after_delete
    AFTER DELETE ON insurance_policy_storage_locations
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER firearms_marks_rebuild_due AFTER DELETE ON firearms
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;

CREATE TRIGGER accessories_marks_rebuild_due AFTER DELETE ON accessories
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;

CREATE TRIGGER insurance_policies_marks_rebuild_due AFTER DELETE ON insurance_policies
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;

CREATE TRIGGER storage_locations_marks_rebuild_due AFTER DELETE ON storage_locations
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;
