ALTER TYPE user_role ADD VALUE IF NOT EXISTS 'custodian';
ALTER TYPE approval_status ADD VALUE IF NOT EXISTS 'needs_revision';

CREATE TYPE allocation_flow_type AS ENUM (
    'direct_topup',
    'advance_request',
    'reimbursement'
);

CREATE TYPE receipt_attachment_kind AS ENUM (
    'purchase_receipt',
    'transfer_proof',
    'damage_photo'
);