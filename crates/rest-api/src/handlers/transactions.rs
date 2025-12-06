use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateTransactionRequest {
    pub entries: Vec<JournalEntryRequest>,
    pub reference: Option<String>,
    pub tags: Vec<String>,
    pub source_system: String,
    pub actor_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JournalEntryRequest {
    pub account_id: Uuid,
    pub entry_type: String, // "Debit" or "Credit"
    pub amount: String,     // Decimal as string
    pub currency: String,   // ISO 4217 code
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TransactionResponse {
    pub id: Uuid,
    pub idempotency_key: String,
    pub correlation_id: Uuid,
    pub status: String,
    pub entries: Vec<JournalEntryResponse>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub committed_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JournalEntryResponse {
    pub id: Uuid,
    pub account_id: Uuid,
    pub entry_type: String,
    pub amount: String,
    pub currency: String,
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReverseTransactionRequest {
    pub reason: String,
    pub partial_amount: Option<String>,
}

/// POST /api/v1/transactions - Create a new transaction
#[tracing::instrument(skip(headers))]
pub async fn create_transaction(
    headers: HeaderMap,
    Json(request): Json<CreateTransactionRequest>,
) -> ApiResult<(StatusCode, Json<TransactionResponse>)> {
    // Extract idempotency key from headers
    let idempotency_key = headers
        .get("x-idempotency-key")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ApiError::bad_request("Missing x-idempotency-key header"))?
        .to_string();

    tracing::info!(
        idempotency_key = %idempotency_key,
        entries_count = request.entries.len(),
        "Creating transaction"
    );

    // TODO: Implement actual transaction creation logic
    // For now, return a placeholder response
    let transaction_id = Uuid::new_v4();
    let correlation_id = Uuid::new_v4();

    let response = TransactionResponse {
        id: transaction_id,
        idempotency_key,
        correlation_id,
        status: "Committed".to_string(),
        entries: request
            .entries
            .into_iter()
            .map(|e| JournalEntryResponse {
                id: Uuid::new_v4(),
                account_id: e.account_id,
                entry_type: e.entry_type,
                amount: e.amount,
                currency: e.currency,
                description: e.description,
            })
            .collect(),
        created_at: chrono::Utc::now(),
        committed_at: Some(chrono::Utc::now()),
    };

    Ok((StatusCode::CREATED, Json(response)))
}

/// GET /api/v1/transactions/:id - Get transaction by ID
#[tracing::instrument]
pub async fn get_transaction(
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TransactionResponse>> {
    tracing::info!(transaction_id = %id, "Getting transaction");

    // TODO: Implement actual transaction retrieval logic
    Err(ApiError::not_found(format!("Transaction not found: {}", id)))
}

/// POST /api/v1/transactions/:id/reverse - Reverse a transaction
#[tracing::instrument(skip(headers))]
pub async fn reverse_transaction(
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(request): Json<ReverseTransactionRequest>,
) -> ApiResult<(StatusCode, Json<TransactionResponse>)> {
    // Extract idempotency key from headers
    let idempotency_key = headers
        .get("x-idempotency-key")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ApiError::bad_request("Missing x-idempotency-key header"))?
        .to_string();

    tracing::info!(
        transaction_id = %id,
        idempotency_key = %idempotency_key,
        reason = %request.reason,
        "Reversing transaction"
    );

    // TODO: Implement actual transaction reversal logic
    Err(ApiError::not_found(format!("Transaction not found: {}", id)))
}
