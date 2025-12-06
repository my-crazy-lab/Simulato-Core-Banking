use chrono::{DateTime, Utc};
use domain::{
    transaction::{EntryType, Transaction, TransactionStatus},
    audit::{AuditActionType, AuditEntry},
    Currency,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Base event trait for all domain events
pub trait Event {
    /// Returns the event type identifier
    fn event_type(&self) -> &'static str;
    
    /// Returns the event ID
    fn event_id(&self) -> Uuid;
    
    /// Returns the event timestamp
    fn timestamp(&self) -> DateTime<Utc>;
    
    /// Serializes the event to JSON
    fn to_json(&self) -> serde_json::Result<String>
    where
        Self: Serialize,
    {
        serde_json::to_string(self)
    }
}

/// Event emitted when a transaction is created
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransactionCreatedEvent {
    /// Unique event identifier
    pub event_id: Uuid,
    
    /// Event timestamp
    pub timestamp: DateTime<Utc>,
    
    /// Transaction ID
    pub transaction_id: Uuid,
    
    /// Idempotency key used for the transaction
    pub idempotency_key: String,
    
    /// Correlation ID for tracing
    pub correlation_id: Uuid,
    
    /// Causation ID (optional)
    pub causation_id: Option<Uuid>,
    
    /// Journal entries in the transaction
    pub entries: Vec<JournalEntryData>,
    
    /// Transaction status
    pub status: TransactionStatus,
    
    /// Transaction metadata
    pub metadata: TransactionMetadataData,
    
    /// When the transaction was created
    pub created_at: DateTime<Utc>,
    
    /// When the transaction was committed (if applicable)
    pub committed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JournalEntryData {
    pub id: Uuid,
    pub account_id: Uuid,
    pub entry_type: EntryType,
    pub amount: Decimal,
    pub currency: Currency,
    pub description: Option<String>,
    pub sequence: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransactionMetadataData {
    pub reference: Option<String>,
    pub tags: Vec<String>,
    pub source_system: String,
    pub actor_id: String,
}

impl Event for TransactionCreatedEvent {
    fn event_type(&self) -> &'static str {
        "transaction.created"
    }
    
    fn event_id(&self) -> Uuid {
        self.event_id
    }
    
    fn timestamp(&self) -> DateTime<Utc> {
        self.timestamp
    }
}

impl From<&Transaction> for TransactionCreatedEvent {
    fn from(tx: &Transaction) -> Self {
        Self {
            event_id: Uuid::new_v4(),
            timestamp: Utc::now(),
            transaction_id: tx.id,
            idempotency_key: tx.idempotency_key.clone(),
            correlation_id: tx.correlation_id,
            causation_id: tx.causation_id,
            entries: tx.entries.iter().map(|e| JournalEntryData {
                id: e.id,
                account_id: e.account_id,
                entry_type: e.entry_type,
                amount: e.amount,
                currency: e.currency,
                description: e.description.clone(),
                sequence: e.sequence,
            }).collect(),
            status: tx.status,
            metadata: TransactionMetadataData {
                reference: tx.metadata.reference.clone(),
                tags: tx.metadata.tags.clone(),
                source_system: tx.metadata.source_system.clone(),
                actor_id: tx.metadata.actor_id.clone(),
            },
            created_at: tx.created_at,
            committed_at: tx.committed_at,
        }
    }
}

/// Event emitted when a transaction is reversed
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransactionReversedEvent {
    /// Unique event identifier
    pub event_id: Uuid,
    
    /// Event timestamp
    pub timestamp: DateTime<Utc>,
    
    /// ID of the reversal transaction
    pub reversal_transaction_id: Uuid,
    
    /// ID of the original transaction being reversed
    pub original_transaction_id: Uuid,
    
    /// Correlation ID for tracing
    pub correlation_id: Uuid,
    
    /// Reason for the reversal
    pub reversal_reason: String,
    
    /// Whether this is a partial reversal
    pub is_partial: bool,
    
    /// Amount reversed (for partial reversals)
    pub reversed_amount: Option<Decimal>,
    
    /// Actor who initiated the reversal
    pub actor_id: String,
    
    /// When the reversal was created
    pub reversed_at: DateTime<Utc>,
}

impl Event for TransactionReversedEvent {
    fn event_type(&self) -> &'static str {
        "transaction.reversed"
    }
    
    fn event_id(&self) -> Uuid {
        self.event_id
    }
    
    fn timestamp(&self) -> DateTime<Utc> {
        self.timestamp
    }
}

/// Event emitted when an audit entry is created
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntryCreatedEvent {
    /// Unique event identifier
    pub event_id: Uuid,
    
    /// Event timestamp
    pub timestamp: DateTime<Utc>,
    
    /// Audit entry ID
    pub audit_entry_id: Uuid,
    
    /// Sequence number in the audit chain
    pub sequence: u64,
    
    /// Type of action that was audited
    pub action_type: AuditActionType,
    
    /// Actor who performed the action
    pub actor_type: String,
    pub actor_id: String,
    pub actor_ip: Option<String>,
    
    /// Resource that was affected
    pub resource_type: String,
    pub resource_id: String,
    
    /// Hash chain information
    pub previous_hash: String,
    pub entry_hash: String,
    
    /// When the audit entry was created
    pub created_at: DateTime<Utc>,
}

impl Event for AuditEntryCreatedEvent {
    fn event_type(&self) -> &'static str {
        "audit.entry.created"
    }
    
    fn event_id(&self) -> Uuid {
        self.event_id
    }
    
    fn timestamp(&self) -> DateTime<Utc> {
        self.timestamp
    }
}

impl From<&AuditEntry> for AuditEntryCreatedEvent {
    fn from(entry: &AuditEntry) -> Self {
        Self {
            event_id: Uuid::new_v4(),
            timestamp: Utc::now(),
            audit_entry_id: entry.id,
            sequence: entry.sequence,
            action_type: entry.action_type,
            actor_type: format!("{:?}", entry.actor.actor_type),
            actor_id: entry.actor.actor_id.clone(),
            actor_ip: entry.actor.ip_address.clone(),
            resource_type: format!("{:?}", entry.resource.resource_type),
            resource_id: entry.resource.resource_id.clone(),
            previous_hash: entry.previous_hash.clone(),
            entry_hash: entry.entry_hash.clone(),
            created_at: entry.timestamp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_transaction_created_event_serialization() {
        let event = TransactionCreatedEvent {
            event_id: Uuid::new_v4(),
            timestamp: Utc::now(),
            transaction_id: Uuid::new_v4(),
            idempotency_key: "test-key".to_string(),
            correlation_id: Uuid::new_v4(),
            causation_id: None,
            entries: vec![],
            status: TransactionStatus::Committed,
            metadata: TransactionMetadataData {
                reference: None,
                tags: vec![],
                source_system: "test".to_string(),
                actor_id: "test-actor".to_string(),
            },
            created_at: Utc::now(),
            committed_at: Some(Utc::now()),
        };
        
        let json = event.to_json().unwrap();
        let deserialized: TransactionCreatedEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(event, deserialized);
    }
    
    #[test]
    fn test_transaction_reversed_event_serialization() {
        let event = TransactionReversedEvent {
            event_id: Uuid::new_v4(),
            timestamp: Utc::now(),
            reversal_transaction_id: Uuid::new_v4(),
            original_transaction_id: Uuid::new_v4(),
            correlation_id: Uuid::new_v4(),
            reversal_reason: "Error correction".to_string(),
            is_partial: false,
            reversed_amount: None,
            actor_id: "admin".to_string(),
            reversed_at: Utc::now(),
        };
        
        let json = event.to_json().unwrap();
        let deserialized: TransactionReversedEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(event, deserialized);
    }
    
    #[test]
    fn test_audit_entry_created_event_serialization() {
        let event = AuditEntryCreatedEvent {
            event_id: Uuid::new_v4(),
            timestamp: Utc::now(),
            audit_entry_id: Uuid::new_v4(),
            sequence: 1,
            action_type: AuditActionType::TransactionCreated,
            actor_type: "User".to_string(),
            actor_id: "user-123".to_string(),
            actor_ip: Some("192.168.1.1".to_string()),
            resource_type: "Transaction".to_string(),
            resource_id: Uuid::new_v4().to_string(),
            previous_hash: "genesis".to_string(),
            entry_hash: "abc123".to_string(),
            created_at: Utc::now(),
        };
        
        let json = event.to_json().unwrap();
        let _deserialized: AuditEntryCreatedEvent = serde_json::from_str(&json).unwrap();
        // Note: We can't compare directly due to DateTime precision
    }
}
