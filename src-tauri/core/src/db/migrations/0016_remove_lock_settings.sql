-- 043: how a computer locks is a setting of the computer, kept in its settings
-- file, so the database no longer holds it. The three columns go; every other
-- column and value of the single row stays. Nothing here is read by an earlier
-- step, and the table's three backup-due triggers name no column.
ALTER TABLE collection_settings DROP COLUMN idle_lock_enabled;
ALTER TABLE collection_settings DROP COLUMN idle_lock_minutes;
ALTER TABLE collection_settings DROP COLUMN lock_on_screen_lock;
