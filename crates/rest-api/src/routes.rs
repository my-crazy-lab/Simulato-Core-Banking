use axum::{
    routing::{get, post, patch},
    Router,
};

use crate::handlers::{
    accounts, audit, health, reconciliation, transactions,
};

/// Build the main application router
pub fn build_router() -> Router {
    Router::new()
        // Health check endpoints
        .route("/health", get(health::health_check))
        .route("/health/detailed", get(health::health_check_detailed))
        
        // Transaction endpoints
        .route("/api/v1/transactions", post(transactions::create_transaction))
        .route("/api/v1/transactions/:id", get(transactions::get_transaction))
        .route("/api/v1/transactions/:id/reverse", post(transactions::reverse_transaction))
        
        // Account endpoints
        .route("/api/v1/accounts", post(accounts::create_account))
        .route("/api/v1/accounts/:id", get(accounts::get_account))
        .route("/api/v1/accounts/:id", patch(accounts::update_account))
        .route("/api/v1/accounts/:id/statement", get(accounts::get_statement))
        
        // Audit endpoints
        .route("/api/v1/audit", get(audit::list_audit_entries))
        .route("/api/v1/audit/:id/proof", get(audit::get_merkle_proof))
        .route("/api/v1/audit/verify", post(audit::verify_integrity))
        
        // Reconciliation endpoints
        .route("/api/v1/reconciliation/trial-balance", post(reconciliation::run_trial_balance))
        .route("/api/v1/reconciliation/discrepancies", get(reconciliation::list_discrepancies))
}
