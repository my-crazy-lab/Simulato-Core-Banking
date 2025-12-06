use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("Database connection error: {0}")]
    ConnectionError(#[from] sqlx::Error),
    
    #[error("Account not found: {id}")]
    AccountNotFound { id: Uuid },
    
    #[error("Transaction not found: {id}")]
    TransactionNotFound { id: Uuid },
    
    #[error("Version conflict: expected={expected}, actual={actual}")]
    VersionConflict { expected: i64, actual: i64 },
    
    #[error("Idempotency key already exists: {key}")]
    IdempotencyKeyExists { key: String },
    
    #[error("Audit chain integrity violation at sequence {sequence}")]
    AuditChainIntegrityViolation { sequence: u64 },
    
    #[error("Internal database error: {0}")]
    Internal(#[from] anyhow::Error),
}

pub type Result<T> = std::result::Result<T, DatabaseError>;
