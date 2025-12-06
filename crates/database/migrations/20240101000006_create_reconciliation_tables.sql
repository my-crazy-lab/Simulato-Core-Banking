-- Create reconciliation batches table
CREATE TABLE reconciliation_batches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_type VARCHAR(30) NOT NULL CHECK (batch_type IN ('TrialBalance', 'SubledgerToGL', 'InterCompany', 'External')),
    status VARCHAR(30) NOT NULL CHECK (status IN ('Running', 'Completed', 'CompletedWithDiscrepancies', 'Failed')),
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    total_records BIGINT NOT NULL DEFAULT 0,
    matched_records BIGINT NOT NULL DEFAULT 0,
    discrepancy_count BIGINT NOT NULL DEFAULT 0,
    match_rate DOUBLE PRECISION,
    metadata JSONB
);

-- Indexes for reconciliation batches
CREATE INDEX idx_reconciliation_batches_type ON reconciliation_batches(batch_type);
CREATE INDEX idx_reconciliation_batches_status ON reconciliation_batches(status);
CREATE INDEX idx_reconciliation_batches_started ON reconciliation_batches(started_at);

-- Create discrepancies table
CREATE TABLE discrepancies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_id UUID NOT NULL REFERENCES reconciliation_batches(id),
    discrepancy_type VARCHAR(30) NOT NULL CHECK (discrepancy_type IN ('BalanceMismatch', 'MissingTransaction', 'DuplicateTransaction', 'TimingDifference')),
    severity VARCHAR(20) NOT NULL CHECK (severity IN ('Low', 'Medium', 'High', 'Critical')),
    amount_difference DECIMAL(20, 8),
    affected_accounts UUID[] NOT NULL,
    description TEXT NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'Open' CHECK (status IN ('Open', 'UnderReview', 'Resolved', 'Escalated')),
    resolved_at TIMESTAMPTZ,
    resolved_by VARCHAR(255),
    resolution_notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Indexes for discrepancies
CREATE INDEX idx_discrepancies_batch ON discrepancies(batch_id);
CREATE INDEX idx_discrepancies_status ON discrepancies(status);
CREATE INDEX idx_discrepancies_severity ON discrepancies(severity);
CREATE INDEX idx_discrepancies_type ON discrepancies(discrepancy_type);
CREATE INDEX idx_discrepancies_created ON discrepancies(created_at);
