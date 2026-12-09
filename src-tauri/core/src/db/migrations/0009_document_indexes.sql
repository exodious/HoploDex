-- 007 FR-015, 001 FR-010: a document's name, type and date are stored after
-- its file, so anything that asked for them read the file whole first: a
-- one- or two-character search on the collection or Accessories page (LIKE on
-- the name), and a record's document list and the restore comparison (about
-- 1 to 2 ms per MiB, over 1 s for a record near its limit of 1,024 MiB). The three owner
-- indexes now hold the name, type and date after the owner, so each reads the
-- index alone. 0001 and 0004 made them on the owner, and 0005 added the name
-- to the policies'; the foreign keys' cascades and every lookup by owner
-- still use them.
DROP INDEX idx_document_attachments_firearm;
CREATE INDEX idx_document_attachments_firearm ON document_attachments (firearm_id, original_filename, mime_type, created_at);
DROP INDEX idx_document_attachments_accessory;
CREATE INDEX idx_document_attachments_accessory ON document_attachments (accessory_id, original_filename, mime_type, created_at) WHERE accessory_id IS NOT NULL;
DROP INDEX idx_document_attachments_policy;
CREATE INDEX idx_document_attachments_policy ON document_attachments (policy_id, original_filename, mime_type, created_at) WHERE policy_id IS NOT NULL;
