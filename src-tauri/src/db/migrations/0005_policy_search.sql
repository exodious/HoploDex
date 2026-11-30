-- 024 FR-002, FR-003 (024 data-model.md, research.md §1): a trigram index
-- over an insurance policy's seven text fields, built as accessories_fts is,
-- so the Insurance page matches as the other two searches do. Dates and the
-- blanket limit are not indexed.
CREATE VIRTUAL TABLE insurance_policies_fts USING fts5(
    name,
    policy_number,
    insurance_company,
    company_contact,
    agent_name,
    agent_contact,
    notes,
    content = 'insurance_policies',
    content_rowid = 'id',
    tokenize = 'trigram remove_diacritics 1'
);

CREATE TRIGGER insurance_policies_fts_after_insert AFTER INSERT ON insurance_policies
BEGIN
    INSERT INTO insurance_policies_fts (
        rowid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact, notes
    )
    VALUES (
        new.id, new.name, new.policy_number, new.insurance_company, new.company_contact,
        new.agent_name, new.agent_contact, new.notes
    );
END;

CREATE TRIGGER insurance_policies_fts_after_delete AFTER DELETE ON insurance_policies
BEGIN
    INSERT INTO insurance_policies_fts (
        insurance_policies_fts, rowid, name, policy_number, insurance_company, company_contact,
        agent_name, agent_contact, notes
    )
    VALUES (
        'delete', old.id, old.name, old.policy_number, old.insurance_company, old.company_contact,
        old.agent_name, old.agent_contact, old.notes
    );
END;

CREATE TRIGGER insurance_policies_fts_after_update AFTER UPDATE ON insurance_policies
BEGIN
    INSERT INTO insurance_policies_fts (
        insurance_policies_fts, rowid, name, policy_number, insurance_company, company_contact,
        agent_name, agent_contact, notes
    )
    VALUES (
        'delete', old.id, old.name, old.policy_number, old.insurance_company, old.company_contact,
        old.agent_name, old.agent_contact, old.notes
    );
    INSERT INTO insurance_policies_fts (
        rowid, name, policy_number, insurance_company, company_contact, agent_name, agent_contact, notes
    )
    VALUES (
        new.id, new.name, new.policy_number, new.insurance_company, new.company_contact,
        new.agent_name, new.agent_contact, new.notes
    );
END;

-- 024 FR-011: index the policies already recorded.
INSERT INTO insurance_policies_fts (insurance_policies_fts) VALUES ('rebuild');

-- 024 FR-010 (024 research.md §6): a document's name is stored after its
-- bytes, so a short search reading names from the table would read every
-- policy document whole. With the name in the policy index, it reads none.
DROP INDEX idx_document_attachments_policy;
CREATE INDEX idx_document_attachments_policy ON document_attachments (policy_id, original_filename) WHERE policy_id IS NOT NULL;
