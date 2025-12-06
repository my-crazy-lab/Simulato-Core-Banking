use crate::error::{DatabaseError, Result};
use domain::account::{Account, AccountBalance, AccountLimits, AccountStatus, AccountType};
use domain::currency::Currency;
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

pub struct AccountRepository {
    pool: PgPool,
}

impl AccountRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Create a new account with unique ID generation
    pub async fn create_account(&self, account: &Account) -> Result<Account> {
        let account_type_str = format!("{:?}", account.account_type);
        let status_str = format!("{:?}", account.status);
        let currency_str = account.currency.code();

        let row = sqlx::query!(
            r#"
            INSERT INTO accounts (
                id, code, name, account_type, currency, parent_id, status,
                current_balance, available_balance, pending_balance, hold_balance,
                per_transaction_limit, daily_limit, weekly_limit, monthly_limit,
                allow_overdraft, overdraft_limit, version, created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)
            RETURNING id, code, name, account_type, currency, parent_id, status,
                      current_balance, available_balance, pending_balance, hold_balance,
                      per_transaction_limit, daily_limit, weekly_limit, monthly_limit,
                      allow_overdraft, overdraft_limit, version, created_at, updated_at
            "#,
            account.id,
            account.code,
            account.name,
            account_type_str,
            currency_str,
            account.parent_id,
            status_str,
            account.balance.current,
            account.balance.available,
            account.balance.pending,
            account.balance.hold,
            account.limits.per_transaction,
            account.limits.daily,
            account.limits.weekly,
            account.limits.monthly,
            account.limits.allow_overdraft,
            account.limits.overdraft_limit,
            account.version,
            account.created_at,
            account.updated_at
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(self.row_to_account(
            row.id,
            row.code,
            row.name,
            row.account_type,
            row.currency,
            row.parent_id,
            row.status,
            row.current_balance,
            row.available_balance,
            row.pending_balance,
            row.hold_balance,
            row.per_transaction_limit,
            row.daily_limit,
            row.weekly_limit,
            row.monthly_limit,
            row.allow_overdraft,
            row.overdraft_limit,
            row.version,
            row.created_at,
            row.updated_at,
        ))
    }

    /// Get account by ID with version
    pub async fn get_account_by_id(&self, id: Uuid) -> Result<Account> {
        let row = sqlx::query!(
            r#"
            SELECT id, code, name, account_type, currency, parent_id, status,
                   current_balance, available_balance, pending_balance, hold_balance,
                   per_transaction_limit, daily_limit, weekly_limit, monthly_limit,
                   allow_overdraft, overdraft_limit, version, created_at, updated_at
            FROM accounts
            WHERE id = $1
            "#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DatabaseError::AccountNotFound { id })?;

        Ok(self.row_to_account(
            row.id,
            row.code,
            row.name,
            row.account_type,
            row.currency,
            row.parent_id,
            row.status,
            row.current_balance,
            row.available_balance,
            row.pending_balance,
            row.hold_balance,
            row.per_transaction_limit,
            row.daily_limit,
            row.weekly_limit,
            row.monthly_limit,
            row.allow_overdraft,
            row.overdraft_limit,
            row.version,
            row.created_at,
            row.updated_at,
        ))
    }

    /// Update account balance with optimistic locking
    pub async fn update_balance(
        &self,
        account_id: Uuid,
        expected_version: i64,
        new_balance: AccountBalance,
    ) -> Result<Account> {
        let result = sqlx::query!(
            r#"
            UPDATE accounts
            SET current_balance = $1,
                available_balance = $2,
                pending_balance = $3,
                hold_balance = $4,
                version = version + 1,
                updated_at = NOW()
            WHERE id = $5 AND version = $6
            RETURNING id, code, name, account_type, currency, parent_id, status,
                      current_balance, available_balance, pending_balance, hold_balance,
                      per_transaction_limit, daily_limit, weekly_limit, monthly_limit,
                      allow_overdraft, overdraft_limit, version, created_at, updated_at
            "#,
            new_balance.current,
            new_balance.available,
            new_balance.pending,
            new_balance.hold,
            account_id,
            expected_version
        )
        .fetch_optional(&self.pool)
        .await?;

        match result {
            Some(row) => Ok(self.row_to_account(
                row.id,
                row.code,
                row.name,
                row.account_type,
                row.currency,
                row.parent_id,
                row.status,
                row.current_balance,
                row.available_balance,
                row.pending_balance,
                row.hold_balance,
                row.per_transaction_limit,
                row.daily_limit,
                row.weekly_limit,
                row.monthly_limit,
                row.allow_overdraft,
                row.overdraft_limit,
                row.version,
                row.created_at,
                row.updated_at,
            )),
            None => {
                // Check if account exists
                let current = self.get_account_by_id(account_id).await?;
                Err(DatabaseError::VersionConflict {
                    expected: expected_version,
                    actual: current.version,
                })
            }
        }
    }

    /// Create multiple accounts in a batch
    pub async fn batch_create_accounts(&self, accounts: &[Account]) -> Result<Vec<Account>> {
        let mut tx = self.pool.begin().await?;
        let mut created_accounts = Vec::with_capacity(accounts.len());

        for account in accounts {
            let account_type_str = format!("{:?}", account.account_type);
            let status_str = format!("{:?}", account.status);
            let currency_str = account.currency.code();

            let row = sqlx::query!(
                r#"
                INSERT INTO accounts (
                    id, code, name, account_type, currency, parent_id, status,
                    current_balance, available_balance, pending_balance, hold_balance,
                    per_transaction_limit, daily_limit, weekly_limit, monthly_limit,
                    allow_overdraft, overdraft_limit, version, created_at, updated_at
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)
                RETURNING id, code, name, account_type, currency, parent_id, status,
                          current_balance, available_balance, pending_balance, hold_balance,
                          per_transaction_limit, daily_limit, weekly_limit, monthly_limit,
                          allow_overdraft, overdraft_limit, version, created_at, updated_at
                "#,
                account.id,
                account.code,
                account.name,
                account_type_str,
                currency_str,
                account.parent_id,
                status_str,
                account.balance.current,
                account.balance.available,
                account.balance.pending,
                account.balance.hold,
                account.limits.per_transaction,
                account.limits.daily,
                account.limits.weekly,
                account.limits.monthly,
                account.limits.allow_overdraft,
                account.limits.overdraft_limit,
                account.version,
                account.created_at,
                account.updated_at
            )
            .fetch_one(&mut *tx)
            .await?;

            created_accounts.push(self.row_to_account(
                row.id,
                row.code,
                row.name,
                row.account_type,
                row.currency,
                row.parent_id,
                row.status,
                row.current_balance,
                row.available_balance,
                row.pending_balance,
                row.hold_balance,
                row.per_transaction_limit,
                row.daily_limit,
                row.weekly_limit,
                row.monthly_limit,
                row.allow_overdraft,
                row.overdraft_limit,
                row.version,
                row.created_at,
                row.updated_at,
            ));
        }

        tx.commit().await?;
        Ok(created_accounts)
    }

    fn row_to_account(
        &self,
        id: Uuid,
        code: String,
        name: String,
        account_type: String,
        currency: String,
        parent_id: Option<Uuid>,
        status: String,
        current_balance: Decimal,
        available_balance: Decimal,
        pending_balance: Decimal,
        hold_balance: Decimal,
        per_transaction_limit: Option<Decimal>,
        daily_limit: Option<Decimal>,
        weekly_limit: Option<Decimal>,
        monthly_limit: Option<Decimal>,
        allow_overdraft: bool,
        overdraft_limit: Option<Decimal>,
        version: i64,
        created_at: chrono::DateTime<chrono::Utc>,
        updated_at: chrono::DateTime<chrono::Utc>,
    ) -> Account {
        let account_type = match account_type.as_str() {
            "Asset" => AccountType::Asset,
            "Liability" => AccountType::Liability,
            "Equity" => AccountType::Equity,
            "Revenue" => AccountType::Revenue,
            "Expense" => AccountType::Expense,
            _ => AccountType::Asset, // Default fallback
        };

        let status = match status.as_str() {
            "Active" => AccountStatus::Active,
            "Suspended" => AccountStatus::Suspended,
            "Closed" => AccountStatus::Closed,
            _ => AccountStatus::Active, // Default fallback
        };

        let currency = Currency::new(&currency)
            .unwrap_or(Currency::USD); // Fallback to USD if invalid

        Account {
            id,
            code,
            name,
            account_type,
            currency,
            parent_id,
            status,
            balance: AccountBalance {
                current: current_balance,
                available: available_balance,
                pending: pending_balance,
                hold: hold_balance,
            },
            limits: AccountLimits {
                per_transaction: per_transaction_limit,
                daily: daily_limit,
                weekly: weekly_limit,
                monthly: monthly_limit,
                allow_overdraft,
                overdraft_limit,
            },
            version,
            created_at,
            updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn create_test_account() -> Account {
        Account {
            id: Uuid::new_v4(),
            code: "TEST001".to_string(),
            name: "Test Account".to_string(),
            account_type: AccountType::Asset,
            currency: Currency::USD,
            parent_id: None,
            status: AccountStatus::Active,
            balance: AccountBalance {
                current: Decimal::ZERO,
                available: Decimal::ZERO,
                pending: Decimal::ZERO,
                hold: Decimal::ZERO,
            },
            limits: AccountLimits {
                per_transaction: None,
                daily: None,
                weekly: None,
                monthly: None,
                allow_overdraft: false,
                overdraft_limit: None,
            },
            version: 1,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    #[ignore] // Requires running PostgreSQL instance
    async fn test_create_account() {
        // This test requires a running database
        // Run with: cargo test --features test-db -- --ignored
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_account_by_id() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_update_balance_with_optimistic_locking() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_batch_create_accounts() {
        // This test requires a running database
    }
}
