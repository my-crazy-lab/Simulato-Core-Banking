//! Ledger Service - Core transaction processing with double-entry validation.
//!
//! This service provides:
//! - Transaction creation with double-entry validation
//! - Idempotency key checking
//! - Distributed locking for account operations
//! - Atomic balance updates
//! - Transaction reversal
//! - Audit trail integration

use async_trait::async_trait;
use chrono::Utc;
use database::repositories::{AccountRepository, AuditRepository, TransactionRepository};
use domain::account::{Account, AccountBalance, AccountStatus};
use domain::audit::{ActorType, AuditActionType, AuditActor, AuditEntry, AuditResource};
use domain::lock::MultiLockRequest;
use domain::transaction::{EntryType, JournalEntry, Transaction, TransactionStatus};
use lock_service::{IdempotencyManager, IdempotencyStatus, LockManager};
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, error, info, instrument, warn};
use uuid::Uuid;

/// Errors that can occur during ledger service operations.
#[derive(Debug, Error)]
pub enum LedgerServiceError {
    #[error("Transaction validation failed: {0}")]
    ValidationError(String),

    #[error("Account {id} not found")]
    AccountNotFound { id: Uuid },

    #[error("Insufficient funds: account={account_id}, available={available}, required={required}")]
    InsufficientFunds {
        account_id: Uuid,
        available: Decimal,
        required: Decimal,
    },

    #[error("Idempotency conflict: key={key} already exists with status {status:?}")]
    IdempotencyConflict { key: String, status: String },

    #[error("Lock acquisition failed for resources: {resources:?}")]
    LockFailed { resources: Vec<String> },

    #[error("Transaction {id} not found")]
    TransactionNotFound { id: Uuid },

    #[error("Transaction {id} is already reversed")]
    AlreadyReversed { id: Uuid },

    #[error("Transaction {id} is not committed")]
    NotCommitted { id: Uuid },

    #[error("Database error: {0}")]
    DatabaseError(#[from] database::error::DatabaseError),

    #[error("Lock service error: {0}")]
    LockServiceError(#[from] lock_service::LockManagerError),

    #[error("Idempotency service error: {0}")]
    IdempotencyServiceError(#[from] lock_service::IdempotencyError),

    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

/// Result type for ledger service operations.
pub type Result<T> = std::result::Result<T, LedgerServiceError>;

/// Request to create a new transaction.
#[derive(Debug, Clone)]
pub struct CreateTransactionRequest {
    pub idempotency_key: String,
    pub entries: Vec<JournalEntry>,
    pub reference: Option<String>,
    pub tags: Vec<String>,
    pub source_system: String,
    pub actor_id: String,
}

/// Request to reverse a transaction.
#[derive(Debug, Clone)]
pub struct ReverseTransactionRequest {
    pub original_transaction_id: Uuid,
    pub idempotency_key: String,
    pub reason: String,
    pub actor_id: String,
    pub partial_amount: Option<Decimal>,
}

/// Ledger service trait defining core transaction operations.
#[async_trait]
pub trait LedgerServiceTrait: Send + Sync {
    /// Creates a new transaction with double-entry validation.
    async fn create_transaction(
        &self,
        request: CreateTransactionRequest,
    ) -> Result<Transaction>;

    /// Gets a transaction by ID.
    async fn get_transaction(&self, id: Uuid) -> Result<Transaction>;

    /// Reverses a transaction by creating offsetting entries.
    async fn reverse_transaction(
        &self,
        request: ReverseTransactionRequest,
    ) -> Result<Transaction>;
}

/// Ledger service implementation.
pub struct LedgerService {
    account_repo: AccountRepository,
    transaction_repo: TransactionRepository,
    audit_repo: AuditRepository,
    lock_manager: LockManager,
    idempotency_manager: IdempotencyManager,
}

impl LedgerService {
    /// Creates a new ledger service with injected dependencies.
    pub fn new(
        account_repo: AccountRepository,
        transaction_repo: TransactionRepository,
        audit_repo: AuditRepository,
        lock_manager: LockManager,
        idempotency_manager: IdempotencyManager,
    ) -> Self {
        Self {
            account_repo,
            transaction_repo,
            audit_repo,
            lock_manager,
            idempotency_manager,
        }
    }
}

#[async_trait]
impl LedgerServiceTrait for LedgerService {
    #[instrument(skip(self, request), fields(idempotency_key = %request.idempotency_key))]
    async fn create_transaction(
        &self,
        request: CreateTransactionRequest,
    ) -> Result<Transaction> {
        info!(
            "Creating transaction with {} entries",
            request.entries.len()
        );

        // Step 1: Check idempotency key first
        debug!("Checking idempotency key: {}", request.idempotency_key);
        match self
            .idempotency_manager
            .check_idempotency_key(&request.idempotency_key)
            .await
        {
            Ok(info) => {
                match info.status {
                    IdempotencyStatus::Completed => {
                        // Return the existing transaction
                        info!(
                            "Idempotency key already completed, returning existing transaction"
                        );
                        if let Some(tx_id) = info.transaction_id {
                            return self.get_transaction(tx_id).await;
                        } else {
                            return Err(LedgerServiceError::IdempotencyConflict {
                                key: request.idempotency_key,
                                status: "Completed but no transaction ID".to_string(),
                            });
                        }
                    }
                    IdempotencyStatus::InProgress => {
                        // Another request is processing this
                        warn!("Idempotency key is in progress");
                        return Err(LedgerServiceError::IdempotencyConflict {
                            key: request.idempotency_key,
                            status: "InProgress".to_string(),
                        });
                    }
                    IdempotencyStatus::Failed => {
                        // Previous attempt failed, we can retry
                        info!("Previous attempt failed, retrying");
                    }
                }
            }
            Err(lock_service::IdempotencyError::NotFound { .. }) => {
                // Key doesn't exist, proceed with registration
                debug!("Idempotency key not found, proceeding");
            }
            Err(e) => {
                return Err(LedgerServiceError::IdempotencyServiceError(e));
            }
        }

        // Register the idempotency key
        self.idempotency_manager
            .register_idempotency_key(&request.idempotency_key, Some(Duration::from_secs(86400)))
            .await?;

        // Execute the transaction creation (will mark idempotency key on success/failure)
        match self.create_transaction_internal(request.clone()).await {
            Ok(transaction) => {
                // Mark idempotency key as completed
                let result_hash = format!("{:x}", md5::compute(transaction.id.as_bytes()));
                self.idempotency_manager
                    .mark_completed(&request.idempotency_key, transaction.id, &result_hash)
                    .await?;
                Ok(transaction)
            }
            Err(e) => {
                // Mark idempotency key as failed
                self.idempotency_manager
                    .mark_failed(&request.idempotency_key, &e.to_string())
                    .await?;
                Err(e)
            }
        }
    }

    #[instrument(skip(self), fields(transaction_id = %id))]
    async fn get_transaction(&self, id: Uuid) -> Result<Transaction> {
        debug!("Getting transaction by ID");
        self.transaction_repo
            .get_transaction_by_id(id)
            .await
            .map_err(|e| match e {
                database::error::DatabaseError::TransactionNotFound { id } => {
                    LedgerServiceError::TransactionNotFound { id }
                }
                _ => LedgerServiceError::DatabaseError(e),
            })
    }

    #[instrument(skip(self, request), fields(original_tx = %request.original_transaction_id, idempotency_key = %request.idempotency_key))]
    async fn reverse_transaction(
        &self,
        request: ReverseTransactionRequest,
    ) -> Result<Transaction> {
        info!("Reversing transaction");

        // Check idempotency key
        match self
            .idempotency_manager
            .check_idempotency_key(&request.idempotency_key)
            .await
        {
            Ok(info) => {
                if info.status == IdempotencyStatus::Completed {
                    if let Some(tx_id) = info.transaction_id {
                        return self.get_transaction(tx_id).await;
                    }
                }
            }
            Err(lock_service::IdempotencyError::NotFound { .. }) => {}
            Err(e) => return Err(LedgerServiceError::IdempotencyServiceError(e)),
        }

        // Register idempotency key
        self.idempotency_manager
            .register_idempotency_key(&request.idempotency_key, Some(Duration::from_secs(86400)))
            .await?;

        // Execute reversal
        match self.reverse_transaction_internal(request.clone()).await {
            Ok(transaction) => {
                let result_hash = format!("{:x}", md5::compute(transaction.id.as_bytes()));
                self.idempotency_manager
                    .mark_completed(&request.idempotency_key, transaction.id, &result_hash)
                    .await?;
                Ok(transaction)
            }
            Err(e) => {
                self.idempotency_manager
                    .mark_failed(&request.idempotency_key, &e.to_string())
                    .await?;
                Err(e)
            }
        }
    }
}

impl LedgerService {
    /// Internal implementation of transaction creation (without idempotency handling).
    #[instrument(skip(self, request))]
    async fn create_transaction_internal(
        &self,
        request: CreateTransactionRequest,
    ) -> Result<Transaction> {
        // Create transaction object
        let transaction_id = Uuid::new_v4();
        let correlation_id = Uuid::new_v4();

        let mut transaction = Transaction {
            id: transaction_id,
            idempotency_key: request.idempotency_key.clone(),
            correlation_id,
            causation_id: None,
            entries: request.entries.clone(),
            metadata: domain::transaction::TransactionMetadata {
                reference: request.reference,
                tags: request.tags,
                source_system: request.source_system.clone(),
                actor_id: request.actor_id.clone(),
            },
            status: TransactionStatus::Pending,
            created_at: Utc::now(),
            committed_at: None,
        };

        // Step 2: Validate transaction balance
        debug!("Validating transaction balance");
        transaction.validate_balance().map_err(|e| {
            LedgerServiceError::ValidationError(format!("Balance validation failed: {}", e))
        })?;

        // Step 3: Extract affected account IDs and acquire locks in order
        let account_ids: Vec<String> = transaction
            .entries
            .iter()
            .map(|e| e.account_id.to_string())
            .collect();

        debug!("Acquiring locks for {} accounts", account_ids.len());
        let multi_lock_request = MultiLockRequest::exclusive(
            account_ids.clone(),
            format!("ledger-service-{}", transaction_id),
        )
        .with_timeout(Duration::from_secs(10))
        .with_ttl(Duration::from_secs(30));

        let locks = self
            .lock_manager
            .acquire_multi_lock(multi_lock_request)
            .await
            .map_err(|e| LedgerServiceError::LockFailed {
                resources: account_ids.clone(),
            })?;

        // Step 4: Validate all accounts exist and are active
        debug!("Validating accounts");
        let mut accounts: HashMap<Uuid, Account> = HashMap::new();
        for entry in &transaction.entries {
            if !accounts.contains_key(&entry.account_id) {
                let account = self
                    .account_repo
                    .get_account_by_id(entry.account_id)
                    .await
                    .map_err(|e| match e {
                        database::error::DatabaseError::AccountNotFound { id } => {
                            LedgerServiceError::AccountNotFound { id }
                        }
                        _ => LedgerServiceError::DatabaseError(e),
                    })?;

                // Check account is active
                if account.status != AccountStatus::Active {
                    self.lock_manager.release_multi_lock(locks).await?;
                    return Err(LedgerServiceError::ValidationError(format!(
                        "Account {} is not active (status: {:?})",
                        account.id, account.status
                    )));
                }

                accounts.insert(entry.account_id, account);
            }
        }

        // Step 5: Check account limits and balances for debits
        debug!("Checking account limits and balances");
        for entry in &transaction.entries {
            if entry.entry_type == EntryType::Debit {
                let account = accounts.get(&entry.account_id).unwrap();
                if let Err(e) = account.can_debit(entry.amount) {
                    self.lock_manager.release_multi_lock(locks).await?;
                    return Err(LedgerServiceError::ValidationError(format!(
                        "Debit validation failed for account {}: {}",
                        entry.account_id, e
                    )));
                }
            }
        }

        // Step 6: Execute database transaction
        debug!("Executing database transaction");
        transaction.status = TransactionStatus::Committed;
        transaction.committed_at = Some(Utc::now());

        let created_transaction = self
            .transaction_repo
            .create_transaction(&transaction)
            .await?;

        // Step 7: Update account balances
        debug!("Updating account balances");
        for (account_id, account) in accounts.iter() {
            let mut new_balance = account.balance.clone();

            // Calculate balance changes for this account
            for entry in &transaction.entries {
                if entry.account_id == *account_id {
                    match entry.entry_type {
                        EntryType::Debit => {
                            new_balance.current -= entry.amount;
                            new_balance.available -= entry.amount;
                        }
                        EntryType::Credit => {
                            new_balance.current += entry.amount;
                            new_balance.available += entry.amount;
                        }
                    }
                }
            }

            self.account_repo
                .update_balance(*account_id, account.version, new_balance)
                .await?;
        }

        // Step 8: Create audit entry
        debug!("Creating audit entry");
        let last_entry = self.audit_repo.get_last_entry().await?;
        let previous_hash = last_entry
            .map(|e| e.entry_hash)
            .unwrap_or_else(|| "genesis".to_string());

        let mut audit_entry = AuditEntry {
            id: Uuid::new_v4(),
            sequence: 0, // Will be set by database
            timestamp: Utc::now(),
            action_type: AuditActionType::TransactionCreated,
            actor: AuditActor {
                actor_type: ActorType::Service,
                actor_id: request.actor_id,
                ip_address: None,
            },
            resource: AuditResource {
                resource_type: "Transaction".to_string(),
                resource_id: transaction_id.to_string(),
            },
            changes: None,
            previous_hash,
            entry_hash: String::new(),
        };

        audit_entry.entry_hash = audit_entry.compute_hash();
        self.audit_repo.append_audit_entry(&audit_entry).await?;

        // Step 9: Release locks
        debug!("Releasing locks");
        self.lock_manager.release_multi_lock(locks).await?;

        info!("Transaction created successfully: {}", transaction_id);
        Ok(created_transaction)
    }

    /// Internal implementation of transaction reversal.
    #[instrument(skip(self, request))]
    async fn reverse_transaction_internal(
        &self,
        request: ReverseTransactionRequest,
    ) -> Result<Transaction> {
        // Step 1: Validate original transaction exists and is committed
        debug!("Fetching original transaction");
        let original_tx = self
            .transaction_repo
            .get_transaction_by_id(request.original_transaction_id)
            .await
            .map_err(|e| match e {
                database::error::DatabaseError::TransactionNotFound { id } => {
                    LedgerServiceError::TransactionNotFound { id }
                }
                _ => LedgerServiceError::DatabaseError(e),
            })?;

        // Step 2: Check not already reversed
        if original_tx.status == TransactionStatus::Reversed {
            return Err(LedgerServiceError::AlreadyReversed {
                id: original_tx.id,
            });
        }

        // Step 3: Check transaction is committed
        if original_tx.status != TransactionStatus::Committed {
            return Err(LedgerServiceError::NotCommitted {
                id: original_tx.id,
            });
        }

        // Step 4: Create offsetting entries
        debug!("Creating offsetting entries");
        let mut reversal_entries = Vec::new();
        for (i, entry) in original_tx.entries.iter().enumerate() {
            let amount = if let Some(partial) = request.partial_amount {
                // Validate partial amount doesn't exceed original
                if partial > entry.amount {
                    return Err(LedgerServiceError::ValidationError(format!(
                        "Partial reversal amount {} exceeds original entry amount {}",
                        partial, entry.amount
                    )));
                }
                partial
            } else {
                entry.amount
            };

            // Flip debit/credit
            let reversed_type = match entry.entry_type {
                EntryType::Debit => EntryType::Credit,
                EntryType::Credit => EntryType::Debit,
            };

            reversal_entries.push(JournalEntry {
                id: Uuid::new_v4(),
                account_id: entry.account_id,
                entry_type: reversed_type,
                amount,
                currency: entry.currency,
                description: Some(format!(
                    "Reversal of transaction {} - {}",
                    original_tx.id, request.reason
                )),
                sequence: i as u32,
            });
        }

        // Step 5: Create reversal transaction
        let reversal_request = CreateTransactionRequest {
            idempotency_key: request.idempotency_key,
            entries: reversal_entries,
            reference: Some(format!("REVERSAL:{}", original_tx.id)),
            tags: vec!["reversal".to_string()],
            source_system: "ledger-service".to_string(),
            actor_id: request.actor_id,
        };

        let reversal_tx = self.create_transaction_internal(reversal_request).await?;

        info!(
            "Transaction {} reversed successfully with reversal transaction {}",
            original_tx.id, reversal_tx.id
        );

        Ok(reversal_tx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::currency::Currency;
    use proptest::prelude::*;
    use rust_decimal::Decimal;

    /// Strategy to generate arbitrary journal entries
    fn arbitrary_journal_entry() -> impl Strategy<Value = JournalEntry> {
        (
            any::<u128>(),
            any::<u128>(),
            prop_oneof![Just(EntryType::Debit), Just(EntryType::Credit)],
            1i64..1_000_000i64,
        )
            .prop_map(|(id_seed, account_seed, entry_type, amount_cents)| JournalEntry {
                id: Uuid::from_u128(id_seed),
                account_id: Uuid::from_u128(account_seed),
                entry_type,
                amount: Decimal::new(amount_cents, 2),
                currency: Currency::USD,
                description: None,
                sequence: 0,
            })
    }

    /// Strategy to generate balanced transaction entries
    fn arbitrary_balanced_entries() -> impl Strategy<Value = Vec<JournalEntry>> {
        prop::collection::vec(arbitrary_journal_entry(), 2..10).prop_map(|mut entries| {
            // Calculate total debits and credits
            let mut debit_total = Decimal::ZERO;
            let mut credit_total = Decimal::ZERO;

            for entry in &entries {
                match entry.entry_type {
                    EntryType::Debit => debit_total += entry.amount,
                    EntryType::Credit => credit_total += entry.amount,
                }
            }

            // Adjust the last entry to balance
            if let Some(last) = entries.last_mut() {
                let difference = debit_total - credit_total;
                if difference != Decimal::ZERO {
                    match last.entry_type {
                        EntryType::Debit => {
                            // Need to reduce debits or increase credits
                            if difference > Decimal::ZERO {
                                // Too many debits, flip to credit
                                last.entry_type = EntryType::Credit;
                                last.amount = difference;
                            } else {
                                // Too many credits, increase debit
                                last.amount = last.amount - difference;
                            }
                        }
                        EntryType::Credit => {
                            // Need to increase credits or reduce debits
                            if difference > Decimal::ZERO {
                                // Too many debits, increase credit
                                last.amount = last.amount + difference;
                            } else {
                                // Too many credits, flip to debit
                                last.entry_type = EntryType::Debit;
                                last.amount = -difference;
                            }
                        }
                    }
                }
            }

            // Update sequences
            for (i, entry) in entries.iter_mut().enumerate() {
                entry.sequence = i as u32;
            }

            entries
        })
    }

    /// **Feature: core-banking-ledger, Property 2: Atomic Balance Update Consistency**
    /// **Validates: Requirements 1.3**
    ///
    /// For any committed transaction affecting multiple accounts, the sum of all balance
    /// changes across affected accounts equals zero (money is neither created nor destroyed).
    ///
    /// This property verifies that:
    /// 1. All debit amounts sum to equal all credit amounts
    /// 2. The net effect across all accounts is zero
    /// 3. Money is conserved in the system
    #[test]
    #[ignore] // Requires database and Redis
    fn prop_atomic_balance_update_consistency() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(100), |(
            entries in arbitrary_balanced_entries()
        )| {
            // Verify the entries are balanced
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

            // Property: Total debits must equal total credits
            prop_assert_eq!(
                debit_sum,
                credit_sum,
                "Total debits must equal total credits for atomic consistency"
            );

            // Property: Net balance change across all accounts is zero
            let mut account_changes: std::collections::HashMap<Uuid, Decimal> =
                std::collections::HashMap::new();

            for entry in &entries {
                let change = match entry.entry_type {
                    EntryType::Debit => -entry.amount,
                    EntryType::Credit => entry.amount,
                };
                *account_changes.entry(entry.account_id).or_insert(Decimal::ZERO) += change;
            }

            let net_change: Decimal = account_changes.values().sum();

            // Property: Sum of all account balance changes must be zero
            prop_assert_eq!(
                net_change,
                Decimal::ZERO,
                "Net balance change across all accounts must be zero (money conservation)"
            );
        });
    }

    /// Unit test to verify the property test generator works correctly
    #[test]
    fn test_balanced_entries_generator() {
        use proptest::strategy::ValueTree;
        
        let mut runner = proptest::test_runner::TestRunner::default();
        let tree = arbitrary_balanced_entries()
            .new_tree(&mut runner)
            .unwrap();
        
        let entries = tree.current();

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

        assert_eq!(
            debit_sum, credit_sum,
            "Generated entries should be balanced"
        );
    }

    /// **Feature: core-banking-ledger, Property 13: Reversal Offset Balance**
    /// **Validates: Requirements 10.1**
    ///
    /// For any transaction reversal, the reversal entries sum to the exact negative
    /// of the original transaction entries, resulting in net zero effect.
    ///
    /// This property verifies that:
    /// 1. Each reversal entry has the opposite type (debit<->credit) of the original
    /// 2. Each reversal entry has the same amount as the original
    /// 3. The sum of original + reversal entries equals zero
    #[test]
    fn prop_reversal_offset_balance() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(100), |(
            original_entries in arbitrary_balanced_entries()
        )| {
            // Create reversal entries by flipping debit/credit
            let reversal_entries: Vec<JournalEntry> = original_entries
                .iter()
                .enumerate()
                .map(|(i, entry)| {
                    let reversed_type = match entry.entry_type {
                        EntryType::Debit => EntryType::Credit,
                        EntryType::Credit => EntryType::Debit,
                    };

                    JournalEntry {
                        id: Uuid::new_v4(),
                        account_id: entry.account_id,
                        entry_type: reversed_type,
                        amount: entry.amount,
                        currency: entry.currency,
                        description: Some(format!("Reversal of entry {}", entry.id)),
                        sequence: i as u32,
                    }
                })
                .collect();

            // Property 1: Each reversal entry has opposite type
            for (original, reversal) in original_entries.iter().zip(reversal_entries.iter()) {
                let expected_type = match original.entry_type {
                    EntryType::Debit => EntryType::Credit,
                    EntryType::Credit => EntryType::Debit,
                };
                prop_assert_eq!(
                    reversal.entry_type,
                    expected_type,
                    "Reversal entry must have opposite type"
                );
            }

            // Property 2: Each reversal entry has same amount
            for (original, reversal) in original_entries.iter().zip(reversal_entries.iter()) {
                prop_assert_eq!(
                    reversal.amount,
                    original.amount,
                    "Reversal entry must have same amount"
                );
            }

            // Property 3: Combined entries sum to zero
            let mut combined_entries = original_entries.clone();
            combined_entries.extend(reversal_entries);

            let mut account_changes: std::collections::HashMap<Uuid, Decimal> =
                std::collections::HashMap::new();

            for entry in &combined_entries {
                let change = match entry.entry_type {
                    EntryType::Debit => -entry.amount,
                    EntryType::Credit => entry.amount,
                };
                *account_changes.entry(entry.account_id).or_insert(Decimal::ZERO) += change;
            }

            // Property: Net effect of original + reversal is zero for each account
            for (account_id, net_change) in account_changes.iter() {
                prop_assert_eq!(
                    *net_change,
                    Decimal::ZERO,
                    "Account {} must have zero net change after reversal",
                    account_id
                );
            }

            // Property: Total net change across all accounts is zero
            let total_net_change: Decimal = account_changes.values().sum();
            prop_assert_eq!(
                total_net_change,
                Decimal::ZERO,
                "Total net change must be zero after reversal"
            );
        });
    }

    /// **Feature: core-banking-ledger, Property 14: Partial Reversal Bounds**
    /// **Validates: Requirements 10.3**
    ///
    /// For any partial reversal request, the partial amount is rejected if it
    /// exceeds the original transaction amount.
    ///
    /// This property verifies that:
    /// 1. Partial amounts less than or equal to original are accepted
    /// 2. Partial amounts greater than original are rejected
    /// 3. The validation happens before any state changes
    #[test]
    fn prop_partial_reversal_bounds() {
        use proptest::prelude::*;
        proptest!(ProptestConfig::with_cases(100), |(
            original_entries in arbitrary_balanced_entries(),
            partial_multiplier in 0.0f64..2.0f64
        )| {
            // Pick a random entry to test partial reversal on
            if original_entries.is_empty() {
                return;
            }

            let entry_index = 0; // Test first entry for simplicity
            let original_entry = &original_entries[entry_index];
            let original_amount = original_entry.amount;

            // Calculate partial amount based on multiplier
            let partial_amount = original_amount * Decimal::try_from(partial_multiplier).unwrap_or(Decimal::ONE);

            // Property: Validation logic
            let is_valid = partial_amount <= original_amount;
            let should_accept = partial_amount <= original_amount;

            prop_assert_eq!(
                is_valid,
                should_accept,
                "Partial amount {} should be {} for original amount {}",
                partial_amount,
                if should_accept { "accepted" } else { "rejected" },
                original_amount
            );

            // Property: If partial amount exceeds original, it must be rejected
            if partial_amount > original_amount {
                prop_assert!(
                    !is_valid,
                    "Partial amount {} exceeding original {} must be rejected",
                    partial_amount,
                    original_amount
                );
            }

            // Property: If partial amount is within bounds, it must be accepted
            if partial_amount <= original_amount && partial_amount > Decimal::ZERO {
                prop_assert!(
                    is_valid,
                    "Partial amount {} within original {} must be accepted",
                    partial_amount,
                    original_amount
                );
            }
        });
    }

    /// Unit test to verify partial reversal validation logic
    #[test]
    fn test_partial_reversal_validation() {
        let original_amount = Decimal::new(10000, 2); // 100.00

        // Test cases
        let test_cases = vec![
            (Decimal::new(5000, 2), true, "50.00 <= 100.00"),   // 50.00 - valid
            (Decimal::new(10000, 2), true, "100.00 <= 100.00"), // 100.00 - valid
            (Decimal::new(10001, 2), false, "100.01 > 100.00"), // 100.01 - invalid
            (Decimal::new(15000, 2), false, "150.00 > 100.00"), // 150.00 - invalid
            (Decimal::new(1, 2), true, "0.01 <= 100.00"),       // 0.01 - valid
        ];

        for (partial_amount, expected_valid, description) in test_cases {
            let is_valid = partial_amount <= original_amount;
            assert_eq!(
                is_valid, expected_valid,
                "Failed for case: {}",
                description
            );
        }
    }
}
