use axum::{
    extract::Query,
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::ApiResult;

#[derive(Debug, Serialize, Deserialize)]
pub struct RunTrialBalanceRequest {
    pub as_of_date: Option<chrono::DateTime<chrono::Utc>>,
    pub account_types: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TrialBalanceResponse {
    pub batch_id: Uuid,
    pub as_of_date: chrono::DateTime<chrono::Utc>,
    pub total_debits: String,
    pub total_credits: String,
    pub is_balanced: bool,
    pub difference: String,
    pub accounts: Vec<TrialBalanceAccount>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TrialBalanceAccount {
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub account_type: String,
    pub debit_balance: String,
    pub credit_balance: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ListDiscrepanciesQuery {
    pub batch_id: Option<Uuid>,
    pub status: Option<String>,
    pub severity: Option<String>,
    pub from_date: Option<chrono::DateTime<chrono::Utc>>,
    pub to_date: Option<chrono::DateTime<chrono::Utc>>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiscrepanciesResponse {
    pub discrepancies: Vec<DiscrepancyResponse>,
    pub page: u32,
    pub page_size: u32,
    pub total_discrepancies: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiscrepancyResponse {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub discrepancy_type: String,
    pub severity: String,
    pub amount_difference: Option<String>,
    pub affected_accounts: Vec<Uuid>,
    pub description: String,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub resolved_at: Option<chrono::DateTime<chrono::Utc>>,
    pub resolved_by: Option<String>,
}

/// POST /api/v1/reconciliation/trial-balance - Run trial balance
#[tracing::instrument]
pub async fn run_trial_balance(
    Json(request): Json<RunTrialBalanceRequest>,
) -> ApiResult<(StatusCode, Json<TrialBalanceResponse>)> {
    tracing::info!(
        as_of_date = ?request.as_of_date,
        "Running trial balance"
    );

    // TODO: Implement actual trial balance logic
    let batch_id = Uuid::new_v4();
    let as_of_date = request.as_of_date.unwrap_or_else(chrono::Utc::now);

    let response = TrialBalanceResponse {
        batch_id,
        as_of_date,
        total_debits: "0.00".to_string(),
        total_credits: "0.00".to_string(),
        is_balanced: true,
        difference: "0.00".to_string(),
        accounts: vec![],
    };

    Ok((StatusCode::OK, Json(response)))
}

/// GET /api/v1/reconciliation/discrepancies - List discrepancies
#[tracing::instrument]
pub async fn list_discrepancies(
    Query(query): Query<ListDiscrepanciesQuery>,
) -> ApiResult<Json<DiscrepanciesResponse>> {
    tracing::info!(
        batch_id = ?query.batch_id,
        status = ?query.status,
        severity = ?query.severity,
        "Listing discrepancies"
    );

    // TODO: Implement actual discrepancy retrieval logic
    let response = DiscrepanciesResponse {
        discrepancies: vec![],
        page: query.page.unwrap_or(1),
        page_size: query.page_size.unwrap_or(50),
        total_discrepancies: 0,
    };

    Ok(Json(response))
}
