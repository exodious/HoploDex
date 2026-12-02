-- 029 FR-001, FR-004, FR-007, FR-014 (029 data-model.md): the places a collection
-- is kept, and where unscheduled coverage applies. Nothing is created and no
-- existing row changes: no record has a location, and a policy with unscheduled
-- coverage has no choice recorded, which 029 FR-014 treats as "not recorded".
CREATE TABLE storage_locations (
    id INTEGER PRIMARY KEY,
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

-- 029 FR-001: a name is one once trimmed and ignoring A to Z case, as a
-- policy's is (016).
CREATE UNIQUE INDEX idx_storage_locations_name ON storage_locations (trim(name) COLLATE NOCASE);

-- 029 research.md §1: always the record's effective location, a mounted
-- record's being its host's. RESTRICT: a location is deleted only after its
-- records have been moved (029 FR-003).
ALTER TABLE firearms ADD COLUMN storage_location_id INTEGER
    REFERENCES storage_locations (id) ON DELETE RESTRICT;
CREATE INDEX idx_firearms_storage_location ON firearms (storage_location_id)
    WHERE storage_location_id IS NOT NULL;

ALTER TABLE accessories ADD COLUMN storage_location_id INTEGER
    REFERENCES storage_locations (id) ON DELETE RESTRICT;
CREATE INDEX idx_accessories_storage_location ON accessories (storage_location_id)
    WHERE storage_location_id IS NOT NULL;

-- 029 FR-007: 1 is every location, 0 only the ones listed below, NULL no
-- choice (no unscheduled coverage, or one from before this step).
ALTER TABLE insurance_policies ADD COLUMN covers_every_storage_location INTEGER
    CHECK (covers_every_storage_location IS NULL OR covers_every_storage_location IN (0, 1));

CREATE TABLE insurance_policy_storage_locations (
    policy_id INTEGER NOT NULL REFERENCES insurance_policies (id) ON DELETE CASCADE,
    storage_location_id INTEGER NOT NULL REFERENCES storage_locations (id) ON DELETE RESTRICT,
    PRIMARY KEY (policy_id, storage_location_id)
) WITHOUT ROWID;
CREATE INDEX idx_policy_storage_locations_location
    ON insurance_policy_storage_locations (storage_location_id);

-- 003 FR-025: every change to collection data records that a backup is due
-- (see 0001_initial).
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
