use axum::{
    extract::Path,
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateAccountRequest {
    pub code: String,
    pub name: String,
    pub account_type: String, // "Asset", "Liability", "Equity", "Revenue", "Expense"
    pub currency: String,     // ISO 4217 code
    pub parent_id: Option<Uuid>,
    pub limits: Option<AccountLimitsRequest>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccountLimitsRequest {
    pub per_transaction: Option<String>,
    pub daily: Option<String>,
    pub weekly: Option<String>,
    pub monthly: Option<String>,
    pub allow_overdraft: bool,
    pub overdraft_limit: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccountResponse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub currency: String,
    pub parent_id: Option<Uuid>,
    pub status: String,
    pub balance: AccountBalanceResponse,
    pub limits: AccountLimitsResponse,
    pub version: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccountBalanceResponse {
    pub current: String,
    pub available: String,
    pub pending: String,
    pub hold: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccountLimitsResponse {
    pub per_transaction: Option<String>,
    pub daily: Option<String>,
    pub weekly: Option<String>,
    pub monthly: Option<String>,
    pub allow_overdraft: bool,
    pub overdraft_limit: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UpdateAccountRequest {
    pub name: Option<String>,
    pub status: Option<String>,
    pub limits: Option<AccountLimitsRequest>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatementRequest {
    pub from_date: Option<chrono::DateTime<chrono::Utc>>,
    pub to_date: Option<chrono::DateTime<chrono::Utc>>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatementResponse {
    pub account_id: Uuid,
    pub entries: Vec<StatementEntry>,
    pub page: u32,
    pub page_size: u32,
    pub total_entries: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatementEntry {
    pub transaction_id: Uuid,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub entry_type: String,
    pub amount: String,
    pub running_balance: String,
    pub description: Option<String>,
}

/// POST /api/v1/accounts - Create a new account
#[tracing::instrument]
pub async fn create_account(
    Json(request): Json<CreateAccountRequest>,
) -> ApiResult<(StatusCode, Json<AccountResponse>)> {
    tracing::info!(
        code = %request.code,
        name = %request.name,
        account_type = %request.account_type,
        "Creating account"
    );

    // TODO: Implement actual account creation logic
    let account_id = Uuid::new_v4();

    let response = AccountResponse {
        id: account_id,
        code: request.code,
        name: request.name,
        account_type: request.account_type,
        currency: request.currency,
        parent_id: request.parent_id,
        status: "Active".to_string(),
        balance: AccountBalanceResponse {
            current: "0.00".to_string(),
            available: "0.00".to_string(),
            pending: "0.00".to_string(),
            hold: "0.00".to_string(),
        },
        limits: AccountLimitsResponse {
            per_transaction: request.limits.as_ref().and_then(|l| l.per_transaction.clone()),
            daily: request.limits.as_ref().and_then(|l| l.daily.clone()),
            weekly: request.limits.as_ref().and_then(|l| l.weekly.clone()),
            monthly: request.limits.as_ref().and_then(|l| l.monthly.clone()),
            allow_overdraft: request.limits.as_ref().map(|l| l.allow_overdraft).unwrap_or(false),
            overdraft_limit: request.limits.as_ref().and_then(|l| l.overdraft_limit.clone()),
        },
        version: 1,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };

    Ok((StatusCode::CREATED, Json(response)))
}

/// GET /api/v1/accounts/:id - Get account by ID with balance
#[tracing::instrument]
pub async fn get_account(
    Path(id): Path<Uuid>,
) -> ApiResult<Json<AccountResponse>> {
    tracing::info!(account_id = %id, "Getting account");

    // TODO: Implement actual account retrieval logic
    Err(ApiError::not_found(format!("Account not found: {}", id)))
}

/// PATCH /api/v1/accounts/:id - Update account
#[tracing::instrument]
pub async fn update_account(
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateAccountRequest>,
) -> ApiResult<Json<AccountResponse>> {
    tracing::info!(account_id = %id, "Updating account");

    // TODO: Implement actual account update logic
    Err(ApiError::not_found(format!("Account not found: {}", id)))
}

/// GET /api/v1/accounts/:id/statement - Get account statement
#[tracing::instrument]
pub async fn get_statement(
    Path(id): Path<Uuid>,
) -> ApiResult<Json<StatementResponse>> {
    tracing::info!(account_id = %id, "Getting account statement");

    // TODO: Implement actual statement generation logic
    let response = StatementResponse {
        account_id: id,
        entries: vec![],
        page: 1,
        page_size: 50,
        total_entries: 0,
    };

    Ok(Json(response))
}
