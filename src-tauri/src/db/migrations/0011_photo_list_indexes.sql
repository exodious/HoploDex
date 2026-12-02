-- 001 FR-007, 001 FR-008, 031 FR-012: a photo's name, type, sort order, date and
-- thumbnail are stored after its original, so anything that asked for one read the
-- original whole first (about 2 ms a MiB): a record's photo strip, adding a photo
-- (its next sort order), deleting the main photo, a browse tile's thumbnail and the
-- restore comparison, over 1 s for a record near its limits of 50 photos and 1 GiB.
-- The owner indexes now hold the sort order, name, type and date after the owner,
-- and `idx_photos_summary`, led by the id, holds what a summary reads, thumbnail
-- included, so each reads an index alone (about 12 KiB more file a photo). It is
-- named with `INDEXED BY`, since the planner keeps the rowid for `WHERE id = ?`.
-- 0001 made the owner indexes on the owner alone; the foreign keys' cascades and
-- every lookup by owner still use them. A rebuild of `photos` must recreate all three.
DROP INDEX idx_photos_firearm;
CREATE INDEX idx_photos_firearm ON photos (firearm_id, sort_order, original_filename, mime_type, created_at);
DROP INDEX idx_photos_accessory;
CREATE INDEX idx_photos_accessory ON photos (accessory_id, sort_order, original_filename, mime_type, created_at)
    WHERE accessory_id IS NOT NULL;
CREATE INDEX idx_photos_summary ON photos (id, firearm_id, accessory_id, original_filename, mime_type, sort_order, created_at, thumbnail_bytes);
