-- 007 FR-015: a document's name is stored after its bytes, so a one- or
-- two-character search on the collection or Accessories page, which asks each
-- record's documents for a name with LIKE, read every document whole to
-- reach the names (about 1 s per GiB of documents). With the name in the
-- index the search reads none, as 0005 did for the policies' index.
-- 0001 and 0004 made these two indexes on the owner alone; the foreign key's
-- cascade and every lookup of a record's documents still use them.
DROP INDEX idx_document_attachments_firearm;
CREATE INDEX idx_document_attachments_firearm ON document_attachments (firearm_id, original_filename);
DROP INDEX idx_document_attachments_accessory;
CREATE INDEX idx_document_attachments_accessory ON document_attachments (accessory_id, original_filename) WHERE accessory_id IS NOT NULL;
