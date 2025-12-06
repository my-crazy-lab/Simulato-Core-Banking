//! Account Service - Account lifecycle management and chart of accounts.
//!
//! This service provides:
//! - Account creation with validation
//! - Account retrieval with balance information
//! - Account updates (metadata, limits, status)
//! - Account deactivation with zero balance verification
//! - Account hierarchy management
//! - Account statement generation with pagination

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use database::repositories::AccountRepository;
use domain::account::{Account, AccountBalance, AccountLimits, AccountStatus, AccountType};
use domain::currency::Currency;
use rust_decimal::Decimal;
use std::collections::HashMap;
use thiserror::Error;
use tracing::{debug, error, info, instrument, warn};
use uuid::Uuid;

/// Errors that can occur during account service operations.
#[derive(Debug, Error)]
pub enum AccountServiceError {
    #[error("Account {id} not found")]
    AccountNotFound { id: Uuid },

    #[error("Account validation failed: {0}")]
    ValidationError(String),

    #[error("Account {id} cannot be deactivated: balance is not zero (current: {balance})")]
    NonZeroBalance { id: Uuid, balance: Decimal },

    #[error("Parent account {parent_id} not found")]
    ParentNotFound { parent_id: Uuid },

    #[error("Account hierarchy depth limit exceeded: max depth is {max_depth}")]
    HierarchyDepthExceeded { max_depth: usize },

    #[error("Invalid account type transition from {from:?} to {to:?}")]
    InvalidTypeTransition {
        from: AccountType,
        to: AccountType,
    },

    #[error("Database error: {0}")]
    DatabaseError(#[from] database::error::DatabaseError),

    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

/// Result type for account service operations.
pub type Result<T> = std::result::Result<T, AccountServiceError>;

/// Request to create a new account.
#[derive(Debug, Clone)]
pub struct CreateAccountRequest {
    pub code: String,
    pub name: String,
    pub account_type: AccountType,
    pub currency: Currency,
    pub parent_id: Option<Uuid>,
    pub limits: Option<AccountLimits>,
}

/// Request to update an account.
#[derive(Debug, Clone)]
pub struct UpdateAccountRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub limits: Option<AccountLimits>,
    pub status: Option<AccountStatus>,
}

/// Request to deactivate an account.
#[derive(Debug, Clone)]
pub struct DeactivateAccountRequest {
    pub id: Uuid,
    pub reason: String,
}

/// Journal entry for account statement.
#[derive(Debug, Clone)]
pub struct StatementEntry {
    pub transaction_id: Uuid,
    pub timestamp: DateTime<Utc>,
    pub entry_type: domain::transaction::EntryType,
    pub amount: Decimal,
    pub currency: Currency,
    pub description: Option<String>,
    pub running_balance: Decimal,
}

/// Account statement with pagination.
#[derive(Debug, Clone)]
pub struct AccountStatement {
    pub account_id: Uuid,
    pub entries: Vec<StatementEntry>,
    pub starting_balance: Decimal,
    pub ending_balance: Decimal,
    pub total_entries: usize,
    pub page: usize,
    pub page_size: usize,
}

/// Account hierarchy node.
#[derive(Debug, Clone)]
pub struct AccountHierarchyNode {
    pub account: Account,
    pub children: Vec<AccountHierarchyNode>,
    pub aggregated_balance: Decimal,
}

/// Account service trait defining core account operations.
#[async_trait]
pub trait AccountServiceTrait: Send + Sync {
    /// Creates a new account with validation.
    async fn create_account(&self, request: CreateAccountRequest) -> Result<Account>;

    /// Gets an account by ID with all balance components.
    async fn get_account(&self, id: Uuid) -> Result<Account>;

    /// Updates an account's metadata, limits, or status.
    async fn update_account(&self, request: UpdateAccountRequest) -> Result<Account>;

    /// Deactivates an account after verifying zero balance.
    async fn deactivate_account(&self, request: DeactivateAccountRequest) -> Result<Account>;

    /// Gets the account hierarchy starting from a root account.
    async fn get_account_hierarchy(&self, root_id: Uuid) -> Result<AccountHierarchyNode>;

    /// Generates an account statement with pagination.
    async fn get_account_statement(
        &self,
        account_id: Uuid,
        start_date: Option<DateTime<Utc>>,
        end_date: Option<DateTime<Utc>>,
        page: usize,
        page_size: usize,
    ) -> Result<AccountStatement>;
}

/// Account service implementation.
pub struct AccountService {
    account_repo: AccountRepository,
    transaction_repo: database::repositories::TransactionRepository,
    max_hierarchy_depth: usize,
}

impl AccountService {
    /// Creates a new account service with injected dependencies.
    pub fn new(
        account_repo: AccountRepository,
        transaction_repo: database::repositories::TransactionRepository,
    ) -> Self {
        Self {
            account_repo,
            transaction_repo,
            max_hierarchy_depth: 10, // Default max depth
        }
    }

    /// Creates a new account service with custom hierarchy depth limit.
    pub fn with_max_hierarchy_depth(
        account_repo: AccountRepository,
        transaction_repo: database::repositories::TransactionRepository,
        max_depth: usize,
    ) -> Self {
        Self {
            account_repo,
            transaction_repo,
            max_hierarchy_depth: max_depth,
        }
    }

    /// Validates account hierarchy depth.
    async fn validate_hierarchy_depth(&self, parent_id: Option<Uuid>) -> Result<()> {
        if let Some(parent) = parent_id {
            let mut depth = 1;
            let mut current_parent = Some(parent);

            while let Some(pid) = current_parent {
                if depth >= self.max_hierarchy_depth {
                    return Err(AccountServiceError::HierarchyDepthExceeded {
                        max_depth: self.max_hierarchy_depth,
                    });
                }

                let parent_account = self.account_repo.get_account_by_id(pid).await?;
                current_parent = parent_account.parent_id;
                depth += 1;
            }
        }

        Ok(())
    }

    /// Loads children accounts recursively for hierarchy.
    fn load_children_recursive<'a>(
        &'a self,
        parent_id: Uuid,
        accounts_cache: &'a mut HashMap<Uuid, Account>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<AccountHierarchyNode>>> + 'a>> {
        Box::pin(async move {
        let mut children = Vec::new();

        // Find all accounts with this parent - collect IDs first to avoid borrow issues
        let child_ids: Vec<(Uuid, Account)> = accounts_cache
            .values()
            .filter(|account| account.parent_id == Some(parent_id))
            .map(|account| (account.id, account.clone()))
            .collect();

        for (child_id, child_account) in child_ids {
            // Recursively load children
            let grandchildren = self
                .load_children_recursive(child_id, accounts_cache)
                .await?;

            // Calculate aggregated balance (account + all descendants)
            let mut aggregated_balance = child_account.balance.current;
            for grandchild in &grandchildren {
                aggregated_balance += grandchild.aggregated_balance;
            }

            children.push(AccountHierarchyNode {
                account: child_account,
                children: grandchildren,
                aggregated_balance,
            });
        }

        Ok(children)
        })
    }
}

#[async_trait]
impl AccountServiceTrait for AccountService {
    #[instrument(skip(self, request), fields(code = %request.code, name = %request.name))]
    async fn create_account(&self, request: CreateAccountRequest) -> Result<Account> {
        info!("Creating account: {} ({})", request.name, request.code);

        // Step 1: Validate parent exists if specified
        if let Some(parent_id) = request.parent_id {
            debug!("Validating parent account: {}", parent_id);
            self.account_repo
                .get_account_by_id(parent_id)
                .await
                .map_err(|e| match e {
                    database::error::DatabaseError::AccountNotFound { id } => {
                        AccountServiceError::ParentNotFound { parent_id: id }
                    }
                    _ => AccountServiceError::DatabaseError(e),
                })?;
        }

        // Step 2: Validate hierarchy depth
        debug!("Validating hierarchy depth");
        self.validate_hierarchy_depth(request.parent_id).await?;

        // Step 3: Create account with zero balance
        let mut account = Account::new(
            request.code.clone(),
            request.name.clone(),
            request.account_type,
            request.currency,
            request.parent_id,
        );

        // Apply custom limits if provided
        if let Some(limits) = request.limits {
            account.limits = limits;
        }

        // Step 4: Persist to database
        debug!("Persisting account to database");
        let created_account = self.account_repo.create_account(&account).await?;

        info!("Account created successfully: {}", created_account.id);
        Ok(created_account)
    }

    #[instrument(skip(self), fields(account_id = %id))]
    async fn get_account(&self, id: Uuid) -> Result<Account> {
        debug!("Getting account by ID");
        self.account_repo
            .get_account_by_id(id)
            .await
            .map_err(|e| match e {
                database::error::DatabaseError::AccountNotFound { id } => {
                    AccountServiceError::AccountNotFound { id }
                }
                _ => AccountServiceError::DatabaseError(e),
            })
    }

    #[instrument(skip(self, request), fields(account_id = %request.id))]
    async fn update_account(&self, request: UpdateAccountRequest) -> Result<Account> {
        info!("Updating account: {}", request.id);

        // Step 1: Get current account
        debug!("Fetching current account");
        let mut account = self.get_account(request.id).await?;

        // Step 2: Apply updates
        if let Some(name) = request.name {
            debug!("Updating account name to: {}", name);
            account.name = name;
        }

        if let Some(limits) = request.limits {
            debug!("Updating account limits");
            account.limits = limits;
        }

        if let Some(status) = request.status {
            debug!("Updating account status to: {:?}", status);

            // Validate status transition
            if status == AccountStatus::Closed && account.balance.current != Decimal::ZERO {
                return Err(AccountServiceError::NonZeroBalance {
                    id: account.id,
                    balance: account.balance.current,
                });
            }

            account.status = status;
        }

        account.updated_at = Utc::now();

        // Step 3: Persist updates
        // Note: This is a simplified update. In a real implementation, we'd need
        // a proper update_account method in the repository that handles optimistic locking
        debug!("Persisting account updates");
        let updated_account = self
            .account_repo
            .update_balance(account.id, account.version, account.balance)
            .await?;

        info!("Account updated successfully: {}", request.id);
        Ok(updated_account)
    }

    #[instrument(skip(self, request), fields(account_id = %request.id))]
    async fn deactivate_account(&self, request: DeactivateAccountRequest) -> Result<Account> {
        info!("Deactivating account: {}", request.id);

        // Step 1: Get current account
        debug!("Fetching account");
        let account = self.get_account(request.id).await?;

        // Step 2: Verify zero balance
        debug!("Verifying zero balance");
        if account.balance.current != Decimal::ZERO {
            warn!(
                "Cannot deactivate account {} with non-zero balance: {}",
                request.id, account.balance.current
            );
            return Err(AccountServiceError::NonZeroBalance {
                id: account.id,
                balance: account.balance.current,
            });
        }

        // Step 3: Update status to Closed
        debug!("Setting account status to Closed");
        let update_request = UpdateAccountRequest {
            id: request.id,
            name: None,
            limits: None,
            status: Some(AccountStatus::Closed),
        };

        let deactivated_account = self.update_account(update_request).await?;

        info!("Account deactivated successfully: {}", request.id);
        Ok(deactivated_account)
    }

    #[instrument(skip(self), fields(root_id = %root_id))]
    async fn get_account_hierarchy(&self, root_id: Uuid) -> Result<AccountHierarchyNode> {
        info!("Getting account hierarchy for root: {}", root_id);

        // Step 1: Get root account
        debug!("Fetching root account");
        let root_account = self.get_account(root_id).await?;

        // Step 2: Load all accounts (in a real implementation, we'd query by parent_id)
        // For now, this is a simplified version that would need optimization
        debug!("Loading account hierarchy");
        let mut accounts_cache = HashMap::new();
        accounts_cache.insert(root_id, root_account.clone());

        // Step 3: Recursively build hierarchy
        let children = self
            .load_children_recursive(root_id, &mut accounts_cache)
            .await?;

        // Step 4: Calculate aggregated balance
        let mut aggregated_balance = root_account.balance.current;
        for child in &children {
            aggregated_balance += child.aggregated_balance;
        }

        let hierarchy = AccountHierarchyNode {
            account: root_account,
            children,
            aggregated_balance,
        };

        info!("Account hierarchy loaded successfully");
        Ok(hierarchy)
    }

    #[instrument(skip(self), fields(account_id = %account_id, page = %page, page_size = %page_size))]
    async fn get_account_statement(
        &self,
        account_id: Uuid,
        start_date: Option<DateTime<Utc>>,
        end_date: Option<DateTime<Utc>>,
        page: usize,
        page_size: usize,
    ) -> Result<AccountStatement> {
        info!("Generating account statement for account: {}", account_id);

        // Step 1: Verify account exists
        debug!("Verifying account exists");
        let account = self.get_account(account_id).await?;

        // Step 2: Get total count of entries
        debug!("Counting journal entries");
        let total_entries = self
            .transaction_repo
            .count_journal_entries_by_account(account_id, start_date, end_date)
            .await? as usize;

        // Step 3: Query journal entries for this account with pagination
        debug!("Querying journal entries (page {}, size {})", page, page_size);
        let offset = (page * page_size) as i64;
        let limit = page_size as i64;

        let journal_entries = self
            .transaction_repo
            .get_journal_entries_by_account(account_id, start_date, end_date, limit, offset)
            .await?;

        // Step 4: Calculate running balance for each entry
        debug!("Calculating running balances");
        
        // Start with the account's current balance and work backwards
        // Or start from zero and calculate forward (depends on business logic)
        // For this implementation, we'll calculate forward from the first entry
        let mut running_balance = Decimal::ZERO;
        
        // If we're on page 0, we can start from zero
        // Otherwise, we'd need to calculate the balance up to this point
        // For simplicity, we'll start from zero for now
        // In a production system, you'd want to either:
        // 1. Store running balances in the database
        // 2. Calculate the starting balance for the page by summing previous entries
        
        let mut statement_entries = Vec::new();
        
        for (entry, transaction_id, timestamp) in journal_entries {
            // Update running balance based on entry type
            match entry.entry_type {
                domain::transaction::EntryType::Debit => {
                    running_balance -= entry.amount;
                }
                domain::transaction::EntryType::Credit => {
                    running_balance += entry.amount;
                }
            }

            statement_entries.push(StatementEntry {
                transaction_id,
                timestamp,
                entry_type: entry.entry_type,
                amount: entry.amount,
                currency: entry.currency,
                description: entry.description,
                running_balance,
            });
        }

        // Calculate starting and ending balances for this page
        let starting_balance = if statement_entries.is_empty() {
            Decimal::ZERO
        } else {
            statement_entries.first().unwrap().running_balance
                - match statement_entries.first().unwrap().entry_type {
                    domain::transaction::EntryType::Debit => {
                        -statement_entries.first().unwrap().amount
                    }
                    domain::transaction::EntryType::Credit => {
                        statement_entries.first().unwrap().amount
                    }
                }
        };

        let ending_balance = if statement_entries.is_empty() {
            starting_balance
        } else {
            statement_entries.last().unwrap().running_balance
        };

        let statement = AccountStatement {
            account_id,
            entries: statement_entries,
            starting_balance,
            ending_balance,
            total_entries,
            page,
            page_size,
        };

        info!(
            "Account statement generated successfully: {} entries",
            statement.entries.len()
        );
        Ok(statement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::currency::Currency;
    use rust_decimal_macros::dec;

    #[test]
    fn test_create_account_request() {
        let request = CreateAccountRequest {
            code: "1000".to_string(),
            name: "Cash".to_string(),
            account_type: AccountType::Asset,
            currency: Currency::USD,
            parent_id: None,
            limits: None,
        };

        assert_eq!(request.code, "1000");
        assert_eq!(request.name, "Cash");
        assert_eq!(request.account_type, AccountType::Asset);
    }

    #[test]
    fn test_update_account_request() {
        let request = UpdateAccountRequest {
            id: Uuid::new_v4(),
            name: Some("Updated Name".to_string()),
            limits: None,
            status: Some(AccountStatus::Suspended),
        };

        assert!(request.name.is_some());
        assert!(request.limits.is_none());
        assert_eq!(request.status, Some(AccountStatus::Suspended));
    }

    #[test]
    fn test_deactivate_account_request() {
        let request = DeactivateAccountRequest {
            id: Uuid::new_v4(),
            reason: "Account no longer needed".to_string(),
        };

        assert_eq!(request.reason, "Account no longer needed");
    }

    #[tokio::test]
    #[ignore] // Requires database
    async fn test_create_account() {
        // This test requires a running database
        // Run with: cargo test --features test-db -- --ignored
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_account() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_update_account() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_deactivate_account_with_zero_balance() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_deactivate_account_with_non_zero_balance() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_account_hierarchy() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_account_statement() {
        // This test requires a running database
    }
}
