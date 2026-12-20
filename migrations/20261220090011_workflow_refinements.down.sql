DROP INDEX IF EXISTS idx_receipts_allocation_id;

ALTER TABLE receipts
    DROP CONSTRAINT IF EXISTS chk_receipts_kind_owner,
    DROP CONSTRAINT IF EXISTS chk_receipts_owner,
    DROP COLUMN IF EXISTS kind,
    DROP COLUMN IF EXISTS allocation_id;

DELETE FROM receipts WHERE transaction_id IS NULL;
ALTER TABLE receipts ALTER COLUMN transaction_id SET NOT NULL;

ALTER TABLE approvals DROP CONSTRAINT IF EXISTS approvals_decision_check;
DELETE FROM approvals WHERE decision = 'needs_revision';
ALTER TABLE approvals
    ADD CONSTRAINT approvals_decision_check
    CHECK (decision IN ('approved', 'rejected'));

DROP TABLE IF EXISTS allocation_items;

DROP INDEX IF EXISTS idx_cash_allocations_status;
DROP INDEX IF EXISTS idx_cash_allocations_flow_type;
DROP INDEX IF EXISTS idx_cash_allocations_custodian_id;
DROP INDEX IF EXISTS idx_cash_allocations_assigned_to;

ALTER TABLE cash_allocations
    DROP CONSTRAINT IF EXISTS cash_allocations_requested_amount_check;

ALTER TABLE cash_allocations
    ADD CONSTRAINT cash_allocations_requested_amount_check
    CHECK (requested_amount > 0);

ALTER TABLE cash_allocations
    DROP COLUMN IF EXISTS cash_handed_over_at,
    DROP COLUMN IF EXISTS cash_handed_over_by,
    DROP COLUMN IF EXISTS hrd_acknowledged_at,
    DROP COLUMN IF EXISTS hrd_acknowledged_by,
    DROP COLUMN IF EXISTS requires_hrd_approval,
    DROP COLUMN IF EXISTS custodian_id,
    DROP COLUMN IF EXISTS assigned_to,
    DROP COLUMN IF EXISTS flow_type;