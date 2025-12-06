use rust_decimal::Decimal;
use thiserror::Error;
use uuid::Uuid;

/// Domain-level validation errors
#[derive(Debug, Error, Clone, PartialEq)]
pub enum ValidationError {
    #[error("Invalid currency code '{code}': {reason}")]
    InvalidCurrencyCode { code: String, reason: String },

    #[error("Invalid amount: {reason}")]
    InvalidAmount { reason: String },

    #[error("Currency mismatch: expected {expected}, got {actual}")]
    CurrencyMismatch { expected: String, actual: String },

    #[error("Negative amount not allowed: {amount}")]
    NegativeAmount { amount: String },

    #[error("Unbalanced transaction: debits={debit_total}, credits={credit_total}, difference={difference}")]
    UnbalancedTransaction {
        debit_total: Decimal,
        credit_total: Decimal,
        difference: Decimal,
    },
}

/// Account-specific errors
#[derive(Debug, Error, Clone, PartialEq)]
pub enum AccountError {
    #[error("Account {id} is not active (status: {status:?})")]
    AccountNotActive { id: Uuid, status: String },

    #[error("Transaction limit exceeded for account {id}: limit={limit}, attempted={attempted}")]
    LimitExceeded {
        id: Uuid,
        limit: Decimal,
        attempted: Decimal,
    },

    #[error("Insufficient funds for account {id}: available={available}, required={required}")]
    InsufficientFunds {
        id: Uuid,
        available: Decimal,
        required: Decimal,
    },
}

/// Top-level domain errors
#[derive(Debug, Error)]
pub enum DomainError {
    #[error("Validation error: {0}")]
    Validation(#[from] ValidationError),

    #[error("Account error: {0}")]
    Account(#[from] AccountError),

    #[error("Internal error: {0}")]
    Internal(String),
}
