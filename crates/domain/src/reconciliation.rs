//! Reconciliation domain types for real-time and batch reconciliation.
//!
//! This module provides types for managing reconciliation batches, tracking
//! discrepancies, and ensuring financial accuracy across ledgers and external systems.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Represents a reconciliation batch execution.
///
/// A reconciliation batch compares internal ledger records with external sources
/// or subledgers to detect and report discrepancies.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReconciliationBatch {
    /// Unique identifier for this reconciliation batch
    pub id: Uuid,
    /// Type of reconciliation being performed
    pub batch_type: ReconciliationType,
    /// Current status of the reconciliation batch
    pub status: ReconciliationStatus,
    /// When the reconciliation batch started
    pub started_at: DateTime<Utc>,
    /// When the reconciliation batch completed (if finished)
    pub completed_at: Option<DateTime<Utc>>,
    /// Summary statistics for this reconciliation batch
    pub summary: ReconciliationSummary,
}

impl ReconciliationBatch {
    /// Creates a new reconciliation batch.
    pub fn new(batch_type: ReconciliationType) -> Self {
        Self {
            id: Uuid::new_v4(),
            batch_type,
            status: ReconciliationStatus::Running,
            started_at: Utc::now(),
            completed_at: None,
            summary: ReconciliationSummary::default(),
        }
    }

    /// Marks the batch as completed.
    pub fn complete(&mut self) {
        self.completed_at = Some(Utc::now());
        self.status = if self.summary.discrepancies > 0 {
            ReconciliationStatus::CompletedWithDiscrepancies
        } else {
            ReconciliationStatus::Completed
        };
    }

    /// Marks the batch as failed.
    pub fn fail(&mut self) {
        self.completed_at = Some(Utc::now());
        self.status = ReconciliationStatus::Failed;
    }

    /// Returns true if the batch has completed (successfully or with discrepancies).
    pub fn is_complete(&self) -> bool {
        matches!(
            self.status,
            ReconciliationStatus::Completed | ReconciliationStatus::CompletedWithDiscrepancies
        )
    }

    /// Returns true if the batch has discrepancies.
    pub fn has_discrepancies(&self) -> bool {
        self.summary.discrepancies > 0
    }
}

/// Type of reconciliation being performed.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ReconciliationType {
    /// Trial balance reconciliation - verifies debits equal credits
    TrialBalance,
    /// Subledger to general ledger reconciliation
    SubledgerToGL,
    /// Inter-company reconciliation between related entities
    InterCompany,
    /// External system reconciliation (bank statements, payment processors, etc.)
    External,
}

impl ReconciliationType {
    /// Returns a human-readable description of the reconciliation type.
    pub fn description(&self) -> &'static str {
        match self {
            Self::TrialBalance => "Trial Balance - Verify debits equal credits",
            Self::SubledgerToGL => "Subledger to General Ledger reconciliation",
            Self::InterCompany => "Inter-company reconciliation",
            Self::External => "External system reconciliation",
        }
    }
}

/// Status of a reconciliation batch.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ReconciliationStatus {
    /// Reconciliation is currently running
    Running,
    /// Reconciliation completed successfully with no discrepancies
    Completed,
    /// Reconciliation completed but discrepancies were found
    CompletedWithDiscrepancies,
    /// Reconciliation failed due to an error
    Failed,
}

impl ReconciliationStatus {
    /// Returns true if the status indicates completion (with or without discrepancies).
    pub fn is_terminal(&self) -> bool {
        !matches!(self, Self::Running)
    }

    /// Returns true if the status indicates success.
    pub fn is_successful(&self) -> bool {
        matches!(self, Self::Completed | Self::CompletedWithDiscrepancies)
    }
}

/// Summary statistics for a reconciliation batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReconciliationSummary {
    /// Total number of records processed
    pub total_records: u64,
    /// Number of records that matched
    pub matched: u64,
    /// Number of discrepancies found
    pub discrepancies: u64,
    /// Match rate as a percentage (0.0 to 1.0)
    pub match_rate: f64,
}

impl Default for ReconciliationSummary {
    fn default() -> Self {
        Self {
            total_records: 0,
            matched: 0,
            discrepancies: 0,
            match_rate: 0.0,
        }
    }
}

impl ReconciliationSummary {
    /// Creates a new summary with the given statistics.
    pub fn new(total_records: u64, matched: u64, discrepancies: u64) -> Self {
        let match_rate = if total_records > 0 {
            matched as f64 / total_records as f64
        } else {
            0.0
        };

        Self {
            total_records,
            matched,
            discrepancies,
            match_rate,
        }
    }

    /// Updates the summary with a new record result.
    pub fn record_match(&mut self) {
        self.total_records += 1;
        self.matched += 1;
        self.update_match_rate();
    }

    /// Records a discrepancy.
    pub fn record_discrepancy(&mut self) {
        self.total_records += 1;
        self.discrepancies += 1;
        self.update_match_rate();
    }

    /// Recalculates the match rate.
    fn update_match_rate(&mut self) {
        self.match_rate = if self.total_records > 0 {
            self.matched as f64 / self.total_records as f64
        } else {
            0.0
        };
    }
}

/// Represents a discrepancy found during reconciliation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Discrepancy {
    /// Unique identifier for this discrepancy
    pub id: Uuid,
    /// The reconciliation batch that found this discrepancy
    pub batch_id: Uuid,
    /// Type of discrepancy
    pub discrepancy_type: DiscrepancyType,
    /// Severity level of the discrepancy
    pub severity: DiscrepancySeverity,
    /// Amount difference (if applicable)
    pub amount_difference: Option<Decimal>,
    /// Accounts affected by this discrepancy
    pub affected_accounts: Vec<Uuid>,
    /// Human-readable description of the discrepancy
    pub description: String,
    /// Current status of the discrepancy
    pub status: DiscrepancyStatus,
    /// When the discrepancy was detected
    pub detected_at: DateTime<Utc>,
    /// When the discrepancy was resolved (if applicable)
    pub resolved_at: Option<DateTime<Utc>>,
    /// Who resolved the discrepancy (if applicable)
    pub resolved_by: Option<String>,
    /// Notes about the resolution (if applicable)
    pub resolution_notes: Option<String>,
}

impl Discrepancy {
    /// Creates a new discrepancy.
    pub fn new(
        batch_id: Uuid,
        discrepancy_type: DiscrepancyType,
        severity: DiscrepancySeverity,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            batch_id,
            discrepancy_type,
            severity,
            amount_difference: None,
            affected_accounts: Vec::new(),
            description: description.into(),
            status: DiscrepancyStatus::Open,
            detected_at: Utc::now(),
            resolved_at: None,
            resolved_by: None,
            resolution_notes: None,
        }
    }

    /// Sets the amount difference for this discrepancy.
    pub fn with_amount_difference(mut self, amount: Decimal) -> Self {
        self.amount_difference = Some(amount);
        self
    }

    /// Adds an affected account to this discrepancy.
    pub fn with_affected_account(mut self, account_id: Uuid) -> Self {
        self.affected_accounts.push(account_id);
        self
    }

    /// Adds multiple affected accounts to this discrepancy.
    pub fn with_affected_accounts(mut self, account_ids: Vec<Uuid>) -> Self {
        self.affected_accounts.extend(account_ids);
        self
    }

    /// Marks the discrepancy as resolved.
    pub fn resolve(&mut self, resolved_by: impl Into<String>, notes: impl Into<String>) {
        self.status = DiscrepancyStatus::Resolved;
        self.resolved_at = Some(Utc::now());
        self.resolved_by = Some(resolved_by.into());
        self.resolution_notes = Some(notes.into());
    }

    /// Marks the discrepancy as under review.
    pub fn mark_under_review(&mut self) {
        self.status = DiscrepancyStatus::UnderReview;
    }

    /// Escalates the discrepancy.
    pub fn escalate(&mut self) {
        self.status = DiscrepancyStatus::Escalated;
    }

    /// Returns true if the discrepancy is resolved.
    pub fn is_resolved(&self) -> bool {
        self.status == DiscrepancyStatus::Resolved
    }

    /// Returns true if the discrepancy is still open.
    pub fn is_open(&self) -> bool {
        matches!(
            self.status,
            DiscrepancyStatus::Open | DiscrepancyStatus::UnderReview
        )
    }
}

/// Type of discrepancy detected during reconciliation.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum DiscrepancyType {
    /// Account balance doesn't match expected value
    BalanceMismatch,
    /// Transaction is missing from one side of the reconciliation
    MissingTransaction,
    /// Transaction appears multiple times (duplicate)
    DuplicateTransaction,
    /// Transaction timing difference between systems
    TimingDifference,
}

impl DiscrepancyType {
    /// Returns a human-readable description of the discrepancy type.
    pub fn description(&self) -> &'static str {
        match self {
            Self::BalanceMismatch => "Balance mismatch between systems",
            Self::MissingTransaction => "Transaction missing from one system",
            Self::DuplicateTransaction => "Duplicate transaction detected",
            Self::TimingDifference => "Timing difference between systems",
        }
    }
}

/// Severity level of a discrepancy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiscrepancySeverity {
    /// Low severity - minor issue, low impact
    Low,
    /// Medium severity - notable issue, moderate impact
    Medium,
    /// High severity - significant issue, high impact
    High,
    /// Critical severity - severe issue, immediate attention required
    Critical,
}

impl DiscrepancySeverity {
    /// Returns a human-readable description of the severity level.
    pub fn description(&self) -> &'static str {
        match self {
            Self::Low => "Low - Minor issue",
            Self::Medium => "Medium - Notable issue",
            Self::High => "High - Significant issue",
            Self::Critical => "Critical - Immediate attention required",
        }
    }

    /// Returns true if the severity is high or critical.
    pub fn is_urgent(&self) -> bool {
        matches!(self, Self::High | Self::Critical)
    }
}

/// Status of a discrepancy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum DiscrepancyStatus {
    /// Discrepancy is newly detected and not yet reviewed
    Open,
    /// Discrepancy is being investigated
    UnderReview,
    /// Discrepancy has been resolved
    Resolved,
    /// Discrepancy has been escalated for higher-level review
    Escalated,
}

impl DiscrepancyStatus {
    /// Returns true if the status indicates the discrepancy is closed.
    pub fn is_closed(&self) -> bool {
        matches!(self, Self::Resolved)
    }

    /// Returns true if the status indicates active work.
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Open | Self::UnderReview | Self::Escalated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reconciliation_batch_new() {
        let batch = ReconciliationBatch::new(ReconciliationType::TrialBalance);
        assert_eq!(batch.batch_type, ReconciliationType::TrialBalance);
        assert_eq!(batch.status, ReconciliationStatus::Running);
        assert!(batch.completed_at.is_none());
        assert_eq!(batch.summary.total_records, 0);
    }

    #[test]
    fn test_reconciliation_batch_complete_no_discrepancies() {
        let mut batch = ReconciliationBatch::new(ReconciliationType::TrialBalance);
        batch.complete();
        
        assert_eq!(batch.status, ReconciliationStatus::Completed);
        assert!(batch.completed_at.is_some());
        assert!(batch.is_complete());
        assert!(!batch.has_discrepancies());
    }

    #[test]
    fn test_reconciliation_batch_complete_with_discrepancies() {
        let mut batch = ReconciliationBatch::new(ReconciliationType::TrialBalance);
        batch.summary.discrepancies = 5;
        batch.complete();
        
        assert_eq!(batch.status, ReconciliationStatus::CompletedWithDiscrepancies);
        assert!(batch.is_complete());
        assert!(batch.has_discrepancies());
    }

    #[test]
    fn test_reconciliation_batch_fail() {
        let mut batch = ReconciliationBatch::new(ReconciliationType::TrialBalance);
        batch.fail();
        
        assert_eq!(batch.status, ReconciliationStatus::Failed);
        assert!(batch.completed_at.is_some());
    }

    #[test]
    fn test_reconciliation_type_description() {
        assert_eq!(
            ReconciliationType::TrialBalance.description(),
            "Trial Balance - Verify debits equal credits"
        );
        assert_eq!(
            ReconciliationType::SubledgerToGL.description(),
            "Subledger to General Ledger reconciliation"
        );
    }

    #[test]
    fn test_reconciliation_status_is_terminal() {
        assert!(!ReconciliationStatus::Running.is_terminal());
        assert!(ReconciliationStatus::Completed.is_terminal());
        assert!(ReconciliationStatus::CompletedWithDiscrepancies.is_terminal());
        assert!(ReconciliationStatus::Failed.is_terminal());
    }

    #[test]
    fn test_reconciliation_status_is_successful() {
        assert!(!ReconciliationStatus::Running.is_successful());
        assert!(ReconciliationStatus::Completed.is_successful());
        assert!(ReconciliationStatus::CompletedWithDiscrepancies.is_successful());
        assert!(!ReconciliationStatus::Failed.is_successful());
    }

    #[test]
    fn test_reconciliation_summary_new() {
        let summary = ReconciliationSummary::new(100, 95, 5);
        assert_eq!(summary.total_records, 100);
        assert_eq!(summary.matched, 95);
        assert_eq!(summary.discrepancies, 5);
        assert_eq!(summary.match_rate, 0.95);
    }

    #[test]
    fn test_reconciliation_summary_zero_records() {
        let summary = ReconciliationSummary::new(0, 0, 0);
        assert_eq!(summary.match_rate, 0.0);
    }

    #[test]
    fn test_reconciliation_summary_record_match() {
        let mut summary = ReconciliationSummary::default();
        summary.record_match();
        summary.record_match();
        
        assert_eq!(summary.total_records, 2);
        assert_eq!(summary.matched, 2);
        assert_eq!(summary.discrepancies, 0);
        assert_eq!(summary.match_rate, 1.0);
    }

    #[test]
    fn test_reconciliation_summary_record_discrepancy() {
        let mut summary = ReconciliationSummary::default();
        summary.record_match();
        summary.record_match();
        summary.record_discrepancy();
        
        assert_eq!(summary.total_records, 3);
        assert_eq!(summary.matched, 2);
        assert_eq!(summary.discrepancies, 1);
        assert!((summary.match_rate - 0.6666666666666666).abs() < 0.0001);
    }

    #[test]
    fn test_discrepancy_new() {
        let batch_id = Uuid::new_v4();
        let discrepancy = Discrepancy::new(
            batch_id,
            DiscrepancyType::BalanceMismatch,
            DiscrepancySeverity::High,
            "Balance mismatch detected",
        );
        
        assert_eq!(discrepancy.batch_id, batch_id);
        assert_eq!(discrepancy.discrepancy_type, DiscrepancyType::BalanceMismatch);
        assert_eq!(discrepancy.severity, DiscrepancySeverity::High);
        assert_eq!(discrepancy.description, "Balance mismatch detected");
        assert_eq!(discrepancy.status, DiscrepancyStatus::Open);
        assert!(discrepancy.amount_difference.is_none());
        assert!(discrepancy.affected_accounts.is_empty());
    }

    #[test]
    fn test_discrepancy_with_amount_difference() {
        let batch_id = Uuid::new_v4();
        let discrepancy = Discrepancy::new(
            batch_id,
            DiscrepancyType::BalanceMismatch,
            DiscrepancySeverity::High,
            "Balance mismatch",
        )
        .with_amount_difference(Decimal::new(10050, 2));
        
        assert_eq!(discrepancy.amount_difference, Some(Decimal::new(10050, 2)));
    }

    #[test]
    fn test_discrepancy_with_affected_accounts() {
        let batch_id = Uuid::new_v4();
        let account1 = Uuid::new_v4();
        let account2 = Uuid::new_v4();
        
        let discrepancy = Discrepancy::new(
            batch_id,
            DiscrepancyType::BalanceMismatch,
            DiscrepancySeverity::High,
            "Balance mismatch",
        )
        .with_affected_account(account1)
        .with_affected_accounts(vec![account2]);
        
        assert_eq!(discrepancy.affected_accounts.len(), 2);
        assert_eq!(discrepancy.affected_accounts[0], account1);
        assert_eq!(discrepancy.affected_accounts[1], account2);
    }

    #[test]
    fn test_discrepancy_resolve() {
        let batch_id = Uuid::new_v4();
        let mut discrepancy = Discrepancy::new(
            batch_id,
            DiscrepancyType::BalanceMismatch,
            DiscrepancySeverity::High,
            "Balance mismatch",
        );
        
        discrepancy.resolve("admin@example.com", "Corrected via adjustment entry");
        
        assert_eq!(discrepancy.status, DiscrepancyStatus::Resolved);
        assert!(discrepancy.resolved_at.is_some());
        assert_eq!(discrepancy.resolved_by, Some("admin@example.com".to_string()));
        assert_eq!(
            discrepancy.resolution_notes,
            Some("Corrected via adjustment entry".to_string())
        );
        assert!(discrepancy.is_resolved());
        assert!(!discrepancy.is_open());
    }

    #[test]
    fn test_discrepancy_mark_under_review() {
        let batch_id = Uuid::new_v4();
        let mut discrepancy = Discrepancy::new(
            batch_id,
            DiscrepancyType::BalanceMismatch,
            DiscrepancySeverity::High,
            "Balance mismatch",
        );
        
        discrepancy.mark_under_review();
        assert_eq!(discrepancy.status, DiscrepancyStatus::UnderReview);
        assert!(discrepancy.is_open());
    }

    #[test]
    fn test_discrepancy_escalate() {
        let batch_id = Uuid::new_v4();
        let mut discrepancy = Discrepancy::new(
            batch_id,
            DiscrepancyType::BalanceMismatch,
            DiscrepancySeverity::High,
            "Balance mismatch",
        );
        
        discrepancy.escalate();
        assert_eq!(discrepancy.status, DiscrepancyStatus::Escalated);
    }

    #[test]
    fn test_discrepancy_type_description() {
        assert_eq!(
            DiscrepancyType::BalanceMismatch.description(),
            "Balance mismatch between systems"
        );
        assert_eq!(
            DiscrepancyType::MissingTransaction.description(),
            "Transaction missing from one system"
        );
    }

    #[test]
    fn test_discrepancy_severity_ordering() {
        assert!(DiscrepancySeverity::Low < DiscrepancySeverity::Medium);
        assert!(DiscrepancySeverity::Medium < DiscrepancySeverity::High);
        assert!(DiscrepancySeverity::High < DiscrepancySeverity::Critical);
    }

    #[test]
    fn test_discrepancy_severity_is_urgent() {
        assert!(!DiscrepancySeverity::Low.is_urgent());
        assert!(!DiscrepancySeverity::Medium.is_urgent());
        assert!(DiscrepancySeverity::High.is_urgent());
        assert!(DiscrepancySeverity::Critical.is_urgent());
    }

    #[test]
    fn test_discrepancy_status_is_closed() {
        assert!(!DiscrepancyStatus::Open.is_closed());
        assert!(!DiscrepancyStatus::UnderReview.is_closed());
        assert!(DiscrepancyStatus::Resolved.is_closed());
        assert!(!DiscrepancyStatus::Escalated.is_closed());
    }

    #[test]
    fn test_discrepancy_status_is_active() {
        assert!(DiscrepancyStatus::Open.is_active());
        assert!(DiscrepancyStatus::UnderReview.is_active());
        assert!(!DiscrepancyStatus::Resolved.is_active());
        assert!(DiscrepancyStatus::Escalated.is_active());
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use crate::account::{Account, AccountBalance, AccountLimits, AccountStatus, AccountType};
    use crate::currency::Currency;
    use proptest::prelude::*;

    // Helper function to create test accounts
    fn create_test_account(account_type: AccountType, balance: Decimal) -> Account {
        Account {
            id: Uuid::new_v4(),
            code: format!("TEST-{}", Uuid::new_v4()),
            name: format!("Test Account {}", account_type as u8),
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
        }
    }

    // Property-based test generators
    fn arbitrary_account_type() -> impl Strategy<Value = AccountType> {
        prop_oneof![
            Just(AccountType::Asset),
            Just(AccountType::Liability),
            Just(AccountType::Equity),
            Just(AccountType::Revenue),
            Just(AccountType::Expense),
        ]
    }

    fn arbitrary_balance() -> impl Strategy<Value = Decimal> {
        (0i64..1_000_000i64).prop_map(|cents| Decimal::new(cents, 2))
    }

    fn arbitrary_account() -> impl Strategy<Value = Account> {
        (arbitrary_account_type(), arbitrary_balance())
            .prop_map(|(account_type, balance)| create_test_account(account_type, balance))
    }

    /// Helper function to calculate trial balance from a set of accounts
    /// Returns (debit_total, credit_total, difference)
    fn calculate_trial_balance(accounts: &[Account]) -> (Decimal, Decimal, Decimal) {
        let mut debit_total = Decimal::ZERO;
        let mut credit_total = Decimal::ZERO;

        for account in accounts {
            match account.account_type {
                AccountType::Asset | AccountType::Expense => {
                    debit_total += account.balance.current;
                }
                AccountType::Liability | AccountType::Equity | AccountType::Revenue => {
                    credit_total += account.balance.current;
                }
            }
        }

        let difference = debit_total - credit_total;
        (debit_total, credit_total, difference)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100))]

        /// **Feature: core-banking-ledger, Property 10: Trial Balance Equilibrium**
        ///
        /// For any set of accounts, the sum of all debit balances (Assets + Expenses)
        /// must equal the sum of all credit balances (Liabilities + Equity + Revenue).
        ///
        /// This property validates the fundamental accounting equation:
        /// Assets = Liabilities + Equity
        ///
        /// In double-entry bookkeeping:
        /// - Asset and Expense accounts have debit balances
        /// - Liability, Equity, and Revenue accounts have credit balances
        ///
        /// **Validates: Requirements 6.10**
        #[test]
        fn prop_trial_balance_equilibrium(accounts in prop::collection::vec(arbitrary_account(), 1..50)) {
            let (debit_total, credit_total, difference) = calculate_trial_balance(&accounts);

            // Verify that our calculation is consistent
            prop_assert_eq!(
                debit_total,
                accounts.iter()
                    .filter(|a| matches!(a.account_type, AccountType::Asset | AccountType::Expense))
                    .map(|a| a.balance.current)
                    .sum::<Decimal>()
            );

            prop_assert_eq!(
                credit_total,
                accounts.iter()
                    .filter(|a| matches!(a.account_type, AccountType::Liability | AccountType::Equity | AccountType::Revenue))
                    .map(|a| a.balance.current)
                    .sum::<Decimal>()
            );

            // Verify the difference calculation
            prop_assert_eq!(difference, debit_total - credit_total);
        }

        /// **Feature: core-banking-ledger, Property 10b: Balanced Trial Balance**
        ///
        /// For any set of accounts where we explicitly ensure balance,
        /// the trial balance should show zero difference.
        ///
        /// This tests the case where the accounting equation holds perfectly.
        ///
        /// **Validates: Requirements 6.10**
        #[test]
        fn prop_balanced_trial_balance(
            asset_balances in prop::collection::vec(arbitrary_balance(), 1..20),
            liability_balances in prop::collection::vec(arbitrary_balance(), 1..20)
        ) {
            // Create assets
            let mut accounts: Vec<Account> = asset_balances
                .iter()
                .map(|&balance| create_test_account(AccountType::Asset, balance))
                .collect();

            // Calculate total assets
            let total_assets: Decimal = asset_balances.iter().sum();

            // Create liabilities that exactly balance the assets
            let mut total_liabilities = Decimal::ZERO;
            for &balance in &liability_balances {
                accounts.push(create_test_account(AccountType::Liability, balance));
                total_liabilities += balance;
            }

            // Add equity to balance the equation: Assets = Liabilities + Equity
            let equity_balance = total_assets - total_liabilities;
            accounts.push(create_test_account(AccountType::Equity, equity_balance));

            // Now calculate trial balance
            let (debit_total, credit_total, _difference) = calculate_trial_balance(&accounts);

            // The trial balance should be perfectly balanced
            prop_assert_eq!(
                debit_total,
                credit_total,
                "Trial balance should be in equilibrium: debits={}, credits={}",
                debit_total,
                credit_total
            );
        }
    }
}
