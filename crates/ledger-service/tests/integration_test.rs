//! Integration tests for end-to-end transaction flows
//!
//! These tests verify:
//! - Complete transaction creation flow
//! - Idempotency handling
//! - Concurrent transaction processing
//!
//! Requirements: 1.1, 4.1, 3.3

use chrono::Utc;
use database::pool::{create_pool, PoolConfig};
use database::repositories::{AccountRepository, AuditRepository, TransactionRepository};
use domain::account::{Account, AccountBalance, AccountLimits, AccountStatus, AccountType};
use domain::currency::Currency;
use domain::transaction::{EntryType, JournalEntry};
use ledger_service::{CreateTransactionRequest, LedgerService, LedgerServiceTrait};
use lock_service::{IdempotencyManager, LockManager, RedisPool, RedisPoolConfig};
use rust_decimal::Decimal;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// Helper function to create a test account
async fn create_test_account(
    repo: &AccountRepository,
    account_type: AccountType,
    initial_balance: Decimal,
) -> Account {
    let account = Account {
        id: Uuid::new_v4(),
        code: format!("TEST-{}", Uuid::new_v4().as_u128() % 1000000),
        name: format!("Test {} Account", format!("{:?}", account_type)),
        account_type,
        currency: Currency::USD,
        parent_id: None,
        status: AccountStatus::Active,
        balance: AccountBalance {
            current: initial_balance,
            available: initial_balance,
            pending: Decimal::ZERO,
            hold: Decimal::ZERO,
        },
        limits: AccountLimits {
            per_transaction: Some(Decimal::new(1_000_000, 2)), // $10,000
            daily: Some(Decimal::new(10_000_000, 2)),          // $100,000
            weekly: None,
            monthly: None,
            allow_overdraft: false,
            overdraft_limit: None,
        },
        version: 1,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };

    repo.create_account(&account)
        .await
        .expect("Failed to create test account");

    account
}

/// Helper function to setup test environment
async fn setup_test_environment() -> (
    LedgerService,
    AccountRepository,
    TransactionRepository,
    AuditRepository,
    sqlx::PgPool,
) {
    // Create database pool
    let db_config = PoolConfig::default();
    let pool = create_pool(db_config)
        .await
        .expect("Failed to create database pool");

    // Create repositories
    let account_repo = AccountRepository::new(pool.clone());
    let transaction_repo = TransactionRepository::new(pool.clone());
    let audit_repo = AuditRepository::new(pool.clone());

    // Create Redis pool for locking and idempotency
    let redis_config = RedisPoolConfig::default();
    let redis_pool = RedisPool::new(redis_config)
        .await
        .expect("Failed to create Redis pool");

    // Create lock manager and idempotency manager
    let lock_manager = LockManager::new(redis_pool.clone());
    let idempotency_manager = IdempotencyManager::new(redis_pool, Duration::from_secs(86400));

    // Create ledger service with new repositories
    let ledger_service = LedgerService::new(
        AccountRepository::new(pool.clone()),
        TransactionRepository::new(pool.clone()),
        AuditRepository::new(pool.clone()),
        lock_manager,
        idempotency_manager,
    );

    (
        ledger_service,
        account_repo,
        transaction_repo,
        audit_repo,
        pool,
    )
}

/// Helper function to cleanup test data
async fn cleanup_test_data(pool: &sqlx::PgPool, account_ids: &[Uuid]) {
    for account_id in account_ids {
        let _ = sqlx::query("DELETE FROM accounts WHERE id = $1")
            .bind(account_id)
            .execute(pool)
            .await;
    }
}

#[tokio::test]
#[ignore] // Requires PostgreSQL and Redis
async fn test_complete_transaction_creation_flow() {
    // Setup
    let (ledger_service, account_repo, transaction_repo, _, pool) =
        setup_test_environment().await;

    // Create test accounts
    let debit_account = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2), // $1,000.00
    )
    .await;

    let credit_account = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(50_000, 2), // $500.00
    )
    .await;

    // Create transaction request
    let idempotency_key = format!("test-{}", Uuid::new_v4());
    let transfer_amount = Decimal::new(25_000, 2); // $250.00

    let request = CreateTransactionRequest {
        idempotency_key: idempotency_key.clone(),
        entries: vec![
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: debit_account.id,
                entry_type: EntryType::Debit,
                amount: transfer_amount,
                currency: Currency::USD,
                description: Some("Test transfer - debit".to_string()),
                sequence: 0,
            },
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: credit_account.id,
                entry_type: EntryType::Credit,
                amount: transfer_amount,
                currency: Currency::USD,
                description: Some("Test transfer - credit".to_string()),
                sequence: 1,
            },
        ],
        reference: Some("TEST-001".to_string()),
        tags: vec!["integration-test".to_string()],
        source_system: "test-system".to_string(),
        actor_id: "test-actor".to_string(),
    };

    // Execute transaction
    let result = ledger_service.create_transaction(request).await;
    assert!(result.is_ok(), "Transaction creation should succeed");

    let transaction = result.unwrap();

    // Verify transaction was created
    assert_eq!(transaction.idempotency_key, idempotency_key);
    assert_eq!(transaction.entries.len(), 2);
    assert_eq!(
        transaction.status,
        domain::transaction::TransactionStatus::Committed
    );
    assert!(transaction.committed_at.is_some());

    // Verify transaction can be retrieved
    let retrieved_tx = transaction_repo
        .get_transaction_by_id(transaction.id)
        .await
        .expect("Should retrieve transaction");
    assert_eq!(retrieved_tx.id, transaction.id);

    // Verify account balances were updated
    let updated_debit_account = account_repo
        .get_account_by_id(debit_account.id)
        .await
        .expect("Should retrieve debit account");
    assert_eq!(
        updated_debit_account.balance.current,
        Decimal::new(125_000, 2), // $1,000 + $250 = $1,250
        "Debit account balance should increase"
    );

    let updated_credit_account = account_repo
        .get_account_by_id(credit_account.id)
        .await
        .expect("Should retrieve credit account");
    assert_eq!(
        updated_credit_account.balance.current,
        Decimal::new(75_000, 2), // $500 + $250 = $750
        "Credit account balance should increase"
    );

    // Verify account versions were incremented
    assert_eq!(
        updated_debit_account.version, 2,
        "Debit account version should be incremented"
    );
    assert_eq!(
        updated_credit_account.version, 2,
        "Credit account version should be incremented"
    );

    // Cleanup
    cleanup_test_data(&pool, &[debit_account.id, credit_account.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL and Redis
async fn test_idempotency_handling() {
    // Setup
    let (ledger_service, account_repo, _, _, pool) = setup_test_environment().await;

    // Create test accounts
    let debit_account = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2),
    )
    .await;

    let credit_account = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(50_000, 2),
    )
    .await;

    // Create transaction request with specific idempotency key
    let idempotency_key = format!("idempotency-test-{}", Uuid::new_v4());
    let transfer_amount = Decimal::new(10_000, 2); // $100.00

    let request = CreateTransactionRequest {
        idempotency_key: idempotency_key.clone(),
        entries: vec![
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: debit_account.id,
                entry_type: EntryType::Debit,
                amount: transfer_amount,
                currency: Currency::USD,
                description: Some("Idempotency test - debit".to_string()),
                sequence: 0,
            },
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: credit_account.id,
                entry_type: EntryType::Credit,
                amount: transfer_amount,
                currency: Currency::USD,
                description: Some("Idempotency test - credit".to_string()),
                sequence: 1,
            },
        ],
        reference: Some("IDEMPOTENCY-TEST-001".to_string()),
        tags: vec!["idempotency-test".to_string()],
        source_system: "test-system".to_string(),
        actor_id: "test-actor".to_string(),
    };

    // Execute transaction first time
    let result1 = ledger_service
        .create_transaction(request.clone())
        .await
        .expect("First transaction should succeed");

    // Execute transaction second time with same idempotency key
    let result2 = ledger_service
        .create_transaction(request.clone())
        .await
        .expect("Second transaction should return cached result");

    // Verify both results are identical
    assert_eq!(
        result1.id, result2.id,
        "Both transactions should have the same ID"
    );
    assert_eq!(
        result1.idempotency_key, result2.idempotency_key,
        "Both transactions should have the same idempotency key"
    );

    // Verify account balances were only updated once
    let final_debit_account = account_repo
        .get_account_by_id(debit_account.id)
        .await
        .expect("Should retrieve debit account");
    assert_eq!(
        final_debit_account.balance.current,
        Decimal::new(110_000, 2), // $1,000 + $100 = $1,100 (only once)
        "Debit account should only be updated once"
    );

    let final_credit_account = account_repo
        .get_account_by_id(credit_account.id)
        .await
        .expect("Should retrieve credit account");
    assert_eq!(
        final_credit_account.balance.current,
        Decimal::new(60_000, 2), // $500 + $100 = $600 (only once)
        "Credit account should only be updated once"
    );

    // Verify version was only incremented once
    assert_eq!(
        final_debit_account.version, 2,
        "Version should only be incremented once"
    );

    // Cleanup
    cleanup_test_data(&pool, &[debit_account.id, credit_account.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL and Redis
async fn test_concurrent_transaction_processing() {
    // Setup
    let (ledger_service, account_repo, _, _, pool) = setup_test_environment().await;
    let ledger_service: Arc<dyn LedgerServiceTrait> = Arc::new(ledger_service);

    // Create a shared account that will be accessed concurrently
    let shared_account = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(1_000_000, 2), // $10,000.00
    )
    .await;

    // Create multiple counterparty accounts
    let mut counterparty_accounts = Vec::new();
    for _ in 0..5 {
        let account = create_test_account(
            &account_repo,
            AccountType::Liability,
            Decimal::new(0, 2),
        )
        .await;
        counterparty_accounts.push(account);
    }

    // Create concurrent transactions
    let mut handles = Vec::new();
    let transfer_amount = Decimal::new(10_000, 2); // $100.00 each

    for (i, counterparty) in counterparty_accounts.iter().enumerate() {
        let service: Arc<dyn LedgerServiceTrait> = Arc::clone(&ledger_service);
        let shared_id = shared_account.id;
        let counterparty_id = counterparty.id;

        let handle = tokio::spawn(async move {
            let request = CreateTransactionRequest {
                idempotency_key: format!("concurrent-test-{}-{}", i, Uuid::new_v4()),
                entries: vec![
                    JournalEntry {
                        id: Uuid::new_v4(),
                        account_id: shared_id,
                        entry_type: EntryType::Debit,
                        amount: transfer_amount,
                        currency: Currency::USD,
                        description: Some(format!("Concurrent test {} - debit", i)),
                        sequence: 0,
                    },
                    JournalEntry {
                        id: Uuid::new_v4(),
                        account_id: counterparty_id,
                        entry_type: EntryType::Credit,
                        amount: transfer_amount,
                        currency: Currency::USD,
                        description: Some(format!("Concurrent test {} - credit", i)),
                        sequence: 1,
                    },
                ],
                reference: Some(format!("CONCURRENT-TEST-{}", i)),
                tags: vec!["concurrent-test".to_string()],
                source_system: "test-system".to_string(),
                actor_id: format!("test-actor-{}", i),
            };

            service.create_transaction(request).await
        });

        handles.push(handle);
    }

    // Wait for all transactions to complete
    let mut successful_transactions = 0;
    for handle in handles {
        let result = handle.await.expect("Task should complete");
        if result.is_ok() {
            successful_transactions += 1;
        }
    }

    // Verify all transactions succeeded
    assert_eq!(
        successful_transactions, 5,
        "All concurrent transactions should succeed"
    );

    // Verify final balance of shared account
    let final_shared_account = account_repo
        .get_account_by_id(shared_account.id)
        .await
        .expect("Should retrieve shared account");

    let expected_balance = Decimal::new(1_000_000, 2) + (transfer_amount * Decimal::from(5));
    assert_eq!(
        final_shared_account.balance.current, expected_balance,
        "Shared account balance should reflect all transactions"
    );

    // Verify each counterparty account received the correct amount
    for counterparty in &counterparty_accounts {
        let final_counterparty = account_repo
            .get_account_by_id(counterparty.id)
            .await
            .expect("Should retrieve counterparty account");
        assert_eq!(
            final_counterparty.balance.current, transfer_amount,
            "Each counterparty should have received the transfer amount"
        );
    }

    // Cleanup
    let mut all_account_ids = vec![shared_account.id];
    all_account_ids.extend(counterparty_accounts.iter().map(|a| a.id));
    cleanup_test_data(&pool, &all_account_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL and Redis
async fn test_transaction_validation_failures() {
    // Setup
    let (ledger_service, account_repo, _, _, pool) = setup_test_environment().await;

    // Create test accounts
    let account1 = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2),
    )
    .await;

    let account2 = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(50_000, 2),
    )
    .await;

    // Test 1: Unbalanced transaction
    let unbalanced_request = CreateTransactionRequest {
        idempotency_key: format!("unbalanced-{}", Uuid::new_v4()),
        entries: vec![
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: account1.id,
                entry_type: EntryType::Debit,
                amount: Decimal::new(10_000, 2), // $100.00
                currency: Currency::USD,
                description: Some("Unbalanced debit".to_string()),
                sequence: 0,
            },
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: account2.id,
                entry_type: EntryType::Credit,
                amount: Decimal::new(15_000, 2), // $150.00 - doesn't match!
                currency: Currency::USD,
                description: Some("Unbalanced credit".to_string()),
                sequence: 1,
            },
        ],
        reference: Some("UNBALANCED-TEST".to_string()),
        tags: vec!["validation-test".to_string()],
        source_system: "test-system".to_string(),
        actor_id: "test-actor".to_string(),
    };

    let result = ledger_service.create_transaction(unbalanced_request).await;
    assert!(
        result.is_err(),
        "Unbalanced transaction should be rejected"
    );
    assert!(
        result.unwrap_err().to_string().contains("validation"),
        "Error should mention validation failure"
    );

    // Test 2: Non-existent account
    let nonexistent_account_request = CreateTransactionRequest {
        idempotency_key: format!("nonexistent-{}", Uuid::new_v4()),
        entries: vec![
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: Uuid::new_v4(), // Random UUID that doesn't exist
                entry_type: EntryType::Debit,
                amount: Decimal::new(10_000, 2),
                currency: Currency::USD,
                description: Some("Nonexistent account debit".to_string()),
                sequence: 0,
            },
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: account2.id,
                entry_type: EntryType::Credit,
                amount: Decimal::new(10_000, 2),
                currency: Currency::USD,
                description: Some("Valid credit".to_string()),
                sequence: 1,
            },
        ],
        reference: Some("NONEXISTENT-TEST".to_string()),
        tags: vec!["validation-test".to_string()],
        source_system: "test-system".to_string(),
        actor_id: "test-actor".to_string(),
    };

    let result = ledger_service
        .create_transaction(nonexistent_account_request)
        .await;
    assert!(
        result.is_err(),
        "Transaction with non-existent account should be rejected"
    );

    // Cleanup
    cleanup_test_data(&pool, &[account1.id, account2.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL and Redis
async fn test_insufficient_funds_rejection() {
    // Setup
    let (ledger_service, account_repo, _, _, pool) = setup_test_environment().await;

    // Create account with limited balance
    let low_balance_account = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(5_000, 2), // Only $50.00
    )
    .await;

    let credit_account = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(0, 2),
    )
    .await;

    // Try to debit more than available
    let excessive_debit_request = CreateTransactionRequest {
        idempotency_key: format!("insufficient-{}", Uuid::new_v4()),
        entries: vec![
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: credit_account.id, // Credit first (increases balance)
                entry_type: EntryType::Credit,
                amount: Decimal::new(10_000, 2), // $100.00
                currency: Currency::USD,
                description: Some("Credit entry".to_string()),
                sequence: 0,
            },
            JournalEntry {
                id: Uuid::new_v4(),
                account_id: low_balance_account.id,
                entry_type: EntryType::Debit,
                amount: Decimal::new(10_000, 2), // $100.00 - more than available!
                currency: Currency::USD,
                description: Some("Excessive debit".to_string()),
                sequence: 1,
            },
        ],
        reference: Some("INSUFFICIENT-FUNDS-TEST".to_string()),
        tags: vec!["validation-test".to_string()],
        source_system: "test-system".to_string(),
        actor_id: "test-actor".to_string(),
    };

    let result = ledger_service
        .create_transaction(excessive_debit_request)
        .await;
    assert!(
        result.is_err(),
        "Transaction exceeding available balance should be rejected"
    );

    // Verify account balance unchanged
    let final_account = account_repo
        .get_account_by_id(low_balance_account.id)
        .await
        .expect("Should retrieve account");
    assert_eq!(
        final_account.balance.current,
        Decimal::new(5_000, 2),
        "Account balance should remain unchanged after rejection"
    );

    // Cleanup
    cleanup_test_data(&pool, &[low_balance_account.id, credit_account.id]).await;
}
