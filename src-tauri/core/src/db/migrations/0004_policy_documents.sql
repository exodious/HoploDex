-- 019 FR-001, 019 research.md §2: a document belongs to exactly one firearm,
-- accessory or insurance policy. The owner CHECK changes, so the table is
-- rebuilt in the order db/migrations/README.md gives ("Changing a table: the
-- rebuild"). Every row keeps its id (the names index's rowid), uid, owner,
-- content, name, type and date; policy_id is NULL for each. The runner turns
-- foreign keys off around the step, so DROP TABLE deletes no row and fires no
-- trigger, and document_names_fts, which names its content table by name,
-- reads the rebuilt table as it read the old one.
CREATE TABLE new_document_attachments (
    id INTEGER PRIMARY KEY,
    uid TEXT NOT NULL UNIQUE CHECK (
        length(uid) = 36
        AND uid GLOB '????????-????-4???-????-????????????'
        AND substr(uid, 20, 1) IN ('8', '9', 'a', 'b')
        AND NOT (replace(uid, '-', '') GLOB '*[^0-9a-f]*')
    ),
    firearm_id INTEGER REFERENCES firearms (id) ON DELETE CASCADE,
    accessory_id INTEGER REFERENCES accessories (id) ON DELETE CASCADE,
    -- 019 FR-005: a policy's documents are deleted with it.
    policy_id INTEGER REFERENCES insurance_policies (id) ON DELETE CASCADE,
    file_bytes BLOB NOT NULL,
    original_filename TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    created_at TEXT NOT NULL,
    CHECK ((firearm_id IS NOT NULL) + (accessory_id IS NOT NULL) + (policy_id IS NOT NULL) = 1)
);

INSERT INTO new_document_attachments (id, uid, firearm_id, accessory_id, file_bytes,
                                      original_filename, mime_type, created_at)
    SELECT id, uid, firearm_id, accessory_id, file_bytes, original_filename, mime_type,
           created_at
    FROM document_attachments;

DROP TABLE document_attachments;
ALTER TABLE new_document_attachments RENAME TO document_attachments;

-- 0001_initial's indexes and triggers, word for word, and one for policies.
CREATE INDEX idx_document_attachments_firearm ON document_attachments (firearm_id);
CREATE INDEX idx_document_attachments_accessory ON document_attachments (accessory_id) WHERE accessory_id IS NOT NULL;
CREATE INDEX idx_document_attachments_policy ON document_attachments (policy_id) WHERE policy_id IS NOT NULL;

CREATE TRIGGER document_attachments_uid_fixed BEFORE UPDATE OF uid ON document_attachments
WHEN NEW.uid IS NOT OLD.uid
BEGIN SELECT RAISE(ABORT, 'a record identifier never changes'); END;

CREATE TRIGGER document_attachments_marks_backup_due_after_insert AFTER INSERT ON document_attachments
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER document_attachments_marks_backup_due_after_update AFTER UPDATE ON document_attachments
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

CREATE TRIGGER document_attachments_marks_backup_due_after_delete AFTER DELETE ON document_attachments
BEGIN UPDATE app_state SET changes_waiting = 1 WHERE changes_waiting = 0; END;

-- 0002_fts5's document-name triggers, word for word (007 research.md §19).
CREATE TRIGGER document_names_fts_after_insert AFTER INSERT ON document_attachments
BEGIN
    INSERT INTO document_names_fts (rowid, original_filename)
    VALUES (new.id, new.original_filename);
END;

CREATE TRIGGER document_names_fts_after_delete AFTER DELETE ON document_attachments
BEGIN
    INSERT INTO document_names_fts (document_names_fts, rowid, original_filename)
    VALUES ('delete', old.id, old.original_filename);
END;

CREATE TRIGGER document_names_fts_after_update AFTER UPDATE OF original_filename ON document_attachments
BEGIN
    INSERT INTO document_names_fts (document_names_fts, rowid, original_filename)
    VALUES ('delete', old.id, old.original_filename);
    INSERT INTO document_names_fts (rowid, original_filename)
    VALUES (new.id, new.original_filename);
END;
