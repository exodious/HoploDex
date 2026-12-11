-- Issue #417: a delete returns only the pages it freed, which can leave old
-- copies of deleted text in unused space inside other pages. So each delete of
-- something a user entered records that the file is due to be rebuilt, in the
-- delete's own transaction, and the next close or lock rebuilds it.
ALTER TABLE app_state ADD COLUMN rebuild_due INTEGER NOT NULL DEFAULT 0 CHECK (rebuild_due IN (0, 1));

CREATE TRIGGER firearms_marks_rebuild_due AFTER DELETE ON firearms
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;

CREATE TRIGGER accessories_marks_rebuild_due AFTER DELETE ON accessories
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;

CREATE TRIGGER photos_marks_rebuild_due AFTER DELETE ON photos
BEGIN
    UPDATE app_state SET rebuild_due = 1;
END;

CREATE TRIGGER document_attachments_marks_rebuild_due AFTER DELETE ON document_attachments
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
