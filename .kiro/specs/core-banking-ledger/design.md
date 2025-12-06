# Design Document: Core Banking Ledger System

## Overview

This document describes the technical design for a production-grade Core Banking Ledger system implemented entirely in Rust. The system provides double-entry accounting with ACID transaction semantics, cryptographically secured audit trails, real-time reconciliation, and comprehensive failure recovery mechanisms.

The architecture follows a microservices pattern with clear separation of concerns:
- **Ledger Service**: Core transaction processing and double-entry validation
- **Account Service**: Account lifecycle management and chart of accounts
- **Audit Service**: Immutable audit trail with Merkle tree integrity
- **Reconciliation Service**: Real-time and batch reconciliation engine
- **Lock Service**: Distributed locking and concurrency control

All services communicate via gRPC (Tonic) for internal operations and expose REST APIs (Axum) for external consumers.

## Architecture

### High-Level Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                        External Layer                            │
│  ┌─────────────────────┐    ┌─────────────────────┐             │
│  │   API Gateway       │    │   gRPC Gateway      │             │
│  │   (Axum + Tower)    │    │   (Tonic)           │             │
│  └─────────────────────┘    └─────────────────────┘             │
└─────────────────────────────────────────────────────────────────┘
                              │
┌─────────────────────────────────────────────────────────────────┐
│                        Service Layer                             │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌────────┐│
│  │ Ledger   │ │ Account  │ │ Audit    │ │ Recon    │ │ Lock   ││
│  │ Service  │ │ Service  │ │ Service  │ │ Service  │ │ Service││
│  └──────────┘ └──────────┘ └──────────┘ └──────────┘ └────────┘│
└─────────────────────────────────────────────────────────────────┘
                              │
┌─────────────────────────────────────────────────────────────────┐
│                        Data Layer                                │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐          │
│  │ PostgreSQL   │  │ Redis        │  │ Kafka        │          │
│  │ (Primary +   │  │ (Locking +   │  │ (Event       │          │
│  │  Replica)    │  │  Cache)      │  │  Stream)     │          │
│  └──────────────┘  └──────────────┘  └──────────────┘          │
└─────────────────────────────────────────────────────────────────┘
```

### Transaction Processing Flow

```
Client Request
      │
      ▼
┌─────────────┐
│ API Gateway │ ─── Validate JWT, Rate Limit
└─────────────┘
      │
      ▼
┌─────────────┐
│   Ledger    │ ─── Check Idempotency Key (Redis)
│   Service   │
└─────────────┘
      │
      ▼
┌─────────────┐
│    Lock     │ ─── Acquire Account Locks
│   Service   │
└─────────────┘
      │
      ▼
┌─────────────┐
│   Account   │ ─── Validate Accounts, Check Limits
│   Service   │
└─────────────┘
      │
      ▼
┌─────────────┐
│ PostgreSQL  │ ─── BEGIN TX, INSERT, UPDATE, COMMIT
└─────────────┘
      │
      ▼
┌─────────────┐
│   Audit     │ ─── Create Audit Entry, Compute Hash
│   Service   │
└─────────────┘
      │
      ▼
┌─────────────┐
│   Kafka     │ ─── Publish Transaction Event
└─────────────┘
```

## Components and Interfaces

### 1. Ledger Service

Core transaction processing with double-entry validation.


```rust
// Domain: Transaction
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Transaction {
    pub id: Uuid,
    pub idempotency_key: String,
    pub correlation_id: Uuid,
    pub causation_id: Option<Uuid>,
    pub entries: Vec<JournalEntry>,
    pub metadata: TransactionMetadata,
    pub status: TransactionStatus,
    pub created_at: DateTime<Utc>,
    pub committed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JournalEntry {
    pub id: Uuid,
    pub account_id: Uuid,
    pub entry_type: EntryType,
    pub amount: Decimal,
    pub currency: Currency,
    pub description: Option<String>,
    pub sequence: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum EntryType {
    Debit,
    Credit,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TransactionStatus {
    Pending,
    Committed,
    Failed,
    Reversed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransactionMetadata {
    pub reference: Option<String>,
    pub tags: Vec<String>,
    pub source_system: String,
    pub actor_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Currency(pub [u8; 3]); // ISO 4217 code

impl Transaction {
    /// Validates that total debits equal total credits
    pub fn validate_balance(&self) -> Result<(), ValidationError> {
        let (debit_total, credit_total) = self.entries.iter().fold(
            (Decimal::ZERO, Decimal::ZERO),
            |(d, c), entry| match entry.entry_type {
                EntryType::Debit => (d + entry.amount, c),
                EntryType::Credit => (d, c + entry.amount),
            },
        );
        
        if debit_total != credit_total {
            return Err(ValidationError::UnbalancedTransaction {
                debit_total,
                credit_total,
                difference: debit_total - credit_total,
            });
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ValidationError {
    #[error("Unbalanced: debits={debit_total}, credits={credit_total}, diff={difference}")]
    UnbalancedTransaction {
        debit_total: Decimal,
        credit_total: Decimal,
        difference: Decimal,
    },
    #[error("Account {account_id} not found")]
    AccountNotFound { account_id: Uuid },
    #[error("Insufficient funds: account={account_id}, available={available}, required={required}")]
    InsufficientFunds {
        account_id: Uuid,
        available: Decimal,
        required: Decimal,
    },
}
```

### 2. Account Service

Account lifecycle management and balance tracking.

```rust
// Domain: Account
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: AccountType,
    pub currency: Currency,
    pub parent_id: Option<Uuid>,
    pub status: AccountStatus,
    pub balance: AccountBalance,
    pub limits: AccountLimits,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccountStatus {
    Active,
    Suspended,
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountBalance {
    pub current: Decimal,
    pub available: Decimal,
    pub pending: Decimal,
    pub hold: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountLimits {
    pub per_transaction: Option<Decimal>,
    pub daily: Option<Decimal>,
    pub weekly: Option<Decimal>,
    pub monthly: Option<Decimal>,
    pub allow_overdraft: bool,
    pub overdraft_limit: Option<Decimal>,
}

impl Account {
    pub fn can_debit(&self, amount: Decimal) -> Result<(), AccountError> {
        if self.status != AccountStatus::Active {
            return Err(AccountError::AccountNotActive { id: self.id });
        }
        
        if let Some(limit) = self.limits.per_transaction {
            if amount > limit {
                return Err(AccountError::LimitExceeded {
                    id: self.id,
                    limit,
                    attempted: amount,
                });
            }
        }
        
        let effective_limit = if self.limits.allow_overdraft {
            self.balance.available + self.limits.overdraft_limit.unwrap_or(Decimal::ZERO)
        } else {
            self.balance.available
        };
        
        if amount > effective_limit {
            return Err(AccountError::InsufficientFunds {
                id: self.id,
                available: effective_limit,
                required: amount,
            });
        }
        Ok(())
    }
}
```

### 3. Audit Service

Immutable audit trail with cryptographic integrity.

```rust
// Domain: Audit
use sha2::{Sha256, Digest};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: Uuid,
    pub sequence: u64,
    pub timestamp: DateTime<Utc>,
    pub action_type: AuditActionType,
    pub actor: AuditActor,
    pub resource: AuditResource,
    pub changes: Option<AuditChanges>,
    pub previous_hash: String,
    pub entry_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuditActionType {
    TransactionCreated,
    TransactionReversed,
    AccountCreated,
    AccountUpdated,
    BalanceUpdated,
    LockAcquired,
    LockReleased,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditActor {
    pub actor_type: ActorType,
    pub actor_id: String,
    pub ip_address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditChanges {
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
}

impl AuditEntry {
    pub fn compute_hash(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.sequence.to_le_bytes());
        hasher.update(self.timestamp.timestamp_nanos_opt().unwrap_or(0).to_le_bytes());
        hasher.update(serde_json::to_string(&self.action_type).unwrap_or_default());
        hasher.update(&self.previous_hash);
        format!("{:x}", hasher.finalize())
    }
    
    pub fn verify_hash(&self) -> bool {
        self.entry_hash == self.compute_hash()
    }
}

// Merkle Tree for audit verification
#[derive(Debug, Clone)]
pub struct MerkleTree {
    pub root: String,
    pub leaves: Vec<String>,
}

impl MerkleTree {
    pub fn build(entry_hashes: Vec<String>) -> Self {
        if entry_hashes.is_empty() {
            return Self { root: String::new(), leaves: vec![] };
        }
        
        let mut current_level = entry_hashes.clone();
        while current_level.len() > 1 {
            let mut next_level = Vec::new();
            for chunk in current_level.chunks(2) {
                let combined = if chunk.len() == 2 {
                    format!("{}{}", chunk[0], chunk[1])
                } else {
                    format!("{}{}", chunk[0], chunk[0])
                };
                let mut hasher = Sha256::new();
                hasher.update(combined.as_bytes());
                next_level.push(format!("{:x}", hasher.finalize()));
            }
            current_level = next_level;
        }
        
        Self {
            root: current_level.into_iter().next().unwrap_or_default(),
            leaves: entry_hashes,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MerkleProof {
    pub leaf_hash: String,
    pub proof: Vec<ProofElement>,
    pub root: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofElement {
    pub hash: String,
    pub position: Position,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Position { Left, Right }

impl MerkleProof {
    pub fn verify(&self) -> bool {
        let mut current = self.leaf_hash.clone();
        for elem in &self.proof {
            let combined = match elem.position {
                Position::Left => format!("{}{}", elem.hash, current),
                Position::Right => format!("{}{}", current, elem.hash),
            };
            let mut hasher = Sha256::new();
            hasher.update(combined.as_bytes());
            current = format!("{:x}", hasher.finalize());
        }
        current == self.root
    }
}
```

### 4. Lock Service

Distributed locking with Redis backend.

```rust
// Domain: Lock
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributedLock {
    pub resource_id: String,
    pub lock_token: Uuid,
    pub holder_id: String,
    pub acquired_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub lock_type: LockType,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LockType {
    Exclusive,
    Shared,
}

#[derive(Debug, thiserror::Error)]
pub enum LockError {
    #[error("Lock timeout for resource {resource_id}")]
    Timeout { resource_id: String },
    #[error("Invalid lock token for resource {resource_id}")]
    InvalidToken { resource_id: String },
    #[error("Deadlock detected: {resources:?}")]
    DeadlockDetected { resources: Vec<String> },
}
```

### 5. Reconciliation Service

Real-time and batch reconciliation engine.

```rust
// Domain: Reconciliation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationBatch {
    pub id: Uuid,
    pub batch_type: ReconciliationType,
    pub status: ReconciliationStatus,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub summary: ReconciliationSummary,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum ReconciliationType {
    TrialBalance,
    SubledgerToGL,
    InterCompany,
    External,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum ReconciliationStatus {
    Running,
    Completed,
    CompletedWithDiscrepancies,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationSummary {
    pub total_records: u64,
    pub matched: u64,
    pub discrepancies: u64,
    pub match_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Discrepancy {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub discrepancy_type: DiscrepancyType,
    pub severity: DiscrepancySeverity,
    pub amount_difference: Option<Decimal>,
    pub affected_accounts: Vec<Uuid>,
    pub description: String,
    pub status: DiscrepancyStatus,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum DiscrepancyType {
    BalanceMismatch,
    MissingTransaction,
    DuplicateTransaction,
    TimingDifference,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum DiscrepancySeverity { Low, Medium, High, Critical }

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum DiscrepancyStatus { Open, UnderReview, Resolved, Escalated }
```

## Data Models

### PostgreSQL Schema

```sql
-- Accounts table with optimistic locking
CREATE TABLE accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code VARCHAR(50) UNIQUE NOT NULL,
    name VARCHAR(255) NOT NULL,
    account_type VARCHAR(20) NOT NULL CHECK (account_type IN ('Asset', 'Liability', 'Equity', 'Revenue', 'Expense')),
    currency CHAR(3) NOT NULL,
    parent_id UUID REFERENCES accounts(id),
    status VARCHAR(20) NOT NULL DEFAULT 'Active' CHECK (status IN ('Active', 'Suspended', 'Closed')),
    current_balance DECIMAL(20, 8) NOT NULL DEFAULT 0,
    available_balance DECIMAL(20, 8) NOT NULL DEFAULT 0,
    pending_balance DECIMAL(20, 8) NOT NULL DEFAULT 0,
    hold_balance DECIMAL(20, 8) NOT NULL DEFAULT 0,
    per_transaction_limit DECIMAL(20, 8),
    daily_limit DECIMAL(20, 8),
    allow_overdraft BOOLEAN NOT NULL DEFAULT FALSE,
    overdraft_limit DECIMAL(20, 8),
    version BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_accounts_parent ON accounts(parent_id);
CREATE INDEX idx_accounts_type ON accounts(account_type);
CREATE INDEX idx_accounts_status ON accounts(status);

-- Transactions table (immutable)
CREATE TABLE transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    idempotency_key VARCHAR(255) UNIQUE NOT NULL,
    correlation_id UUID NOT NULL,
    causation_id UUID,
    status VARCHAR(20) NOT NULL CHECK (status IN ('Pending', 'Committed', 'Failed', 'Reversed')),
    reference VARCHAR(255),
    source_system VARCHAR(100) NOT NULL,
    actor_id VARCHAR(255) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    committed_at TIMESTAMPTZ
);

CREATE INDEX idx_transactions_correlation ON transactions(correlation_id);
CREATE INDEX idx_transactions_status ON transactions(status);
CREATE INDEX idx_transactions_created ON transactions(created_at);

-- Journal entries table (immutable)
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

CREATE INDEX idx_journal_entries_account ON journal_entries(account_id);
CREATE INDEX idx_journal_entries_transaction ON journal_entries(transaction_id);

-- Audit log table (append-only)
CREATE TABLE audit_log (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sequence BIGSERIAL UNIQUE,
    timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    action_type VARCHAR(50) NOT NULL,
    actor_type VARCHAR(20) NOT NULL,
    actor_id VARCHAR(255) NOT NULL,
    ip_address INET,
    resource_type VARCHAR(50) NOT NULL,
    resource_id VARCHAR(255) NOT NULL,
    changes JSONB,
    correlation_id UUID NOT NULL,
    previous_hash VARCHAR(64) NOT NULL,
    entry_hash VARCHAR(64) NOT NULL
);

CREATE INDEX idx_audit_log_timestamp ON audit_log(timestamp);
CREATE INDEX idx_audit_log_resource ON audit_log(resource_type, resource_id);
CREATE INDEX idx_audit_log_actor ON audit_log(actor_id);

-- Idempotency keys table
CREATE TABLE idempotency_keys (
    key VARCHAR(255) PRIMARY KEY,
    status VARCHAR(20) NOT NULL CHECK (status IN ('InProgress', 'Completed', 'Failed')),
    transaction_id UUID REFERENCES transactions(id),
    result_hash VARCHAR(64),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_idempotency_expires ON idempotency_keys(expires_at);

-- Reconciliation batches
CREATE TABLE reconciliation_batches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_type VARCHAR(30) NOT NULL,
    status VARCHAR(30) NOT NULL,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    total_records BIGINT NOT NULL DEFAULT 0,
    matched_records BIGINT NOT NULL DEFAULT 0,
    discrepancy_count BIGINT NOT NULL DEFAULT 0
);

-- Discrepancies
CREATE TABLE discrepancies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    batch_id UUID NOT NULL REFERENCES reconciliation_batches(id),
    discrepancy_type VARCHAR(30) NOT NULL,
    severity VARCHAR(20) NOT NULL,
    amount_difference DECIMAL(20, 8),
    affected_accounts UUID[] NOT NULL,
    description TEXT NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'Open',
    resolved_at TIMESTAMPTZ,
    resolved_by VARCHAR(255),
    resolution_notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_discrepancies_batch ON discrepancies(batch_id);
CREATE INDEX idx_discrepancies_status ON discrepancies(status);

-- Trigger for double-entry validation
CREATE OR REPLACE FUNCTION validate_transaction_balance()
RETURNS TRIGGER AS $$
DECLARE
    debit_sum DECIMAL(20, 8);
    credit_sum DECIMAL(20, 8);
BEGIN
    SELECT 
        COALESCE(SUM(CASE WHEN entry_type = 'Debit' THEN amount ELSE 0 END), 0),
        COALESCE(SUM(CASE WHEN entry_type = 'Credit' THEN amount ELSE 0 END), 0)
    INTO debit_sum, credit_sum
    FROM journal_entries
    WHERE transaction_id = NEW.transaction_id;
    
    IF debit_sum != credit_sum THEN
        RAISE EXCEPTION 'Transaction unbalanced: debits=%, credits=%', debit_sum, credit_sum;
    END IF;
    
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Trigger for optimistic locking
CREATE OR REPLACE FUNCTION check_account_version()
RETURNS TRIGGER AS $$
BEGIN
    IF OLD.version != NEW.version - 1 THEN
        RAISE EXCEPTION 'Optimistic lock failure: expected version %, got %', OLD.version, NEW.version - 1;
    END IF;
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER account_version_check
    BEFORE UPDATE ON accounts
    FOR EACH ROW
    EXECUTE FUNCTION check_account_version();
```


## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system-essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

Based on the acceptance criteria analysis, the following correctness properties must be verified through property-based testing:

### Property 1: Double-Entry Balance Invariant

*For any* transaction with journal entries, the transaction is valid if and only if the sum of all debit amounts equals the sum of all credit amounts with zero tolerance.

**Validates: Requirements 1.1, 1.2**

### Property 2: Atomic Balance Update Consistency

*For any* committed transaction affecting multiple accounts, the sum of all balance changes across affected accounts equals zero (money is neither created nor destroyed).

**Validates: Requirements 1.3**

### Property 3: Overdraft Protection

*For any* debit operation on a non-overdraft account, the operation is rejected if the debit amount exceeds the available balance.

**Validates: Requirements 1.7**

### Property 4: New Account Zero Balance

*For any* newly created account, the initial current balance, available balance, pending balance, and hold balance are all zero.

**Validates: Requirements 2.1**

### Property 5: Balance Component Invariant

*For any* account at any point in time, the relationship holds: current_balance >= available_balance, and available_balance = current_balance - hold_balance - pending_balance.

**Validates: Requirements 2.3, 2.12**

### Property 6: Optimistic Lock Conflict Detection

*For any* two concurrent updates to the same account with the same initial version, exactly one succeeds and one fails with a version conflict error.

**Validates: Requirements 3.3**

### Property 7: Idempotency Guarantee

*For any* idempotency key and request, submitting the same request multiple times returns identical results and creates at most one transaction.

**Validates: Requirements 4.1, 4.2**

### Property 8: Audit Hash Chain Integrity

*For any* sequence of audit entries, each entry's hash is computed from its content and the previous entry's hash, forming a valid chain from genesis.

**Validates: Requirements 5.2, 5.3**

### Property 9: Merkle Proof Verification

*For any* audit entry in a Merkle tree, the generated proof correctly verifies against the Merkle root.

**Validates: Requirements 5.4**

### Property 10: Trial Balance Equilibrium

*For any* point in time, the sum of all debit balances across all accounts equals the sum of all credit balances (accounting equation holds).

**Validates: Requirements 6.10**

### Property 11: Transaction Serialization Round-Trip

*For any* valid Transaction object, serializing to JSON and deserializing back produces an object equal to the original.

**Validates: Requirements 7.1, 7.4**

### Property 12: Lock Ordering Consistency

*For any* set of resources requiring locks, the lock acquisition order is deterministic and consistent across all callers to prevent deadlocks.

**Validates: Requirements 8.5**

### Property 13: Reversal Offset Balance

*For any* transaction reversal, the reversal entries sum to the exact negative of the original transaction entries, resulting in net zero effect.

**Validates: Requirements 10.1**

### Property 14: Partial Reversal Bounds

*For any* partial reversal request, the partial amount is rejected if it exceeds the original transaction amount.

**Validates: Requirements 10.3**

### Property 15: Currency Code Validation

*For any* transaction with currency codes, all currency codes conform to ISO 4217 standard (3-letter uppercase codes).

**Validates: Requirements 11.1**

## Error Handling

### Error Categories

```rust
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    // Validation Errors (4xx)
    #[error("Transaction validation failed: {0}")]
    ValidationError(#[from] ValidationError),
    
    #[error("Account not found: {id}")]
    AccountNotFound { id: Uuid },
    
    #[error("Insufficient funds: account={account_id}, available={available}, required={required}")]
    InsufficientFunds { account_id: Uuid, available: Decimal, required: Decimal },
    
    #[error("Idempotency conflict: key={key} already exists")]
    IdempotencyConflict { key: String },
    
    #[error("Version conflict: expected={expected}, actual={actual}")]
    VersionConflict { expected: i64, actual: i64 },
    
    // System Errors (5xx)
    #[error("Database error: {0}")]
    DatabaseError(#[from] sqlx::Error),
    
    #[error("Lock acquisition failed: {resource}")]
    LockFailed { resource: String },
    
    #[error("Service unavailable: {service}")]
    ServiceUnavailable { service: String },
    
    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

impl LedgerError {
    pub fn status_code(&self) -> u16 {
        match self {
            Self::ValidationError(_) => 400,
            Self::AccountNotFound { .. } => 404,
            Self::InsufficientFunds { .. } => 422,
            Self::IdempotencyConflict { .. } => 409,
            Self::VersionConflict { .. } => 409,
            Self::DatabaseError(_) => 503,
            Self::LockFailed { .. } => 503,
            Self::ServiceUnavailable { .. } => 503,
            Self::Internal(_) => 500,
        }
    }
    
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::ValidationError(_) => "VALIDATION_ERROR",
            Self::AccountNotFound { .. } => "ACCOUNT_NOT_FOUND",
            Self::InsufficientFunds { .. } => "INSUFFICIENT_FUNDS",
            Self::IdempotencyConflict { .. } => "IDEMPOTENCY_CONFLICT",
            Self::VersionConflict { .. } => "VERSION_CONFLICT",
            Self::DatabaseError(_) => "DATABASE_ERROR",
            Self::LockFailed { .. } => "LOCK_FAILED",
            Self::ServiceUnavailable { .. } => "SERVICE_UNAVAILABLE",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }
}
```

### Error Response Format

```json
{
  "error": {
    "code": "INSUFFICIENT_FUNDS",
    "message": "Insufficient funds: account=123e4567-e89b-12d3-a456-426614174000, available=100.00, required=150.00",
    "details": {
      "account_id": "123e4567-e89b-12d3-a456-426614174000",
      "available_balance": "100.00",
      "required_amount": "150.00"
    },
    "trace_id": "abc123def456",
    "timestamp": "2024-01-15T10:30:00Z"
  }
}
```

### Retry Strategy

| Error Type | Retryable | Strategy |
|------------|-----------|----------|
| ValidationError | No | Fix request |
| AccountNotFound | No | Verify account exists |
| InsufficientFunds | No | Wait for funds |
| IdempotencyConflict | Yes | Use same key, get cached result |
| VersionConflict | Yes | Exponential backoff, re-read |
| DatabaseError | Yes | Exponential backoff |
| LockFailed | Yes | Exponential backoff |
| ServiceUnavailable | Yes | Circuit breaker |

## Testing Strategy

### Dual Testing Approach

The system employs both unit tests and property-based tests for comprehensive coverage:

1. **Unit Tests**: Verify specific examples, edge cases, and integration points
2. **Property-Based Tests**: Verify universal properties that hold across all valid inputs

### Property-Based Testing Framework

The system uses **proptest** for property-based testing in Rust:

```rust
// Example: Property test for double-entry balance
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]
    
    /// **Feature: core-banking-ledger, Property 1: Double-Entry Balance Invariant**
    #[test]
    fn prop_transaction_balance_validation(
        entries in prop::collection::vec(arbitrary_journal_entry(), 2..10)
    ) {
        let transaction = Transaction {
            id: Uuid::new_v4(),
            entries: entries.clone(),
            // ... other fields
        };
        
        let debit_sum: Decimal = entries.iter()
            .filter(|e| e.entry_type == EntryType::Debit)
            .map(|e| e.amount)
            .sum();
        let credit_sum: Decimal = entries.iter()
            .filter(|e| e.entry_type == EntryType::Credit)
            .map(|e| e.amount)
            .sum();
        
        let result = transaction.validate_balance();
        
        if debit_sum == credit_sum {
            prop_assert!(result.is_ok());
        } else {
            prop_assert!(result.is_err());
        }
    }
    
    /// **Feature: core-banking-ledger, Property 11: Transaction Serialization Round-Trip**
    #[test]
    fn prop_transaction_serialization_roundtrip(tx in arbitrary_transaction()) {
        let json = serde_json::to_string(&tx).unwrap();
        let deserialized: Transaction = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(tx, deserialized);
    }
    
    /// **Feature: core-banking-ledger, Property 8: Audit Hash Chain Integrity**
    #[test]
    fn prop_audit_hash_chain_integrity(entries in prop::collection::vec(arbitrary_audit_entry(), 1..50)) {
        let mut chain = Vec::new();
        let mut prev_hash = "genesis".to_string();
        
        for mut entry in entries {
            entry.previous_hash = prev_hash.clone();
            entry.entry_hash = entry.compute_hash();
            prev_hash = entry.entry_hash.clone();
            chain.push(entry);
        }
        
        // Verify chain integrity
        for (i, entry) in chain.iter().enumerate() {
            prop_assert!(entry.verify_hash());
            if i > 0 {
                prop_assert_eq!(entry.previous_hash, chain[i-1].entry_hash);
            }
        }
    }
    
    /// **Feature: core-banking-ledger, Property 9: Merkle Proof Verification**
    #[test]
    fn prop_merkle_proof_verification(hashes in prop::collection::vec("[a-f0-9]{64}", 1..100)) {
        let tree = MerkleTree::build(hashes.clone());
        
        for (i, _) in hashes.iter().enumerate() {
            if let Some(proof) = tree.generate_proof(i) {
                prop_assert!(proof.verify());
            }
        }
    }
}

// Arbitrary generators
fn arbitrary_journal_entry() -> impl Strategy<Value = JournalEntry> {
    (
        any::<u128>(),
        prop_oneof![Just(EntryType::Debit), Just(EntryType::Credit)],
        1i64..1_000_000i64,
    ).prop_map(|(id_seed, entry_type, amount_cents)| {
        JournalEntry {
            id: Uuid::from_u128(id_seed),
            account_id: Uuid::new_v4(),
            entry_type,
            amount: Decimal::new(amount_cents, 2),
            currency: Currency(*b"USD"),
            description: None,
            sequence: 0,
        }
    })
}

fn arbitrary_transaction() -> impl Strategy<Value = Transaction> {
    prop::collection::vec(arbitrary_journal_entry(), 2..10)
        .prop_map(|entries| Transaction {
            id: Uuid::new_v4(),
            idempotency_key: Uuid::new_v4().to_string(),
            correlation_id: Uuid::new_v4(),
            causation_id: None,
            entries,
            metadata: TransactionMetadata {
                reference: None,
                tags: vec![],
                source_system: "test".to_string(),
                actor_id: "test-actor".to_string(),
            },
            status: TransactionStatus::Pending,
            created_at: Utc::now(),
            committed_at: None,
        })
}
```

### Test Categories

| Category | Framework | Purpose | Coverage |
|----------|-----------|---------|----------|
| Unit Tests | `#[test]` | Specific examples, edge cases | Functions, methods |
| Property Tests | `proptest` | Universal invariants | Domain logic |
| Integration Tests | `tokio::test` | Service interactions | API endpoints |
| Database Tests | `sqlx::test` | Schema, queries | Repository layer |

### Test Configuration

Each property-based test runs a minimum of **100 iterations** to ensure adequate coverage:

```rust
#![proptest_config(ProptestConfig::with_cases(100))]
```

### Test Annotations

All property-based tests are annotated with the correctness property they implement:

```rust
/// **Feature: core-banking-ledger, Property {N}: {Property Name}**
```
