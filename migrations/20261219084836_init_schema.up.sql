CREATE EXTENSION IF NOT EXISTS "pgcrypto";

CREATE TYPE user_role AS ENUM ('ob', 'hrd', 'finance', 'admin');
CREATE TYPE allocation_period_type AS ENUM ('daily', 'weekly', 'monthly');
CREATE TYPE approval_status AS ENUM ('pending', 'approved', 'rejected', 'disbursed');
CREATE TYPE transaction_type AS ENUM ('in', 'out');
CREATE TYPE transaction_status AS ENUM ('pending', 'approved', 'rejected');

CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    full_name VARCHAR(120) NOT NULL,
    email VARCHAR(160) NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role user_role NOT NULL DEFAULT 'ob',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE cash_allocations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    requested_by UUID NOT NULL REFERENCES users(id), -- OB yang mengajukan / menerima
    period_type allocation_period_type NOT NULL,
    period_label VARCHAR(64) NOT NULL,
    requested_amount NUMERIC(15, 2) NOT NULL CHECK (requested_amount > 0),
    approved_amount NUMERIC(15, 2) CHECK (approved_amount >= 0),
    purpose TEXT,
    status approval_status NOT NULL DEFAULT 'pending',
    disbursed_by UUID REFERENCES users(id),          -- Finance yang mencairkan
    disbursed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE approvals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_id UUID NOT NULL REFERENCES cash_allocations(id) ON DELETE CASCADE,
    approver_id UUID NOT NULL REFERENCES users(id),  -- HRD / Admin
    decision approval_status NOT NULL CHECK (decision IN ('approved', 'rejected')),
    note TEXT,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    allocation_id UUID NOT NULL REFERENCES cash_allocations(id),
    client_tx_id UUID NOT NULL UNIQUE,               -- kunci idempotency untuk sync offline
    tx_type transaction_type NOT NULL,
    category VARCHAR(80) NOT NULL,                   -- misal: galon, listrik, gas, kebersihan
    amount NUMERIC(15, 2) NOT NULL CHECK (amount > 0),
    description TEXT,
    tx_date DATE NOT NULL,
    status transaction_status NOT NULL DEFAULT 'pending',
    created_by UUID NOT NULL REFERENCES users(id),   -- OB
    verified_by UUID REFERENCES users(id),           -- Finance / Admin
    verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_transactions_allocation_id ON transactions(allocation_id);
CREATE INDEX idx_transactions_created_by ON transactions(created_by);
CREATE INDEX idx_transactions_status ON transactions(status);

CREATE TABLE receipts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transaction_id UUID NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    object_key VARCHAR(255) NOT NULL UNIQUE,       -- UUID + ext, aman dari path traversal
    mime_type VARCHAR(64) NOT NULL,
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    sha256_hash CHAR(64) NOT NULL,                   -- deteksi duplikat nota
    uploaded_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_receipts_transaction_id ON receipts(transaction_id);
CREATE INDEX idx_receipts_sha256_hash ON receipts(sha256_hash);

CREATE TABLE audit_logs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_id UUID REFERENCES users(id),
    action VARCHAR(80) NOT NULL,
    entity_type VARCHAR(64) NOT NULL,
    entity_id UUID,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_audit_logs_entity ON audit_logs(entity_type, entity_id);