use super::account::AccountRepository;
use crate::error::DatabaseError;
use crate::pool::{create_pool, PoolConfig};
use domain::account::{Account, AccountBalance, AccountLimits, AccountStatus, AccountType};
use domain::currency::Currency;
use proptest::prelude::*;
use rust_decimal::Decimal;
use std::sync::Arc;

use uuid::Uuid;

/// **Feature: core-banking-ledger, Property 6: Optimistic Lock Conflict Detection**
/// 
/// For any two concurrent updates to the same account with the same initial version,
/// exactly one succeeds and one fails with a version conflict error.
#[cfg(test)]
mod optimistic_lock_tests {
    use super::*;

    fn arbitrary_balance() -> impl Strategy<Value = AccountBalance> {
        (0i64..1_000_000i64, 0i64..1_000_000i64, 0i64..100_000i64, 0i64..100_000i64)
            .prop_map(|(current, available, pending, hold)| AccountBalance {
                current: Decimal::new(current, 2),
                available: Decimal::new(available, 2),
                pending: Decimal::new(pending, 2),
                hold: Decimal::new(hold, 2),
            })
    }

    fn create_test_account(id: Uuid, version: i64) -> Account {
        Account {
            id,
            code: format!("TEST{}", id.as_u128() % 1000000),
            name: "Test Account".to_string(),
            account_type: AccountType::Asset,
            currency: Currency::USD,
            parent_id: None,
            status: AccountStatus::Active,
            balance: AccountBalance {
                current: Decimal::new(100000, 2),
                available: Decimal::new(100000, 2),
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
            version,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100))]

        /// **Feature: core-banking-ledger, Property 6: Optimistic Lock Conflict Detection**
        #[test]
        #[ignore] // Requires running PostgreSQL instance
        fn prop_optimistic_lock_conflict_detection(
            balance1 in arbitrary_balance(),
            balance2 in arbitrary_balance()
        ) {
            // This test requires a running database
            // To run: docker-compose up -d postgres && cargo test --package database -- --ignored
            
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                // Setup: Create database pool
                let config = PoolConfig::default();
                let pool = create_pool(config).await.expect("Failed to create pool");
                let repo = Arc::new(AccountRepository::new(pool.clone()));
                
                // Create an account with version 1
                let account_id = Uuid::new_v4();
                let account = create_test_account(account_id, 1);
                repo.create_account(&account).await.expect("Failed to create account");
                
                // Simulate two concurrent updates with the same expected version
                let repo1 = Arc::clone(&repo);
                let repo2 = Arc::clone(&repo);
                let balance1_clone = balance1.clone();
                let balance2_clone = balance2.clone();
                
                let handle1 = tokio::spawn(async move {
                    repo1.update_balance(account_id, 1, balance1_clone).await
                });
                
                let handle2 = tokio::spawn(async move {
                    repo2.update_balance(account_id, 1, balance2_clone).await
                });
                
                let result1 = handle1.await.unwrap();
                let result2 = handle2.await.unwrap();
                
                // Property: Exactly one should succeed, one should fail with version conflict
                let success_count = [&result1, &result2].iter().filter(|r| r.is_ok()).count();
                let conflict_count = [&result1, &result2].iter().filter(|r| {
                    matches!(r, Err(DatabaseError::VersionConflict { .. }))
                }).count();
                
                prop_assert_eq!(success_count, 1, "Exactly one update should succeed");
                prop_assert_eq!(conflict_count, 1, "Exactly one update should fail with version conflict");
                
                // Verify the successful update has version 2
                let final_account = repo.get_account_by_id(account_id).await.expect("Failed to get account");
                prop_assert_eq!(final_account.version, 2, "Version should be incremented to 2");
                
                // Cleanup
                sqlx::query!("DELETE FROM accounts WHERE id = $1", account_id)
                    .execute(&pool)
                    .await
                    .expect("Failed to cleanup");
                
                Ok(())
            })?;
        }
    }

    #[tokio::test]
    #[ignore] // Requires running PostgreSQL instance
    async fn test_optimistic_lock_sequential_updates() {
        // Setup
        let config = PoolConfig::default();
        let pool = create_pool(config).await.expect("Failed to create pool");
        let repo = AccountRepository::new(pool.clone());
        
        // Create an account
        let account_id = Uuid::new_v4();
        let account = create_test_account(account_id, 1);
        repo.create_account(&account).await.expect("Failed to create account");
        
        // First update with correct version
        let new_balance1 = AccountBalance {
            current: Decimal::new(90000, 2),
            available: Decimal::new(90000, 2),
            pending: Decimal::ZERO,
            hold: Decimal::ZERO,
        };
        let result1 = repo.update_balance(account_id, 1, new_balance1).await;
        assert!(result1.is_ok(), "First update should succeed");
        assert_eq!(result1.unwrap().version, 2);
        
        // Second update with correct version
        let new_balance2 = AccountBalance {
            current: Decimal::new(80000, 2),
            available: Decimal::new(80000, 2),
            pending: Decimal::ZERO,
            hold: Decimal::ZERO,
        };
        let result2 = repo.update_balance(account_id, 2, new_balance2).await;
        assert!(result2.is_ok(), "Second update should succeed");
        assert_eq!(result2.unwrap().version, 3);
        
        // Third update with wrong version (should fail)
        let new_balance3 = AccountBalance {
            current: Decimal::new(70000, 2),
            available: Decimal::new(70000, 2),
            pending: Decimal::ZERO,
            hold: Decimal::ZERO,
        };
        let result3 = repo.update_balance(account_id, 2, new_balance3).await;
        assert!(result3.is_err(), "Third update with stale version should fail");
        assert!(matches!(result3.unwrap_err(), DatabaseError::VersionConflict { expected: 2, actual: 3 }));
        
        // Cleanup
        sqlx::query!("DELETE FROM accounts WHERE id = $1", account_id)
            .execute(&pool)
            .await
            .expect("Failed to cleanup");
    }
}
