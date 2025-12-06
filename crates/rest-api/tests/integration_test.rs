use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use rest_api::{RestApiConfig, RestApiServer};
use serde_json::json;
use tower::ServiceExt;

#[tokio::test]
async fn test_health_check() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_create_transaction_missing_idempotency_key() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let request_body = json!({
        "entries": [
            {
                "account_id": "123e4567-e89b-12d3-a456-426614174000",
                "entry_type": "Debit",
                "amount": "100.00",
                "currency": "USD",
                "description": "Test debit"
            },
            {
                "account_id": "123e4567-e89b-12d3-a456-426614174001",
                "entry_type": "Credit",
                "amount": "100.00",
                "currency": "USD",
                "description": "Test credit"
            }
        ],
        "reference": "TEST-001",
        "tags": ["test"],
        "source_system": "test-system",
        "actor_id": "test-actor"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/transactions")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&request_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 400 Bad Request due to missing idempotency key
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_create_transaction_with_idempotency_key() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let request_body = json!({
        "entries": [
            {
                "account_id": "123e4567-e89b-12d3-a456-426614174000",
                "entry_type": "Debit",
                "amount": "100.00",
                "currency": "USD",
                "description": "Test debit"
            },
            {
                "account_id": "123e4567-e89b-12d3-a456-426614174001",
                "entry_type": "Credit",
                "amount": "100.00",
                "currency": "USD",
                "description": "Test credit"
            }
        ],
        "reference": "TEST-001",
        "tags": ["test"],
        "source_system": "test-system",
        "actor_id": "test-actor"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/transactions")
                .header("content-type", "application/json")
                .header("x-idempotency-key", "test-key-123")
                .body(Body::from(serde_json::to_string(&request_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 201 Created (placeholder implementation)
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn test_get_transaction_not_found() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/transactions/123e4567-e89b-12d3-a456-426614174000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 404 Not Found (placeholder implementation)
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_create_account() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let request_body = json!({
        "code": "1000",
        "name": "Cash Account",
        "account_type": "Asset",
        "currency": "USD",
        "parent_id": null,
        "limits": {
            "per_transaction": "10000.00",
            "daily": "50000.00",
            "allow_overdraft": false
        }
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/accounts")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&request_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 201 Created (placeholder implementation)
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn test_get_account_not_found() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/accounts/123e4567-e89b-12d3-a456-426614174000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 404 Not Found (placeholder implementation)
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_get_account_statement() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/accounts/123e4567-e89b-12d3-a456-426614174000/statement")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 200 OK with empty statement (placeholder implementation)
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_list_audit_entries() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit?page=1&page_size=50")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 200 OK with empty list (placeholder implementation)
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_verify_audit_integrity() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let request_body = json!({
        "from_sequence": 1,
        "to_sequence": 100
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/audit/verify")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&request_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 200 OK (placeholder implementation)
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_run_trial_balance() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let request_body = json!({
        "as_of_date": null,
        "account_types": ["Asset", "Liability"]
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/reconciliation/trial-balance")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&request_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 200 OK (placeholder implementation)
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_list_discrepancies() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/reconciliation/discrepancies?page=1&page_size=50")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should return 200 OK with empty list (placeholder implementation)
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_cors_headers() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/api/v1/transactions")
                .header("origin", "http://example.com")
                .header("access-control-request-method", "POST")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should have CORS headers
    assert!(response.headers().contains_key("access-control-allow-origin"));
}

#[tokio::test]
async fn test_trace_id_header() {
    let server = RestApiServer::new(RestApiConfig::default());
    let app = server.build_app();

    let response = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Should have trace ID header
    assert!(response.headers().contains_key("x-trace-id"));
}
