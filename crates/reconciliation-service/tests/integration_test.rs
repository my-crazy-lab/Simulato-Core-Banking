//! Integration tests for reconciliation service
//!
//! These tests verify:
//! - Trial balance calculation
//! - Discrepancy detection
//!
//! Requirements: 6.10

use database::pool::{create_pool, PoolConfig};
use database::repositories::account::AccountRepository;
use domain::account::{Account, AccountBalance, AccountLimits, AccountStatus, AccountType};
use domain::currency::Currency;
use domain::reconciliation::{ReconciliationType, ReconciliationStatus};
use reconciliation_service::{ReconciliationService, ReconciliationServiceImpl};
use rust_decimal::Decimal;
use uuid::Uuid;

/// Helper function to create a test account
async fn create_test_account(
    repo: &AccountRepository,
    account_type: AccountType,
    balance: Decimal,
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
            current: balance,
            available: balance,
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
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };

    repo.create_account(&account)
        .await
        .expect("Failed to create test account");

    account
}

/// Helper function to setup test environment
async fn setup_test_environment() -> (ReconciliationServiceImpl, AccountRepository, sqlx::PgPool) {
    // Create database pool
    let db_config = PoolConfig::default();
    let pool = create_pool(db_config)
        .await
        .expect("Failed to create database pool");

    // Create repository
    let account_repo = AccountRepository::new(pool.clone());

    // Create reconciliation service
    let recon_service = ReconciliationServiceImpl::new(pool.clone());

    (recon_service, account_repo, pool)
}

/// Helper function to cleanup test data
async fn cleanup_test_data(pool: &sqlx::PgPool, account_ids: &[Uuid], batch_ids: &[Uuid]) {
    // Clean up accounts
    for account_id in account_ids {
        let _ = sqlx::query("DELETE FROM accounts WHERE id = $1")
            .bind(account_id)
            .execute(pool)
            .await;
    }

    // Clean up reconciliation batches and discrepancies
    for batch_id in batch_ids {
        let _ = sqlx::query("DELETE FROM discrepancies WHERE batch_id = $1")
            .bind(batch_id)
            .execute(pool)
            .await;

        let _ = sqlx::query("DELETE FROM reconciliation_batches WHERE id = $1")
            .bind(batch_id)
            .execute(pool)
            .await;
    }
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_trial_balance_calculation_balanced() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;

    let mut account_ids = Vec::new();

    // Create balanced accounts
    // Assets (debit balances): $1,000 + $500 = $1,500
    let asset1 = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2), // $1,000
    )
    .await;
    account_ids.push(asset1.id);

    let asset2 = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(50_000, 2), // $500
    )
    .await;
    account_ids.push(asset2.id);

    // Liabilities (credit balances): $800
    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(80_000, 2), // $800
    )
    .await;
    account_ids.push(liability.id);

    // Equity (credit balance): $700
    let equity = create_test_account(
        &account_repo,
        AccountType::Equity,
        Decimal::new(70_000, 2), // $700
    )
    .await;
    account_ids.push(equity.id);

    // Total debits: $1,500
    // Total credits: $1,500 ($800 + $700)
    // Should be balanced

    // Run trial balance
    let batch = recon_service
        .run_batch(ReconciliationType::TrialBalance)
        .await
        .expect("Failed to run trial balance");

    // Verify batch completed successfully
    assert_eq!(
        batch.status,
        ReconciliationStatus::Completed,
        "Trial balance should complete successfully"
    );
    assert_eq!(
        batch.summary.discrepancies, 0,
        "Should have no discrepancies for balanced accounts"
    );
    assert!(
        batch.summary.total_records > 0,
        "Should have processed records"
    );

    // Verify no discrepancies were created
    let discrepancies = recon_service
        .get_discrepancies(batch.id)
        .await
        .expect("Failed to get discrepancies");
    assert_eq!(
        discrepancies.len(),
        0,
        "Should have no discrepancies"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_trial_balance_calculation_imbalanced() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;

    let mut account_ids = Vec::new();

    // Create imbalanced accounts
    // Assets (debit balances): $2,000
    let asset = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(200_000, 2), // $2,000
    )
    .await;
    account_ids.push(asset.id);

    // Liabilities (credit balances): $1,500
    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(150_000, 2), // $1,500
    )
    .await;
    account_ids.push(liability.id);

    // Total debits: $2,000
    // Total credits: $1,500
    // Imbalance: $500

    // Run trial balance
    let batch = recon_service
        .run_batch(ReconciliationType::TrialBalance)
        .await
        .expect("Failed to run trial balance");

    // Verify batch completed with discrepancies
    assert_eq!(
        batch.status,
        ReconciliationStatus::CompletedWithDiscrepancies,
        "Trial balance should complete with discrepancies"
    );
    assert_eq!(
        batch.summary.discrepancies, 1,
        "Should have one discrepancy for imbalanced accounts"
    );

    // Verify discrepancy was created
    let discrepancies = recon_service
        .get_discrepancies(batch.id)
        .await
        .expect("Failed to get discrepancies");
    assert_eq!(
        discrepancies.len(),
        1,
        "Should have one discrepancy"
    );

    let discrepancy = &discrepancies[0];
    assert_eq!(
        discrepancy.discrepancy_type,
        domain::reconciliation::DiscrepancyType::BalanceMismatch,
        "Should be a balance mismatch"
    );
    assert_eq!(
        discrepancy.severity,
        domain::reconciliation::DiscrepancySeverity::Critical,
        "Trial balance imbalance should be critical"
    );
    assert!(
        discrepancy.amount_difference.is_some(),
        "Should have amount difference"
    );
    assert_eq!(
        discrepancy.amount_difference.unwrap(),
        Decimal::new(50_000, 2), // $500 difference
        "Amount difference should be $500"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_discrepancy_detection_and_resolution() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;

    let mut account_ids = Vec::new();

    // Create imbalanced accounts to generate a discrepancy
    let asset = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2),
    )
    .await;
    account_ids.push(asset.id);

    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(50_000, 2),
    )
    .await;
    account_ids.push(liability.id);

    // Run trial balance to create discrepancy
    let batch = recon_service
        .run_batch(ReconciliationType::TrialBalance)
        .await
        .expect("Failed to run trial balance");

    // Get discrepancies
    let discrepancies = recon_service
        .get_discrepancies(batch.id)
        .await
        .expect("Failed to get discrepancies");
    assert_eq!(discrepancies.len(), 1, "Should have one discrepancy");

    let discrepancy = &discrepancies[0];
    assert_eq!(
        discrepancy.status,
        domain::reconciliation::DiscrepancyStatus::Open,
        "Discrepancy should be open initially"
    );

    // Resolve the discrepancy
    let resolved = recon_service
        .resolve_discrepancy(
            discrepancy.id,
            "test-resolver".to_string(),
            "Manual adjustment made to correct imbalance".to_string(),
        )
        .await
        .expect("Failed to resolve discrepancy");

    // Verify resolution
    assert_eq!(
        resolved.status,
        domain::reconciliation::DiscrepancyStatus::Resolved,
        "Discrepancy should be resolved"
    );
    assert!(
        resolved.resolved_at.is_some(),
        "Should have resolution timestamp"
    );
    assert_eq!(
        resolved.resolved_by,
        Some("test-resolver".to_string()),
        "Should have resolver ID"
    );
    assert_eq!(
        resolved.resolution_notes,
        Some("Manual adjustment made to correct imbalance".to_string()),
        "Should have resolution notes"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_trial_balance_with_multiple_account_types() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;

    let mut account_ids = Vec::new();

    // Create accounts of all types
    // Assets (debit): $1,000 + $500 = $1,500
    let asset1 = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2),
    )
    .await;
    account_ids.push(asset1.id);

    let asset2 = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(50_000, 2),
    )
    .await;
    account_ids.push(asset2.id);

    // Expenses (debit): $300
    let expense = create_test_account(
        &account_repo,
        AccountType::Expense,
        Decimal::new(30_000, 2),
    )
    .await;
    account_ids.push(expense.id);

    // Liabilities (credit): $800
    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(80_000, 2),
    )
    .await;
    account_ids.push(liability.id);

    // Equity (credit): $600
    let equity = create_test_account(
        &account_repo,
        AccountType::Equity,
        Decimal::new(60_000, 2),
    )
    .await;
    account_ids.push(equity.id);

    // Revenue (credit): $400
    let revenue = create_test_account(
        &account_repo,
        AccountType::Revenue,
        Decimal::new(40_000, 2),
    )
    .await;
    account_ids.push(revenue.id);

    // Total debits: $1,800 ($1,500 + $300)
    // Total credits: $1,900 ($800 + $600 + $400)
    // Imbalance: $100

    // Run trial balance
    let batch = recon_service
        .run_batch(ReconciliationType::TrialBalance)
        .await
        .expect("Failed to run trial balance");

    // Verify batch completed with discrepancies
    assert_eq!(
        batch.status,
        ReconciliationStatus::CompletedWithDiscrepancies,
        "Should complete with discrepancies"
    );
    assert_eq!(
        batch.summary.discrepancies, 1,
        "Should have one discrepancy"
    );

    // Verify the discrepancy amount
    let discrepancies = recon_service
        .get_discrepancies(batch.id)
        .await
        .expect("Failed to get discrepancies");
    assert_eq!(discrepancies.len(), 1);

    let discrepancy = &discrepancies[0];
    assert_eq!(
        discrepancy.amount_difference.unwrap(),
        Decimal::new(10_000, 2), // $100 difference
        "Should detect $100 imbalance"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_trial_balance_with_zero_balances() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;

    let mut account_ids = Vec::new();

    // Create accounts with zero balances
    let asset = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::ZERO,
    )
    .await;
    account_ids.push(asset.id);

    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::ZERO,
    )
    .await;
    account_ids.push(liability.id);

    // Run trial balance
    let batch = recon_service
        .run_batch(ReconciliationType::TrialBalance)
        .await
        .expect("Failed to run trial balance");

    // Verify batch completed successfully
    assert_eq!(
        batch.status,
        ReconciliationStatus::Completed,
        "Should complete successfully with zero balances"
    );
    assert_eq!(
        batch.summary.discrepancies, 0,
        "Should have no discrepancies"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_get_batch() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;

    let mut account_ids = Vec::new();

    // Create test accounts
    let asset = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2),
    )
    .await;
    account_ids.push(asset.id);

    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(100_000, 2),
    )
    .await;
    account_ids.push(liability.id);

    // Run trial balance
    let batch = recon_service
        .run_batch(ReconciliationType::TrialBalance)
        .await
        .expect("Failed to run trial balance");

    // Retrieve the batch
    let retrieved_batch = recon_service
        .get_batch(batch.id)
        .await
        .expect("Failed to get batch");

    // Verify batch details
    assert_eq!(retrieved_batch.id, batch.id, "Batch IDs should match");
    assert_eq!(
        retrieved_batch.batch_type, batch.batch_type,
        "Batch types should match"
    );
    assert_eq!(
        retrieved_batch.status, batch.status,
        "Batch statuses should match"
    );
    assert_eq!(
        retrieved_batch.summary.total_records, batch.summary.total_records,
        "Total records should match"
    );
    assert_eq!(
        retrieved_batch.summary.matched, batch.summary.matched,
        "Matched records should match"
    );
    assert_eq!(
        retrieved_batch.summary.discrepancies, batch.summary.discrepancies,
        "Discrepancies should match"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_subledger_reconciliation() {
    // Setup
    let (recon_service, _account_repo, pool) = setup_test_environment().await;

    // Run subledger reconciliation (placeholder implementation)
    let batch = recon_service
        .run_batch(ReconciliationType::SubledgerToGL)
        .await
        .expect("Failed to run subledger reconciliation");

    // Verify batch completed
    assert_eq!(
        batch.batch_type,
        ReconciliationType::SubledgerToGL,
        "Should be subledger reconciliation type"
    );
    assert!(
        matches!(
            batch.status,
            ReconciliationStatus::Completed | ReconciliationStatus::CompletedWithDiscrepancies
        ),
        "Should complete"
    );

    // Cleanup
    cleanup_test_data(&pool, &[], &[batch.id]).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_concurrent_reconciliation_batches() {
    // Setup
    let (recon_service, account_repo, pool) = setup_test_environment().await;
    let recon_service = std::sync::Arc::new(recon_service);

    let mut account_ids = Vec::new();

    // Create test accounts
    let asset = create_test_account(
        &account_repo,
        AccountType::Asset,
        Decimal::new(100_000, 2),
    )
    .await;
    account_ids.push(asset.id);

    let liability = create_test_account(
        &account_repo,
        AccountType::Liability,
        Decimal::new(100_000, 2),
    )
    .await;
    account_ids.push(liability.id);

    // Run multiple concurrent reconciliation batches
    let mut handles = Vec::new();
    let num_concurrent = 3;

    for _ in 0..num_concurrent {
        let service = std::sync::Arc::clone(&recon_service);

        let handle = tokio::spawn(async move {
            service.run_batch(ReconciliationType::TrialBalance).await
        });

        handles.push(handle);
    }

    // Wait for all batches to complete
    let mut batch_ids = Vec::new();
    for handle in handles {
        let result = handle.await.expect("Task should complete");
        if let Ok(batch) = result {
            batch_ids.push(batch.id);
        }
    }

    assert_eq!(
        batch_ids.len(),
        num_concurrent,
        "All concurrent batches should complete"
    );

    // Verify all batches are unique
    let unique_batches: std::collections::HashSet<_> = batch_ids.iter().collect();
    assert_eq!(
        unique_batches.len(),
        num_concurrent,
        "All batches should have unique IDs"
    );

    // Cleanup
    cleanup_test_data(&pool, &account_ids, &batch_ids).await;
}
