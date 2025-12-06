use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::fmt;

/// API error response format
#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: ErrorDetails,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorDetails {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    pub trace_id: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

/// API error type
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
    pub details: Option<serde_json::Value>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            details: None,
        }
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "BAD_REQUEST", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, "CONFLICT", message)
    }

    pub fn unprocessable_entity(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, "UNPROCESSABLE_ENTITY", message)
    }

    pub fn internal_server_error(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_SERVER_ERROR", message)
    }

    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, "SERVICE_UNAVAILABLE", message)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let trace_id = uuid::Uuid::new_v4().to_string();
        
        tracing::error!(
            status = %self.status,
            code = %self.code,
            message = %self.message,
            trace_id = %trace_id,
            "API error occurred"
        );

        let error_response = ErrorResponse {
            error: ErrorDetails {
                code: self.code,
                message: self.message,
                details: self.details,
                trace_id,
                timestamp: chrono::Utc::now(),
            },
        };

        (self.status, Json(error_response)).into_response()
    }
}

// Convert domain errors to API errors
impl From<domain::error::DomainError> for ApiError {
    fn from(err: domain::error::DomainError) -> Self {
        use domain::error::DomainError;
        
        match err {
            DomainError::ValidationError(msg) => ApiError::bad_request(msg),
            DomainError::AccountNotFound(id) => {
                ApiError::not_found(format!("Account not found: {}", id))
            }
            DomainError::InsufficientFunds { account_id, available, required } => {
                ApiError::unprocessable_entity(format!(
                    "Insufficient funds: account={}, available={}, required={}",
                    account_id, available, required
                ))
                .with_details(serde_json::json!({
                    "account_id": account_id,
                    "available_balance": available.to_string(),
                    "required_amount": required.to_string()
                }))
            }
            DomainError::UnbalancedTransaction { debit_total, credit_total, difference } => {
                ApiError::bad_request(format!(
                    "Unbalanced transaction: debits={}, credits={}, diff={}",
                    debit_total, credit_total, difference
                ))
                .with_details(serde_json::json!({
                    "debit_total": debit_total.to_string(),
                    "credit_total": credit_total.to_string(),
                    "difference": difference.to_string()
                }))
            }
            DomainError::AccountNotActive(id) => {
                ApiError::unprocessable_entity(format!("Account not active: {}", id))
            }
            DomainError::LimitExceeded { account_id, limit, attempted } => {
                ApiError::unprocessable_entity(format!(
                    "Limit exceeded: account={}, limit={}, attempted={}",
                    account_id, limit, attempted
                ))
                .with_details(serde_json::json!({
                    "account_id": account_id,
                    "limit": limit.to_string(),
                    "attempted_amount": attempted.to_string()
                }))
            }
            DomainError::InvalidCurrency(code) => {
                ApiError::bad_request(format!("Invalid currency code: {}", code))
            }
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
