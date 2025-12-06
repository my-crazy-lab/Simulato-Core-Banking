use rest_api::{init_metrics, RestApiServer};

#[test]
fn test_metrics_initialization() {
    let result = init_metrics();
    assert!(result.is_ok(), "Metrics initialization should succeed");
}

#[test]
fn test_server_with_metrics() {
    let metrics_handle = init_metrics().expect("Failed to initialize metrics");
    
    let config = rest_api::server::RestApiConfig {
        host: "127.0.0.1".to_string(),
        port: 8081,
    };
    
    let server = RestApiServer::new(config).with_metrics(metrics_handle);
    let app = server.build_app();
    
    // Verify the app was built successfully
    // In a real test, we would make requests to verify endpoints work
}

#[tokio::test]
async fn test_health_check_endpoint() {
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    
    let config = rest_api::server::RestApiConfig::default();
    let server = RestApiServer::new(config);
    let app = server.build_app();
    
    let response = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_detailed_health_check_endpoint() {
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    
    let config = rest_api::server::RestApiConfig::default();
    let server = RestApiServer::new(config);
    let app = server.build_app();
    
    let response = app
        .oneshot(
            Request::builder()
                .uri("/health/detailed")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_metrics_endpoint() {
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    
    let metrics_handle = init_metrics().expect("Failed to initialize metrics");
    
    let config = rest_api::server::RestApiConfig::default();
    let server = RestApiServer::new(config).with_metrics(metrics_handle);
    let app = server.build_app();
    
    let response = app
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}
