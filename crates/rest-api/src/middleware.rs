use axum::{
    body::Body,
    extract::Request,
    http::{HeaderValue, Method},
    middleware::Next,
    response::Response,
};
use tower_http::cors::{Any, CorsLayer};
use tracing::Span;
use uuid::Uuid;

/// Create CORS layer with configured origins
pub fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any)
        .expose_headers([
            "x-trace-id",
            "x-idempotency-key",
            "retry-after",
        ])
}

/// Middleware to add trace ID to requests
pub async fn trace_id_middleware(mut request: Request, next: Next) -> Response {
    let trace_id = Uuid::new_v4().to_string();
    
    // Add trace ID to request extensions
    request.extensions_mut().insert(trace_id.clone());
    
    // Add trace ID to tracing span
    Span::current().record("trace_id", &trace_id);
    
    let mut response = next.run(request).await;
    
    // Add trace ID to response headers
    if let Ok(header_value) = HeaderValue::from_str(&trace_id) {
        response.headers_mut().insert("x-trace-id", header_value);
    }
    
    response
}

/// Middleware to log requests and responses
pub async fn logging_middleware(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let uri = request.uri().clone();
    let trace_id = request
        .extensions()
        .get::<String>()
        .cloned()
        .unwrap_or_else(|| "unknown".to_string());

    tracing::info!(
        method = %method,
        uri = %uri,
        trace_id = %trace_id,
        "Incoming request"
    );

    let start = std::time::Instant::now();
    let response = next.run(request).await;
    let duration = start.elapsed();

    tracing::info!(
        method = %method,
        uri = %uri,
        status = %response.status(),
        duration_ms = %duration.as_millis(),
        trace_id = %trace_id,
        "Request completed"
    );

    response
}
