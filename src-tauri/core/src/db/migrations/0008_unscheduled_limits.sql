-- 026 FR-001, FR-002, FR-017 (026 data-model.md): a policy's limit per
-- firearm or accessory, whether a firearm and its mounted accessories share
-- it, and whether unattached accessories are covered. All three go with
-- unscheduled coverage (`blanket_coverage_limit`) and are NULL without it.
-- The limit and the share choice stay NULL on a policy made before this step:
-- the user was never asked, which is not the same as any amount.
ALTER TABLE insurance_policies ADD COLUMN limit_per_record INTEGER
    CHECK (limit_per_record IS NULL OR limit_per_record >= 0);
ALTER TABLE insurance_policies ADD COLUMN mounted_accessories_share_limit INTEGER
    CHECK (mounted_accessories_share_limit IS NULL OR mounted_accessories_share_limit IN (0, 1));
ALTER TABLE insurance_policies ADD COLUMN covers_unattached_accessories INTEGER
    CHECK (covers_unattached_accessories IS NULL OR covers_unattached_accessories IN (0, 1));

-- 026 FR-017: unattached accessories are not covered until the user says so.
UPDATE insurance_policies SET covers_unattached_accessories = 0
    WHERE blanket_coverage_limit IS NOT NULL;
