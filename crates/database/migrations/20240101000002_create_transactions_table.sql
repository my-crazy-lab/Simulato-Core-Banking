-- Create transactions table (immutable)
CREATE TABLE transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    idempotency_key VARCHAR(255) UNIQUE NOT NULL,
    correlation_id UUID NOT NULL,
    causation_id UUID,
    status VARCHAR(20) NOT NULL CHECK (status IN ('Pending', 'Committed', 'Failed', 'Reversed')),
    reference VARCHAR(255),
    source_system VARCHAR(100) NOT NULL,
    actor_id VARCHAR(255) NOT NULL,
    tags TEXT[] DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    committed_at TIMESTAMPTZ
);

-- Indexes for common queries
CREATE INDEX idx_transactions_idempotency ON transactions(idempotency_key);
CREATE INDEX idx_transactions_correlation ON transactions(correlation_id);
CREATE INDEX idx_transactions_status ON transactions(status);
CREATE INDEX idx_transactions_created ON transactions(created_at);
CREATE INDEX idx_transactions_actor ON transactions(actor_id);
