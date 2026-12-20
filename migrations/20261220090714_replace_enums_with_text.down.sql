CREATE TYPE user_role AS ENUM ('ob', 'custodian', 'hrd', 'finance', 'admin');
CREATE TYPE allocation_period_type AS ENUM ('daily', 'weekly', 'monthly');
CREATE TYPE allocation_flow_type AS ENUM ('direct_topup', 'advance_request', 'reimbursement');
CREATE TYPE approval_status AS ENUM ('pending', 'needs_revision', 'approved', 'rejected', 'disbursed');
CREATE TYPE transaction_type AS ENUM ('in', 'out');
CREATE TYPE transaction_status AS ENUM ('pending', 'approved', 'rejected');
CREATE TYPE receipt_attachment_kind AS ENUM ('purchase_receipt', 'transfer_proof', 'damage_photo');

ALTER TABLE receipts
    DROP CONSTRAINT IF EXISTS chk_receipts_kind_owner,
    DROP CONSTRAINT IF EXISTS chk_receipts_kind,
    ALTER COLUMN kind DROP DEFAULT;

ALTER TABLE receipts
    ALTER COLUMN kind TYPE receipt_attachment_kind USING kind::receipt_attachment_kind;

ALTER TABLE receipts
    ALTER COLUMN kind SET DEFAULT 'purchase_receipt',
    ADD CONSTRAINT chk_receipts_kind_owner
        CHECK (
            (transaction_id IS NOT NULL AND kind = 'purchase_receipt')
            OR (allocation_id IS NOT NULL AND kind IN ('transfer_proof', 'damage_photo'))
        );

ALTER TABLE transactions
    DROP CONSTRAINT IF EXISTS chk_transactions_status,
    DROP CONSTRAINT IF EXISTS chk_transactions_tx_type,
    ALTER COLUMN status DROP DEFAULT;

ALTER TABLE transactions
    ALTER COLUMN tx_type TYPE transaction_type USING tx_type::transaction_type,
    ALTER COLUMN status TYPE transaction_status USING status::transaction_status;

ALTER TABLE transactions
    ALTER COLUMN status SET DEFAULT 'pending';

ALTER TABLE approvals
    DROP CONSTRAINT IF EXISTS approvals_decision_check;

ALTER TABLE approvals
    ALTER COLUMN decision TYPE approval_status USING decision::approval_status;

ALTER TABLE approvals
    ADD CONSTRAINT approvals_decision_check
        CHECK (decision IN ('approved', 'rejected', 'needs_revision'));

ALTER TABLE cash_allocations
    DROP CONSTRAINT IF EXISTS cash_allocations_requested_amount_check,
    DROP CONSTRAINT IF EXISTS chk_cash_allocations_status,
    DROP CONSTRAINT IF EXISTS chk_cash_allocations_flow_type,
    DROP CONSTRAINT IF EXISTS chk_cash_allocations_period_type,
    ALTER COLUMN flow_type DROP DEFAULT,
    ALTER COLUMN status DROP DEFAULT;

ALTER TABLE cash_allocations
    ALTER COLUMN period_type TYPE allocation_period_type USING period_type::allocation_period_type,
    ALTER COLUMN flow_type TYPE allocation_flow_type USING flow_type::allocation_flow_type,
    ALTER COLUMN status TYPE approval_status USING status::approval_status;

ALTER TABLE cash_allocations
    ALTER COLUMN flow_type SET DEFAULT 'advance_request',
    ALTER COLUMN status SET DEFAULT 'pending',
    ADD CONSTRAINT cash_allocations_requested_amount_check
        CHECK (
            (flow_type = 'reimbursement' AND requested_amount >= 0)
            OR (flow_type <> 'reimbursement' AND requested_amount > 0)
        );

ALTER TABLE users
    DROP CONSTRAINT IF EXISTS chk_users_role,
    ALTER COLUMN role DROP DEFAULT;

ALTER TABLE users
    ALTER COLUMN role TYPE user_role USING role::user_role;

ALTER TABLE users
    ALTER COLUMN role SET DEFAULT 'ob';