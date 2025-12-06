use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::currency::Currency;

/// Represents a financial transaction with double-entry bookkeeping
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

/// Represents a single journal entry in a transaction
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

/// Type of journal entry (Debit or Credit)
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum EntryType {
    Debit,
    Credit,
}

/// Status of a transaction
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TransactionStatus {
    Pending,
    Committed,
    Failed,
    Reversed,
}

/// Metadata associated with a transaction
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransactionMetadata {
    pub reference: Option<String>,
    pub tags: Vec<String>,
    pub source_system: String,
    pub actor_id: String,
}

impl Transaction {
    /// Validates that total debits equal total credits with zero tolerance
    /// 
    /// This implements the fundamental double-entry bookkeeping invariant:
    /// For every transaction, the sum of debits must equal the sum of credits.
    /// 
    /// # Returns
    /// - `Ok(())` if the transaction is balanced
    /// - `Err(ValidationError::UnbalancedTransaction)` if debits != credits
    pub fn validate_balance(&self) -> Result<(), crate::error::ValidationError> {
        let (debit_total, credit_total) = self.entries.iter().fold(
            (Decimal::ZERO, Decimal::ZERO),
            |(d, c), entry| match entry.entry_type {
                EntryType::Debit => (d + entry.amount, c),
                EntryType::Credit => (d, c + entry.amount),
            },
        );

        if debit_total != credit_total {
            return Err(crate::error::ValidationError::UnbalancedTransaction {
                debit_total,
                credit_total,
                difference: debit_total - credit_total,
            });
        }

        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_balanced_transaction_validates() {
        let transaction = Transaction {
            id: Uuid::new_v4(),
            idempotency_key: "test-key".to_string(),
            correlation_id: Uuid::new_v4(),
            causation_id: None,
            entries: vec![
                JournalEntry {
                    id: Uuid::new_v4(),
                    account_id: Uuid::new_v4(),
                    entry_type: EntryType::Debit,
                    amount: dec!(100.00),
                    currency: Currency::USD,
                    description: None,
                    sequence: 0,
                },
                JournalEntry {
                    id: Uuid::new_v4(),
                    account_id: Uuid::new_v4(),
                    entry_type: EntryType::Credit,
                    amount: dec!(100.00),
                    currency: Currency::USD,
                    description: None,
                    sequence: 1,
                },
            ],
            metadata: TransactionMetadata {
                reference: None,
                tags: vec![],
                source_system: "test".to_string(),
                actor_id: "test-actor".to_string(),
            },
            status: TransactionStatus::Pending,
            created_at: Utc::now(),
            committed_at: None,
        };

        assert!(transaction.validate_balance().is_ok());
    }

    #[test]
    fn test_unbalanced_transaction_fails() {
        let transaction = Transaction {
            id: Uuid::new_v4(),
            idempotency_key: "test-key".to_string(),
            correlation_id: Uuid::new_v4(),
            causation_id: None,
            entries: vec![
                JournalEntry {
                    id: Uuid::new_v4(),
                    account_id: Uuid::new_v4(),
                    entry_type: EntryType::Debit,
                    amount: dec!(100.00),
                    currency: Currency::USD,
                    description: None,
                    sequence: 0,
                },
                JournalEntry {
                    id: Uuid::new_v4(),
                    account_id: Uuid::new_v4(),
                    entry_type: EntryType::Credit,
                    amount: dec!(50.00),
                    currency: Currency::USD,
                    description: None,
                    sequence: 1,
                },
            ],
            metadata: TransactionMetadata {
                reference: None,
                tags: vec![],
                source_system: "test".to_string(),
                actor_id: "test-actor".to_string(),
            },
            status: TransactionStatus::Pending,
            created_at: Utc::now(),
            committed_at: None,
        };

        let result = transaction.validate_balance();
        assert!(result.is_err());
        match result {
            Err(crate::error::ValidationError::UnbalancedTransaction {
                debit_total,
                credit_total,
                difference,
            }) => {
                assert_eq!(debit_total, dec!(100.00));
                assert_eq!(credit_total, dec!(50.00));
                assert_eq!(difference, dec!(50.00));
            }
            _ => panic!("Expected UnbalancedTransaction error"),
        }
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    // Strategy to generate arbitrary journal entries
    fn arbitrary_journal_entry() -> impl Strategy<Value = JournalEntry> {
        (
            any::<u128>(),
            prop_oneof![Just(EntryType::Debit), Just(EntryType::Credit)],
            1i64..1_000_000i64,
        )
            .prop_map(|(id_seed, entry_type, amount_cents)| JournalEntry {
                id: Uuid::from_u128(id_seed),
                account_id: Uuid::new_v4(),
                entry_type,
                amount: Decimal::new(amount_cents, 2),
                currency: Currency::USD,
                description: None,
                sequence: 0,
            })
    }

    // Strategy to generate balanced transactions
    fn balanced_transaction() -> impl Strategy<Value = Transaction> {
        prop::collection::vec(1i64..1_000_000i64, 1..10).prop_map(|amounts| {
            let total: i64 = amounts.iter().sum();
            let mut entries = Vec::new();

            // Add debits
            for (i, &amount) in amounts.iter().enumerate() {
                entries.push(JournalEntry {
                    id: Uuid::new_v4(),
                    account_id: Uuid::new_v4(),
                    entry_type: EntryType::Debit,
                    amount: Decimal::new(amount, 2),
                    currency: Currency::USD,
                    description: None,
                    sequence: i as u32,
                });
            }

            // Add a single credit that balances all debits
            entries.push(JournalEntry {
                id: Uuid::new_v4(),
                account_id: Uuid::new_v4(),
                entry_type: EntryType::Credit,
                amount: Decimal::new(total, 2),
                currency: Currency::USD,
                description: None,
                sequence: entries.len() as u32,
            });

            Transaction {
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
            }
        })
    }

    // Strategy to generate unbalanced transactions
    fn unbalanced_transaction() -> impl Strategy<Value = Transaction> {
        (
            prop::collection::vec(1i64..1_000_000i64, 1..10),
            1i64..1_000_000i64, // imbalance amount
        )
            .prop_map(|(amounts, imbalance)| {
                let total: i64 = amounts.iter().sum();
                let mut entries = Vec::new();

                // Add debits
                for (i, &amount) in amounts.iter().enumerate() {
                    entries.push(JournalEntry {
                        id: Uuid::new_v4(),
                        account_id: Uuid::new_v4(),
                        entry_type: EntryType::Debit,
                        amount: Decimal::new(amount, 2),
                        currency: Currency::USD,
                        description: None,
                        sequence: i as u32,
                    });
                }

                // Add a credit that does NOT balance (off by imbalance)
                entries.push(JournalEntry {
                    id: Uuid::new_v4(),
                    account_id: Uuid::new_v4(),
                    entry_type: EntryType::Credit,
                    amount: Decimal::new(total + imbalance, 2),
                    currency: Currency::USD,
                    description: None,
                    sequence: entries.len() as u32,
                });

                Transaction {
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
                }
            })
    }

    /// **Feature: core-banking-ledger, Property 1: Double-Entry Balance Invariant**
    /// **Validates: Requirements 1.1, 1.2**
    ///
    /// For any transaction with journal entries, the transaction is valid if and only if
    /// the sum of all debit amounts equals the sum of all credit amounts with zero tolerance.
    #[test]
    fn prop_double_entry_balance_invariant() {
        proptest!(ProptestConfig::with_cases(100), |(tx in balanced_transaction())| {
            // Balanced transactions should always validate successfully
            let result = tx.validate_balance();
            prop_assert!(result.is_ok(), "Balanced transaction should validate: {:?}", result);
        });
    }

    /// **Feature: core-banking-ledger, Property 1: Double-Entry Balance Invariant**
    /// **Validates: Requirements 1.1, 1.2**
    ///
    /// For any unbalanced transaction, validation must fail.
    #[test]
    fn prop_unbalanced_transaction_rejected() {
        proptest!(ProptestConfig::with_cases(100), |(tx in unbalanced_transaction())| {
            // Unbalanced transactions should always fail validation
            let result = tx.validate_balance();
            prop_assert!(result.is_err(), "Unbalanced transaction should fail validation");
            
            // Verify the error contains correct information
            if let Err(crate::error::ValidationError::UnbalancedTransaction {
                debit_total,
                credit_total,
                difference,
            }) = result {
                prop_assert_eq!(difference, debit_total - credit_total);
            } else {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "Expected UnbalancedTransaction error"
                ));
            }
        });
    }

    /// **Feature: core-banking-ledger, Property 1: Double-Entry Balance Invariant**
    /// **Validates: Requirements 1.1, 1.2**
    ///
    /// For any arbitrary collection of journal entries, validation succeeds if and only if
    /// debits equal credits.
    #[test]
    fn prop_balance_validation_correctness() {
        proptest!(ProptestConfig::with_cases(100), |(
            entries in prop::collection::vec(arbitrary_journal_entry(), 2..20)
        )| {
            let transaction = Transaction {
                id: Uuid::new_v4(),
                idempotency_key: Uuid::new_v4().to_string(),
                correlation_id: Uuid::new_v4(),
                causation_id: None,
                entries: entries.clone(),
                metadata: TransactionMetadata {
                    reference: None,
                    tags: vec![],
                    source_system: "test".to_string(),
                    actor_id: "test-actor".to_string(),
                },
                status: TransactionStatus::Pending,
                created_at: Utc::now(),
                committed_at: None,
            };

            // Calculate expected totals
            let debit_sum: Decimal = entries
                .iter()
                .filter(|e| e.entry_type == EntryType::Debit)
                .map(|e| e.amount)
                .sum();
            let credit_sum: Decimal = entries
                .iter()
                .filter(|e| e.entry_type == EntryType::Credit)
                .map(|e| e.amount)
                .sum();

            let result = transaction.validate_balance();

            // Validation should succeed if and only if debits equal credits
            if debit_sum == credit_sum {
                prop_assert!(result.is_ok(), "Transaction with equal debits and credits should validate");
            } else {
                prop_assert!(result.is_err(), "Transaction with unequal debits and credits should fail");
            }
        });
    }

    /// **Feature: core-banking-ledger, Property 11: Transaction Serialization Round-Trip**
    /// **Validates: Requirements 7.1, 7.4**
    ///
    /// For any valid Transaction object, serializing to JSON and deserializing back
    /// produces an object equal to the original.
    #[test]
    fn prop_transaction_serialization_roundtrip() {
        proptest!(ProptestConfig::with_cases(100), |(tx in balanced_transaction())| {
            // Serialize to JSON
            let json = serde_json::to_string(&tx)
                .expect("Serialization should succeed");

            // Deserialize back
            let deserialized: Transaction = serde_json::from_str(&json)
                .expect("Deserialization should succeed");

            // Verify equality
            prop_assert_eq!(tx, deserialized, "Transaction should round-trip through JSON serialization");
        });
    }

    /// **Feature: core-banking-ledger, Property 11: Transaction Serialization Round-Trip**
    /// **Validates: Requirements 7.1, 7.4**
    ///
    /// For any JournalEntry, serializing to JSON and deserializing back
    /// produces an object equal to the original.
    #[test]
    fn prop_journal_entry_serialization_roundtrip() {
        proptest!(ProptestConfig::with_cases(100), |(entry in arbitrary_journal_entry())| {
            // Serialize to JSON
            let json = serde_json::to_string(&entry)
                .expect("Serialization should succeed");

            // Deserialize back
            let deserialized: JournalEntry = serde_json::from_str(&json)
                .expect("Deserialization should succeed");

            // Verify equality
            prop_assert_eq!(entry, deserialized, "JournalEntry should round-trip through JSON serialization");
        });
    }

    /// **Feature: core-banking-ledger, Property 11: Transaction Serialization Round-Trip**
    /// **Validates: Requirements 7.1, 7.4**
    ///
    /// For any TransactionMetadata, serializing to JSON and deserializing back
    /// produces an object equal to the original.
    #[test]
    fn prop_transaction_metadata_serialization_roundtrip() {
        proptest!(ProptestConfig::with_cases(100), |(
            reference in proptest::option::of("[a-zA-Z0-9-]{1,50}"),
            tags in prop::collection::vec("[a-zA-Z0-9-]{1,20}", 0..5),
            source_system in "[a-zA-Z0-9-]{1,50}",
            actor_id in "[a-zA-Z0-9-]{1,50}"
        )| {
            let metadata = TransactionMetadata {
                reference,
                tags,
                source_system,
                actor_id,
            };

            // Serialize to JSON
            let json = serde_json::to_string(&metadata)
                .expect("Serialization should succeed");

            // Deserialize back
            let deserialized: TransactionMetadata = serde_json::from_str(&json)
                .expect("Deserialization should succeed");

            // Verify equality
            prop_assert_eq!(metadata, deserialized, "TransactionMetadata should round-trip through JSON serialization");
        });
    }
}
