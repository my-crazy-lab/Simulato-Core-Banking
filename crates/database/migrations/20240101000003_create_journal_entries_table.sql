-- Create journal entries table (immutable)
CREATE TABLE journal_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transaction_id UUID NOT NULL REFERENCES transactions(id),
    account_id UUID NOT NULL REFERENCES accounts(id),
    entry_type VARCHAR(10) NOT NULL CHECK (entry_type IN ('Debit', 'Credit')),
    amount DECIMAL(20, 8) NOT NULL CHECK (amount > 0),
    currency CHAR(3) NOT NULL,
    description TEXT,
    sequence INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(transaction_id, sequence)
);

-- Indexes for common queries
CREATE INDEX idx_journal_entries_account ON journal_entries(account_id);
CREATE INDEX idx_journal_entries_transaction ON journal_entries(transaction_id);
CREATE INDEX idx_journal_entries_created ON journal_entries(created_at);

-- Trigger for double-entry validation
CREATE OR REPLACE FUNCTION validate_transaction_balance()
RETURNS TRIGGER AS $$
DECLARE
    debit_sum DECIMAL(20, 8);
    credit_sum DECIMAL(20, 8);
    tx_status VARCHAR(20);
BEGIN
    -- Only validate when transaction is being committed
    SELECT status INTO tx_status FROM transactions WHERE id = NEW.transaction_id;
    
    IF tx_status = 'Committed' THEN
        SELECT 
            COALESCE(SUM(CASE WHEN entry_type = 'Debit' THEN amount ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN entry_type = 'Credit' THEN amount ELSE 0 END), 0)
        INTO debit_sum, credit_sum
        FROM journal_entries
        WHERE transaction_id = NEW.transaction_id;
        
        IF debit_sum != credit_sum THEN
            RAISE EXCEPTION 'Transaction unbalanced: debits=%, credits=%', debit_sum, credit_sum;
        END IF;
    END IF;
    
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journal_entry_balance_check
    AFTER INSERT ON journal_entries
    FOR EACH ROW
    EXECUTE FUNCTION validate_transaction_balance();
