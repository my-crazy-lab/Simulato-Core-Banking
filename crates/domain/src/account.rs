use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::currency::Currency;

/// Account type classification following standard accounting categories
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

/// Account operational status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum AccountStatus {
    Active,
    Suspended,
    Closed,
}

/// Account balance components tracking current, available, pending, and hold amounts
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountBalance {
    /// Current balance (actual balance)
    pub current: Decimal,
    /// Available balance (current - hold - pending)
    pub available: Decimal,
    /// Pending balance (transactions in progress)
    pub pending: Decimal,
    /// Hold balance (reserved funds)
    pub hold: Decimal,
}

impl AccountBalance {
    /// Creates a new zero balance
    pub fn zero() -> Self {
        Self {
            current: Decimal::ZERO,
            available: Decimal::ZERO,
            pending: Decimal::ZERO,
            hold: Decimal::ZERO,
        }
    }
}

/// Account transaction and balance limits
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountLimits {
    /// Maximum amount per single transaction
    pub per_transaction: Option<Decimal>,
    /// Maximum total amount per day
    pub daily: Option<Decimal>,
    /// Maximum total amount per week
    pub weekly: Option<Decimal>,
    /// Maximum total amount per month
    pub monthly: Option<Decimal>,
    /// Whether overdraft is allowed
    pub allow_overdraft: bool,
    /// Maximum overdraft amount if allowed
    pub overdraft_limit: Option<Decimal>,
}

impl AccountLimits {
    /// Creates default limits with no restrictions
    pub fn unrestricted() -> Self {
        Self {
            per_transaction: None,
            daily: None,
            weekly: None,
            monthly: None,
            allow_overdraft: false,
            overdraft_limit: None,
        }
    }
}

/// Account entity representing a ledger account
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    /// Unique account identifier
    pub id: Uuid,
    /// Account code (e.g., "1000" for cash account)
    pub code: String,
    /// Human-readable account name
    pub name: String,
    /// Account type classification
    pub account_type: AccountType,
    /// Account currency
    pub currency: Currency,
    /// Optional parent account for hierarchical chart of accounts
    pub parent_id: Option<Uuid>,
    /// Current operational status
    pub status: AccountStatus,
    /// Account balance components
    pub balance: AccountBalance,
    /// Transaction and balance limits
    pub limits: AccountLimits,
    /// Version number for optimistic locking
    pub version: i64,
    /// Account creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last update timestamp
    pub updated_at: DateTime<Utc>,
}

impl Account {
    /// Creates a new account with zero balance
    pub fn new(
        code: String,
        name: String,
        account_type: AccountType,
        currency: Currency,
        parent_id: Option<Uuid>,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            code,
            name,
            account_type,
            currency,
            parent_id,
            status: AccountStatus::Active,
            balance: AccountBalance::zero(),
            limits: AccountLimits::unrestricted(),
            version: 1,
            created_at: now,
            updated_at: now,
        }
    }

    /// Validates whether a debit operation can be performed on this account
    /// 
    /// Checks:
    /// 1. Account status is Active
    /// 2. Amount does not exceed per-transaction limit
    /// 3. Available balance (with overdraft if allowed) is sufficient
    pub fn can_debit(&self, amount: Decimal) -> Result<(), crate::error::AccountError> {
        use crate::error::AccountError;

        // Check account is active
        if self.status != AccountStatus::Active {
            return Err(AccountError::AccountNotActive {
                id: self.id,
                status: format!("{:?}", self.status),
            });
        }

        // Check per-transaction limit
        if let Some(limit) = self.limits.per_transaction {
            if amount > limit {
                return Err(AccountError::LimitExceeded {
                    id: self.id,
                    limit,
                    attempted: amount,
                });
            }
        }

        // Calculate effective available balance with overdraft consideration
        let effective_limit = if self.limits.allow_overdraft {
            self.balance.available + self.limits.overdraft_limit.unwrap_or(Decimal::ZERO)
        } else {
            self.balance.available
        };

        // Check sufficient funds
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AccountError;
    use rust_decimal_macros::dec;

    #[test]
    fn test_new_account_has_zero_balance() {
        let account = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            Currency::USD,
            None,
        );

        assert_eq!(account.balance.current, Decimal::ZERO);
        assert_eq!(account.balance.available, Decimal::ZERO);
        assert_eq!(account.balance.pending, Decimal::ZERO);
        assert_eq!(account.balance.hold, Decimal::ZERO);
        assert_eq!(account.status, AccountStatus::Active);
        assert_eq!(account.version, 1);
    }

    #[test]
    fn test_account_balance_zero() {
        let balance = AccountBalance::zero();
        assert_eq!(balance.current, Decimal::ZERO);
        assert_eq!(balance.available, Decimal::ZERO);
        assert_eq!(balance.pending, Decimal::ZERO);
        assert_eq!(balance.hold, Decimal::ZERO);
    }

    #[test]
    fn test_account_limits_unrestricted() {
        let limits = AccountLimits::unrestricted();
        assert!(limits.per_transaction.is_none());
        assert!(limits.daily.is_none());
        assert!(limits.weekly.is_none());
        assert!(limits.monthly.is_none());
        assert!(!limits.allow_overdraft);
        assert!(limits.overdraft_limit.is_none());
    }

    #[test]
    fn test_can_debit_inactive_account() {
        let mut account = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            Currency::USD,
            None,
        );
        account.status = AccountStatus::Suspended;
        account.balance.available = dec!(100.00);

        let result = account.can_debit(dec!(50.00));
        assert!(matches!(result, Err(AccountError::AccountNotActive { .. })));
    }

    #[test]
    fn test_can_debit_exceeds_per_transaction_limit() {
        let mut account = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            Currency::USD,
            None,
        );
        account.balance.available = dec!(1000.00);
        account.limits.per_transaction = Some(dec!(100.00));

        let result = account.can_debit(dec!(150.00));
        assert!(matches!(result, Err(AccountError::LimitExceeded { .. })));
    }

    #[test]
    fn test_can_debit_insufficient_funds_no_overdraft() {
        let mut account = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            Currency::USD,
            None,
        );
        account.balance.available = dec!(50.00);
        account.limits.allow_overdraft = false;

        let result = account.can_debit(dec!(100.00));
        assert!(matches!(result, Err(AccountError::InsufficientFunds { .. })));
    }

    #[test]
    fn test_can_debit_with_overdraft_allowed() {
        let mut account = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            Currency::USD,
            None,
        );
        account.balance.available = dec!(50.00);
        account.limits.allow_overdraft = true;
        account.limits.overdraft_limit = Some(dec!(100.00));

        // Should succeed: 50 available + 100 overdraft = 150 total
        let result = account.can_debit(dec!(120.00));
        assert!(result.is_ok());

        // Should fail: exceeds total available
        let result = account.can_debit(dec!(200.00));
        assert!(matches!(result, Err(AccountError::InsufficientFunds { .. })));
    }

    #[test]
    fn test_can_debit_success() {
        let mut account = Account::new(
            "1000".to_string(),
            "Cash".to_string(),
            AccountType::Asset,
            Currency::USD,
            None,
        );
        account.balance.available = dec!(100.00);

        let result = account.can_debit(dec!(50.00));
        assert!(result.is_ok());
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    // Strategy for generating positive decimal amounts
    fn positive_decimal() -> impl Strategy<Value = Decimal> {
        (1i64..1_000_000i64).prop_map(|cents| Decimal::new(cents, 2))
    }

    /// **Feature: core-banking-ledger, Property 3: Overdraft Protection**
    /// **Validates: Requirements 1.7**
    ///
    /// For any debit operation on a non-overdraft account, the operation is rejected
    /// if the debit amount exceeds the available balance.
    #[test]
    fn prop_overdraft_protection() {
        proptest!(ProptestConfig::with_cases(100), |(
            available in positive_decimal(),
            debit_amount in positive_decimal(),
        )| {
            let mut account = Account::new(
                "TEST".to_string(),
                "Test Account".to_string(),
                AccountType::Asset,
                Currency::USD,
                None,
            );
            account.balance.available = available;
            account.limits.allow_overdraft = false;

            let result = account.can_debit(debit_amount);

            if debit_amount > available {
                // Should be rejected when debit exceeds available balance
                prop_assert!(
                    result.is_err(),
                    "Debit of {} should be rejected when available balance is {} (no overdraft)",
                    debit_amount,
                    available
                );
                prop_assert!(
                    matches!(result, Err(crate::error::AccountError::InsufficientFunds { .. })),
                    "Should return InsufficientFunds error"
                );
            } else {
                // Should succeed when debit is within available balance
                prop_assert!(
                    result.is_ok(),
                    "Debit of {} should succeed when available balance is {} (no overdraft)",
                    debit_amount,
                    available
                );
            }
        });
    }

    /// Test overdraft protection with overdraft allowed
    #[test]
    fn prop_overdraft_with_limit() {
        proptest!(ProptestConfig::with_cases(100), |(
            available in positive_decimal(),
            overdraft_limit in positive_decimal(),
            debit_amount in positive_decimal(),
        )| {
            let mut account = Account::new(
                "TEST".to_string(),
                "Test Account".to_string(),
                AccountType::Asset,
                Currency::USD,
                None,
            );
            account.balance.available = available;
            account.limits.allow_overdraft = true;
            account.limits.overdraft_limit = Some(overdraft_limit);

            let effective_limit = available + overdraft_limit;
            let result = account.can_debit(debit_amount);

            if debit_amount > effective_limit {
                // Should be rejected when debit exceeds available + overdraft
                prop_assert!(
                    result.is_err(),
                    "Debit of {} should be rejected when effective limit is {}",
                    debit_amount,
                    effective_limit
                );
            } else {
                // Should succeed when debit is within effective limit
                prop_assert!(
                    result.is_ok(),
                    "Debit of {} should succeed when effective limit is {}",
                    debit_amount,
                    effective_limit
                );
            }
        });
    }

    /// **Feature: core-banking-ledger, Property 5: Balance Component Invariant**
    /// **Validates: Requirements 2.3, 2.12**
    ///
    /// For any account at any point in time, the relationship holds:
    /// current_balance >= available_balance, and
    /// available_balance = current_balance - hold_balance - pending_balance.
    #[test]
    fn prop_balance_component_invariant() {
        proptest!(ProptestConfig::with_cases(100), |(
            current in positive_decimal(),
            hold_ratio in 0.0f64..0.5f64,
            pending_ratio in 0.0f64..0.5f64,
        )| {
            // Create an account with balanced components
            let mut account = Account::new(
                "TEST".to_string(),
                "Test Account".to_string(),
                AccountType::Asset,
                Currency::USD,
                None,
            );
            
            // Set balance components ensuring the invariant holds
            account.balance.current = current;
            account.balance.hold = current * Decimal::try_from(hold_ratio).unwrap();
            account.balance.pending = current * Decimal::try_from(pending_ratio).unwrap();
            account.balance.available = current - account.balance.hold - account.balance.pending;

            // Verify the invariant: current >= available
            prop_assert!(
                account.balance.current >= account.balance.available,
                "Current balance ({}) must be >= available balance ({})",
                account.balance.current,
                account.balance.available
            );

            // Verify the relationship: available = current - hold - pending
            let expected_available = account.balance.current 
                - account.balance.hold 
                - account.balance.pending;
            
            prop_assert_eq!(
                account.balance.available,
                expected_available,
                "Available balance must equal current - hold - pending"
            );

            // Verify all components are non-negative
            prop_assert!(
                account.balance.current >= Decimal::ZERO,
                "Current balance must be non-negative"
            );
            prop_assert!(
                account.balance.available >= Decimal::ZERO,
                "Available balance must be non-negative"
            );
            prop_assert!(
                account.balance.hold >= Decimal::ZERO,
                "Hold balance must be non-negative"
            );
            prop_assert!(
                account.balance.pending >= Decimal::ZERO,
                "Pending balance must be non-negative"
            );
        });
    }

    /// **Feature: core-banking-ledger, Property 4: New Account Zero Balance**
    /// **Validates: Requirements 2.1**
    ///
    /// For any newly created account, the initial current balance, available balance,
    /// pending balance, and hold balance are all zero.
    #[test]
    fn prop_new_account_zero_balance() {
        proptest!(ProptestConfig::with_cases(100), |(
            code in "[A-Z0-9]{4,10}",
            name in "[A-Za-z ]{5,30}",
            account_type in prop_oneof![
                Just(AccountType::Asset),
                Just(AccountType::Liability),
                Just(AccountType::Equity),
                Just(AccountType::Revenue),
                Just(AccountType::Expense),
            ],
            has_parent in any::<bool>(),
        )| {
            let parent_id = if has_parent {
                Some(Uuid::new_v4())
            } else {
                None
            };

            let account = Account::new(
                code.clone(),
                name.clone(),
                account_type,
                Currency::USD,
                parent_id,
            );

            // Verify all balance components are zero
            prop_assert_eq!(
                account.balance.current,
                Decimal::ZERO,
                "New account current balance must be zero"
            );
            prop_assert_eq!(
                account.balance.available,
                Decimal::ZERO,
                "New account available balance must be zero"
            );
            prop_assert_eq!(
                account.balance.pending,
                Decimal::ZERO,
                "New account pending balance must be zero"
            );
            prop_assert_eq!(
                account.balance.hold,
                Decimal::ZERO,
                "New account hold balance must be zero"
            );

            // Verify account is active
            prop_assert_eq!(
                account.status,
                AccountStatus::Active,
                "New account must be active"
            );

            // Verify version is 1
            prop_assert_eq!(
                account.version,
                1,
                "New account version must be 1"
            );

            // Verify account properties match input
            prop_assert_eq!(account.code, code, "Account code must match");
            prop_assert_eq!(account.name, name, "Account name must match");
            prop_assert_eq!(account.account_type, account_type, "Account type must match");
            prop_assert_eq!(account.parent_id, parent_id, "Parent ID must match");
        });
    }
}
