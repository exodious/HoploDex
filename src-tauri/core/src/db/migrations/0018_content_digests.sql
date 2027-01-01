-- 042 SC-007: the SHA-256 of each photo's and document's content, so that the
-- match check of linked copies doesn't reread them. A table of its own: a
-- column after the bytes would be read through them. Each copy fills it from
-- its own bytes; no SQL here can make a hash, so it starts empty.
CREATE TABLE content_digest (
    uid TEXT PRIMARY KEY,
    sha256 BLOB NOT NULL CHECK (length(sha256) = 32)
) WITHOUT ROWID;

-- A hash never outlives the bytes it was made from.
CREATE TRIGGER content_digest_photo_deleted AFTER DELETE ON photos BEGIN
    DELETE FROM content_digest WHERE uid = OLD.uid;
END;
CREATE TRIGGER content_digest_photo_changed AFTER UPDATE OF uid, original_bytes ON photos BEGIN
    DELETE FROM content_digest WHERE uid = OLD.uid;
END;
CREATE TRIGGER content_digest_document_deleted AFTER DELETE ON document_attachments BEGIN
    DELETE FROM content_digest WHERE uid = OLD.uid;
END;
CREATE TRIGGER content_digest_document_changed
AFTER UPDATE OF uid, file_bytes ON document_attachments BEGIN
    DELETE FROM content_digest WHERE uid = OLD.uid;
END;
