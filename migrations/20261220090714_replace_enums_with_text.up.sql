ALTER TABLE users
    ALTER COLUMN role DROP DEFAULT;

ALTER TABLE users
    ALTER COLUMN role TYPE TEXT USING role::text;

ALTER TABLE users
    ALTER COLUMN role SET DEFAULT 'ob',
    ADD CONSTRAINT chk_users_role
        CHECK (role IN ('ob', 'custodian', 'hrd', 'finance', 'admin'));

ALTER TABLE cash_allocations
    DROP CONSTRAINT IF EXISTS cash_allocations_requested_amount_check,
    ALTER COLUMN flow_type DROP DEFAULT,
    ALTER COLUMN status DROP DEFAULT;

ALTER TABLE cash_allocations
    ALTER COLUMN period_type TYPE TEXT USING period_type::text,
    ALTER COLUMN flow_type TYPE TEXT USING flow_type::text,
    ALTER COLUMN status TYPE TEXT USING status::text;

ALTER TABLE cash_allocations
    ALTER COLUMN flow_type SET DEFAULT 'advance_request',
    ALTER COLUMN status SET DEFAULT 'pending',
    ADD CONSTRAINT chk_cash_allocations_period_type
        CHECK (period_type IN ('daily', 'weekly', 'monthly')),
    ADD CONSTRAINT chk_cash_allocations_flow_type
        CHECK (flow_type IN ('direct_topup', 'advance_request', 'reimbursement')),
    ADD CONSTRAINT chk_cash_allocations_status
        CHECK (status IN ('pending', 'needs_revision', 'approved', 'rejected', 'disbursed')),
    ADD CONSTRAINT cash_allocations_requested_amount_check
        CHECK (
            (flow_type = 'reimbursement' AND requested_amount >= 0)
            OR (flow_type <> 'reimbursement' AND requested_amount > 0)
        );

ALTER TABLE approvals
    DROP CONSTRAINT IF EXISTS approvals_decision_check;

ALTER TABLE approvals
    ALTER COLUMN decision TYPE TEXT USING decision::text;

ALTER TABLE approvals
    ADD CONSTRAINT approvals_decision_check
        CHECK (decision IN ('approved', 'rejected', 'needs_revision'));

ALTER TABLE transactions
    ALTER COLUMN status DROP DEFAULT;

ALTER TABLE transactions
    ALTER COLUMN tx_type TYPE TEXT USING tx_type::text,
    ALTER COLUMN status TYPE TEXT USING status::text;

ALTER TABLE transactions
    ALTER COLUMN status SET DEFAULT 'pending',
    ADD CONSTRAINT chk_transactions_tx_type
        CHECK (tx_type IN ('in', 'out')),
    ADD CONSTRAINT chk_transactions_status
        CHECK (status IN ('pending', 'approved', 'rejected'));

ALTER TABLE receipts
    DROP CONSTRAINT IF EXISTS chk_receipts_kind_owner,
    ALTER COLUMN kind DROP DEFAULT;

ALTER TABLE receipts
    ALTER COLUMN kind TYPE TEXT USING kind::text;

ALTER TABLE receipts
    ALTER COLUMN kind SET DEFAULT 'purchase_receipt',
    ADD CONSTRAINT chk_receipts_kind
        CHECK (kind IN ('purchase_receipt', 'transfer_proof', 'damage_photo')),
    ADD CONSTRAINT chk_receipts_kind_owner
        CHECK (
            (transaction_id IS NOT NULL AND kind = 'purchase_receipt')
            OR (allocation_id IS NOT NULL AND kind IN ('transfer_proof', 'damage_photo'))
        );

DROP TYPE IF EXISTS user_role;
DROP TYPE IF EXISTS allocation_period_type;
DROP TYPE IF EXISTS allocation_flow_type;
DROP TYPE IF EXISTS approval_status;
DROP TYPE IF EXISTS transaction_type;
DROP TYPE IF EXISTS transaction_status;
DROP TYPE IF EXISTS receipt_attachment_kind;