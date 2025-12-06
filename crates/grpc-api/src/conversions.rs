use crate::proto::ledger::v1::*;
use domain::*;
use prost_types::Timestamp;
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

// Re-export for convenience
pub use account_type_from_proto;
pub use account_status_from_proto;

// ============================================================================
// Transaction Conversions
// ============================================================================

impl From<transaction::Transaction> for Transaction {
    fn from(tx: transaction::Transaction) -> Self {
        Transaction {
            id: tx.id.to_string(),
            idempotency_key: tx.idempotency_key,
            correlation_id: tx.correlation_id.to_string(),
            causation_id: tx.causation_id.map(|id| id.to_string()),
            entries: tx.entries.into_iter().map(Into::into).collect(),
            metadata: Some(tx.metadata.into()),
            status: transaction_status_to_proto(tx.status) as i32,
            created_at: Some(datetime_to_timestamp(tx.created_at)),
            committed_at: tx.committed_at.map(datetime_to_timestamp),
        }
    }
}

impl TryFrom<Transaction> for transaction::Transaction {
    type Error = ConversionError;

    fn try_from(proto: Transaction) -> Result<Self, Self::Error> {
        Ok(transaction::Transaction {
            id: Uuid::from_str(&proto.id)
                .map_err(|_| ConversionError::InvalidUuid("id".to_string()))?,
            idempotency_key: proto.idempotency_key,
            correlation_id: Uuid::from_str(&proto.correlation_id)
                .map_err(|_| ConversionError::InvalidUuid("correlation_id".to_string()))?,
            causation_id: proto
                .causation_id
                .map(|id| Uuid::from_str(&id))
                .transpose()
                .map_err(|_| ConversionError::InvalidUuid("causation_id".to_string()))?,
            entries: proto
                .entries
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            metadata: proto
                .metadata
                .ok_or(ConversionError::MissingField("metadata".to_string()))?
                .try_into()?,
            status: transaction_status_from_proto(proto.status)?,
            created_at: timestamp_to_datetime(
                proto
                    .created_at
                    .ok_or(ConversionError::MissingField("created_at".to_string()))?,
            )?,
            committed_at: proto.committed_at.map(timestamp_to_datetime).transpose()?,
        })
    }
}

impl From<transaction::JournalEntry> for JournalEntry {
    fn from(entry: transaction::JournalEntry) -> Self {
        JournalEntry {
            id: entry.id.to_string(),
            account_id: entry.account_id.to_string(),
            entry_type: entry_type_to_proto(entry.entry_type) as i32,
            amount: entry.amount.to_string(),
            currency: String::from_utf8_lossy(&entry.currency.0).to_string(),
            description: entry.description,
            sequence: entry.sequence,
        }
    }
}

impl TryFrom<JournalEntry> for transaction::JournalEntry {
    type Error = ConversionError;

    fn try_from(proto: JournalEntry) -> Result<Self, Self::Error> {
        Ok(transaction::JournalEntry {
            id: Uuid::from_str(&proto.id)
                .map_err(|_| ConversionError::InvalidUuid("id".to_string()))?,
            account_id: Uuid::from_str(&proto.account_id)
                .map_err(|_| ConversionError::InvalidUuid("account_id".to_string()))?,
            entry_type: entry_type_from_proto(proto.entry_type)?,
            amount: Decimal::from_str(&proto.amount)
                .map_err(|_| ConversionError::InvalidDecimal("amount".to_string()))?,
            currency: currency::Currency::from_str(&proto.currency)
                .map_err(|_| ConversionError::InvalidCurrency(proto.currency))?,
            description: proto.description,
            sequence: proto.sequence,
        })
    }
}

impl From<transaction::TransactionMetadata> for TransactionMetadata {
    fn from(meta: transaction::TransactionMetadata) -> Self {
        TransactionMetadata {
            reference: meta.reference,
            tags: meta.tags,
            source_system: meta.source_system,
            actor_id: meta.actor_id,
        }
    }
}

impl TryFrom<TransactionMetadata> for transaction::TransactionMetadata {
    type Error = ConversionError;

    fn try_from(proto: TransactionMetadata) -> Result<Self, Self::Error> {
        Ok(transaction::TransactionMetadata {
            reference: proto.reference,
            tags: proto.tags,
            source_system: proto.source_system,
            actor_id: proto.actor_id,
        })
    }
}

// ============================================================================
// Account Conversions
// ============================================================================

impl From<account::Account> for Account {
    fn from(acc: account::Account) -> Self {
        Account {
            id: acc.id.to_string(),
            code: acc.code,
            name: acc.name,
            account_type: account_type_to_proto(acc.account_type) as i32,
            currency: String::from_utf8_lossy(&acc.currency.0).to_string(),
            parent_id: acc.parent_id.map(|id| id.to_string()),
            status: account_status_to_proto(acc.status) as i32,
            balance: Some(acc.balance.into()),
            limits: Some(acc.limits.into()),
            version: acc.version,
            created_at: Some(datetime_to_timestamp(acc.created_at)),
            updated_at: Some(datetime_to_timestamp(acc.updated_at)),
        }
    }
}

impl TryFrom<Account> for account::Account {
    type Error = ConversionError;

    fn try_from(proto: Account) -> Result<Self, Self::Error> {
        Ok(account::Account {
            id: Uuid::from_str(&proto.id)
                .map_err(|_| ConversionError::InvalidUuid("id".to_string()))?,
            code: proto.code,
            name: proto.name,
            account_type: account_type_from_proto(proto.account_type)?,
            currency: currency::Currency::from_str(&proto.currency)
                .map_err(|_| ConversionError::InvalidCurrency(proto.currency))?,
            parent_id: proto
                .parent_id
                .map(|id| Uuid::from_str(&id))
                .transpose()
                .map_err(|_| ConversionError::InvalidUuid("parent_id".to_string()))?,
            status: account_status_from_proto(proto.status)?,
            balance: proto
                .balance
                .ok_or(ConversionError::MissingField("balance".to_string()))?
                .try_into()?,
            limits: proto
                .limits
                .ok_or(ConversionError::MissingField("limits".to_string()))?
                .try_into()?,
            version: proto.version,
            created_at: timestamp_to_datetime(
                proto
                    .created_at
                    .ok_or(ConversionError::MissingField("created_at".to_string()))?,
            )?,
            updated_at: timestamp_to_datetime(
                proto
                    .updated_at
                    .ok_or(ConversionError::MissingField("updated_at".to_string()))?,
            )?,
        })
    }
}

impl From<account::AccountBalance> for AccountBalance {
    fn from(balance: account::AccountBalance) -> Self {
        AccountBalance {
            current: balance.current.to_string(),
            available: balance.available.to_string(),
            pending: balance.pending.to_string(),
            hold: balance.hold.to_string(),
        }
    }
}

impl TryFrom<AccountBalance> for account::AccountBalance {
    type Error = ConversionError;

    fn try_from(proto: AccountBalance) -> Result<Self, Self::Error> {
        Ok(account::AccountBalance {
            current: Decimal::from_str(&proto.current)
                .map_err(|_| ConversionError::InvalidDecimal("current".to_string()))?,
            available: Decimal::from_str(&proto.available)
                .map_err(|_| ConversionError::InvalidDecimal("available".to_string()))?,
            pending: Decimal::from_str(&proto.pending)
                .map_err(|_| ConversionError::InvalidDecimal("pending".to_string()))?,
            hold: Decimal::from_str(&proto.hold)
                .map_err(|_| ConversionError::InvalidDecimal("hold".to_string()))?,
        })
    }
}

impl From<account::AccountLimits> for AccountLimits {
    fn from(limits: account::AccountLimits) -> Self {
        AccountLimits {
            per_transaction: limits.per_transaction.map(|d| d.to_string()),
            daily: limits.daily.map(|d| d.to_string()),
            weekly: limits.weekly.map(|d| d.to_string()),
            monthly: limits.monthly.map(|d| d.to_string()),
            allow_overdraft: limits.allow_overdraft,
            overdraft_limit: limits.overdraft_limit.map(|d| d.to_string()),
        }
    }
}

impl TryFrom<AccountLimits> for account::AccountLimits {
    type Error = ConversionError;

    fn try_from(proto: AccountLimits) -> Result<Self, Self::Error> {
        Ok(account::AccountLimits {
            per_transaction: proto
                .per_transaction
                .map(|s| Decimal::from_str(&s))
                .transpose()
                .map_err(|_| ConversionError::InvalidDecimal("per_transaction".to_string()))?,
            daily: proto
                .daily
                .map(|s| Decimal::from_str(&s))
                .transpose()
                .map_err(|_| ConversionError::InvalidDecimal("daily".to_string()))?,
            weekly: proto
                .weekly
                .map(|s| Decimal::from_str(&s))
                .transpose()
                .map_err(|_| ConversionError::InvalidDecimal("weekly".to_string()))?,
            monthly: proto
                .monthly
                .map(|s| Decimal::from_str(&s))
                .transpose()
                .map_err(|_| ConversionError::InvalidDecimal("monthly".to_string()))?,
            allow_overdraft: proto.allow_overdraft,
            overdraft_limit: proto
                .overdraft_limit
                .map(|s| Decimal::from_str(&s))
                .transpose()
                .map_err(|_| ConversionError::InvalidDecimal("overdraft_limit".to_string()))?,
        })
    }
}

// ============================================================================
// Audit Conversions
// ============================================================================

impl From<audit::AuditEntry> for AuditEntry {
    fn from(entry: audit::AuditEntry) -> Self {
        AuditEntry {
            id: entry.id.to_string(),
            sequence: entry.sequence,
            timestamp: Some(datetime_to_timestamp(entry.timestamp)),
            action_type: audit_action_type_to_proto(entry.action_type) as i32,
            actor: Some(entry.actor.into()),
            resource: Some(entry.resource.into()),
            changes: entry.changes.map(Into::into),
            previous_hash: entry.previous_hash,
            entry_hash: entry.entry_hash,
        }
    }
}

impl From<audit::AuditActor> for AuditActor {
    fn from(actor: audit::AuditActor) -> Self {
        AuditActor {
            actor_type: actor_type_to_proto(actor.actor_type) as i32,
            actor_id: actor.actor_id,
            ip_address: actor.ip_address,
        }
    }
}

impl From<audit::AuditResource> for AuditResource {
    fn from(resource: audit::AuditResource) -> Self {
        AuditResource {
            resource_type: resource.resource_type,
            resource_id: resource.resource_id,
        }
    }
}

impl From<audit::AuditChanges> for AuditChanges {
    fn from(changes: audit::AuditChanges) -> Self {
        AuditChanges {
            before: changes.before.map(|v| v.to_string()),
            after: changes.after.map(|v| v.to_string()),
        }
    }
}

impl From<audit::MerkleProof> for MerkleProof {
    fn from(proof: audit::MerkleProof) -> Self {
        MerkleProof {
            leaf_hash: proof.leaf_hash,
            proof: proof.proof.into_iter().map(Into::into).collect(),
            root: proof.root,
        }
    }
}

impl From<audit::ProofElement> for ProofElement {
    fn from(elem: audit::ProofElement) -> Self {
        ProofElement {
            hash: elem.hash,
            position: position_to_proto(elem.position) as i32,
        }
    }
}

// ============================================================================
// Helper Functions
// ============================================================================

pub fn datetime_to_timestamp(dt: chrono::DateTime<chrono::Utc>) -> Timestamp {
    Timestamp {
        seconds: dt.timestamp(),
        nanos: dt.timestamp_subsec_nanos() as i32,
    }
}

pub fn timestamp_to_datetime(
    ts: Timestamp,
) -> Result<chrono::DateTime<chrono::Utc>, ConversionError> {
    chrono::DateTime::from_timestamp(ts.seconds, ts.nanos as u32)
        .ok_or(ConversionError::InvalidTimestamp)
}

// Enum conversions
fn entry_type_to_proto(et: transaction::EntryType) -> EntryType {
    match et {
        transaction::EntryType::Debit => EntryType::EntryTypeDebit,
        transaction::EntryType::Credit => EntryType::EntryTypeCredit,
    }
}

fn entry_type_from_proto(proto: i32) -> Result<transaction::EntryType, ConversionError> {
    match EntryType::try_from(proto) {
        Ok(EntryType::EntryTypeDebit) => Ok(transaction::EntryType::Debit),
        Ok(EntryType::EntryTypeCredit) => Ok(transaction::EntryType::Credit),
        _ => Err(ConversionError::InvalidEnum("EntryType".to_string())),
    }
}

fn transaction_status_to_proto(status: transaction::TransactionStatus) -> TransactionStatus {
    match status {
        transaction::TransactionStatus::Pending => TransactionStatus::TransactionStatusPending,
        transaction::TransactionStatus::Committed => TransactionStatus::TransactionStatusCommitted,
        transaction::TransactionStatus::Failed => TransactionStatus::TransactionStatusFailed,
        transaction::TransactionStatus::Reversed => TransactionStatus::TransactionStatusReversed,
    }
}

fn transaction_status_from_proto(
    proto: i32,
) -> Result<transaction::TransactionStatus, ConversionError> {
    match TransactionStatus::try_from(proto) {
        Ok(TransactionStatus::TransactionStatusPending) => {
            Ok(transaction::TransactionStatus::Pending)
        }
        Ok(TransactionStatus::TransactionStatusCommitted) => {
            Ok(transaction::TransactionStatus::Committed)
        }
        Ok(TransactionStatus::TransactionStatusFailed) => {
            Ok(transaction::TransactionStatus::Failed)
        }
        Ok(TransactionStatus::TransactionStatusReversed) => {
            Ok(transaction::TransactionStatus::Reversed)
        }
        _ => Err(ConversionError::InvalidEnum(
            "TransactionStatus".to_string(),
        )),
    }
}

fn account_type_to_proto(at: account::AccountType) -> AccountType {
    match at {
        account::AccountType::Asset => AccountType::AccountTypeAsset,
        account::AccountType::Liability => AccountType::AccountTypeLiability,
        account::AccountType::Equity => AccountType::AccountTypeEquity,
        account::AccountType::Revenue => AccountType::AccountTypeRevenue,
        account::AccountType::Expense => AccountType::AccountTypeExpense,
    }
}

fn account_type_from_proto(proto: i32) -> Result<account::AccountType, ConversionError> {
    match AccountType::try_from(proto) {
        Ok(AccountType::AccountTypeAsset) => Ok(account::AccountType::Asset),
        Ok(AccountType::AccountTypeLiability) => Ok(account::AccountType::Liability),
        Ok(AccountType::AccountTypeEquity) => Ok(account::AccountType::Equity),
        Ok(AccountType::AccountTypeRevenue) => Ok(account::AccountType::Revenue),
        Ok(AccountType::AccountTypeExpense) => Ok(account::AccountType::Expense),
        _ => Err(ConversionError::InvalidEnum("AccountType".to_string())),
    }
}

fn account_status_to_proto(status: account::AccountStatus) -> AccountStatus {
    match status {
        account::AccountStatus::Active => AccountStatus::AccountStatusActive,
        account::AccountStatus::Suspended => AccountStatus::AccountStatusSuspended,
        account::AccountStatus::Closed => AccountStatus::AccountStatusClosed,
    }
}

fn account_status_from_proto(proto: i32) -> Result<account::AccountStatus, ConversionError> {
    match AccountStatus::try_from(proto) {
        Ok(AccountStatus::AccountStatusActive) => Ok(account::AccountStatus::Active),
        Ok(AccountStatus::AccountStatusSuspended) => Ok(account::AccountStatus::Suspended),
        Ok(AccountStatus::AccountStatusClosed) => Ok(account::AccountStatus::Closed),
        _ => Err(ConversionError::InvalidEnum("AccountStatus".to_string())),
    }
}

fn audit_action_type_to_proto(action: audit::AuditActionType) -> AuditActionType {
    match action {
        audit::AuditActionType::TransactionCreated => {
            AuditActionType::AuditActionTypeTransactionCreated
        }
        audit::AuditActionType::TransactionReversed => {
            AuditActionType::AuditActionTypeTransactionReversed
        }
        audit::AuditActionType::AccountCreated => AuditActionType::AuditActionTypeAccountCreated,
        audit::AuditActionType::AccountUpdated => AuditActionType::AuditActionTypeAccountUpdated,
        audit::AuditActionType::BalanceUpdated => AuditActionType::AuditActionTypeBalanceUpdated,
        audit::AuditActionType::LockAcquired => AuditActionType::AuditActionTypeLockAcquired,
        audit::AuditActionType::LockReleased => AuditActionType::AuditActionTypeLockReleased,
    }
}

fn actor_type_to_proto(actor_type: audit::ActorType) -> ActorType {
    match actor_type {
        audit::ActorType::User => ActorType::ActorTypeUser,
        audit::ActorType::Service => ActorType::ActorTypeService,
        audit::ActorType::System => ActorType::ActorTypeSystem,
    }
}

fn position_to_proto(pos: audit::Position) -> Position {
    match pos {
        audit::Position::Left => Position::PositionLeft,
        audit::Position::Right => Position::PositionRight,
    }
}

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug, thiserror::Error)]
pub enum ConversionError {
    #[error("Invalid UUID for field: {0}")]
    InvalidUuid(String),

    #[error("Invalid decimal for field: {0}")]
    InvalidDecimal(String),

    #[error("Invalid currency: {0}")]
    InvalidCurrency(String),

    #[error("Invalid timestamp")]
    InvalidTimestamp,

    #[error("Invalid enum: {0}")]
    InvalidEnum(String),

    #[error("Missing required field: {0}")]
    MissingField(String),
}
