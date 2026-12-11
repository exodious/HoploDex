-- 040 FR-008: how the database stores photos. NULL until the user chooses
-- (040 data-model.md).
ALTER TABLE collection_settings ADD COLUMN photo_size TEXT
    CHECK (photo_size IN ('full', 'smaller'));
ALTER TABLE collection_settings ADD COLUMN photo_details TEXT
    CHECK (photo_details IN ('keep', 'remove_location', 'remove'));
