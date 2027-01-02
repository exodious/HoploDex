-- #496: the kept changes may also be a bulk edit's, which is an edit with no
-- single target. SQLite cannot change a CHECK, so the table is rebuilt; its one
-- row, if any, is copied as it is.
CREATE TABLE new_pending_changes (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    kind TEXT NOT NULL CHECK (kind IN ('firearm', 'policy', 'accessory', 'location', 'bulkEdit')),
    mode TEXT NOT NULL CHECK (mode IN ('add', 'edit', 'dispose', 'restore', 'coverage')),
    target_id INTEGER,
    label TEXT NOT NULL,
    form_version INTEGER NOT NULL,
    values_json TEXT NOT NULL CHECK (length(values_json) <= 1048576),
    saved_at TEXT NOT NULL,
    CHECK (mode <> 'coverage' OR kind IN ('firearm', 'accessory')),
    CHECK (kind <> 'bulkEdit' OR (mode = 'edit' AND target_id IS NULL)),
    CHECK (target_id IS NOT NULL OR mode = 'add' OR kind = 'bulkEdit')
);

INSERT INTO new_pending_changes
    (id, kind, mode, target_id, label, form_version, values_json, saved_at)
SELECT id, kind, mode, target_id, label, form_version, values_json, saved_at
FROM pending_changes;

DROP TABLE pending_changes;
ALTER TABLE new_pending_changes RENAME TO pending_changes;
