ALTER TABLE cash_allocations
    ADD COLUMN flow_type allocation_flow_type NOT NULL DEFAULT 'advance_request',
    ADD COLUMN assigned_to UUID REFERENCES users(id),
    ADD COLUMN custodian_id UUID REFERENCES users(id),
    ADD COLUMN requires_hrd_approval BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN hrd_acknowledged_by UUID REFERENCES users(id),
    ADD COLUMN hrd_acknowledged_at TIMESTAMPTZ,
    ADD COLUMN cash_handed_over_by UUID REFERENCES users(id),
    ADD COLUMN cash_handed_over_at TIMESTAMPTZ;

UPDATE cash_allocations
SET assigned_to = requested_by
WHERE assigned_to IS NULL;

ALTER TABLE cash_allocations
    ALTER COLUMN assigned_to SET NOT NULL;

ALTER TABLE cash_allocations
    DROP CONSTRAINT IF EXISTS cash_allocations_requested_amount_check;

ALTER TABLE cash_allocations
    ADD CONSTRAINT cash_allocations_requested_amount_check
    CHECK (
        (flow_type = 'reimbursement' AND requested_amount >= 0)
        OR (flow_type <> 'reimbursement' AND requested_amount > 0)
    );

CREATE INDEX idx_cash_allocations_assigned_to ON cash_allocations(assigned_to);
CREATE INDEX idx_cash_allocations_custodian_id ON cash_allocations(custodian_id);
CREATE INDEX idx_cash_allocations_flow_type ON cash_allocations(flow_type);
CREATE INDEX idx_cash_allocations_status ON cash_allocations(status);

CREATE TABLE allocation_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_id UUID NOT NULL REFERENCES cash_allocations(id) ON DELETE CASCADE,
    item_name VARCHAR(120) NOT NULL,
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    estimated_amount NUMERIC(15, 2) NOT NULL CHECK (estimated_amount > 0),
    usage_purpose TEXT NOT NULL,
    is_replacement BOOLEAN NOT NULL DEFAULT FALSE,
    damage_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_allocation_items_damage_reason
        CHECK (NOT is_replacement OR (damage_reason IS NOT NULL AND length(btrim(damage_reason)) > 0))
);

CREATE INDEX idx_allocation_items_allocation_id ON allocation_items(allocation_id);

ALTER TABLE approvals
    DROP CONSTRAINT IF EXISTS approvals_decision_check;

ALTER TABLE approvals
    ADD CONSTRAINT approvals_decision_check
    CHECK (decision IN ('approved', 'rejected', 'needs_revision'));

ALTER TABLE receipts
    ALTER COLUMN transaction_id DROP NOT NULL,
    ADD COLUMN allocation_id UUID REFERENCES cash_allocations(id) ON DELETE CASCADE,
    ADD COLUMN kind receipt_attachment_kind NOT NULL DEFAULT 'purchase_receipt';

ALTER TABLE receipts
    ADD CONSTRAINT chk_receipts_owner
        CHECK ((transaction_id IS NOT NULL) <> (allocation_id IS NOT NULL)),
    ADD CONSTRAINT chk_receipts_kind_owner
        CHECK (
            (transaction_id IS NOT NULL AND kind = 'purchase_receipt')
            OR (allocation_id IS NOT NULL AND kind IN ('transfer_proof', 'damage_photo'))
        );

CREATE INDEX idx_receipts_allocation_id ON receipts(allocation_id);