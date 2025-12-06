use axum::{
    extract::MatchedPath,
    http::{Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use metrics::{counter, histogram, gauge};
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};
use std::time::Instant;

/// Initialize Prometheus metrics exporter
pub fn init_metrics() -> Result<PrometheusHandle, Box<dyn std::error::Error>> {
    let builder = PrometheusBuilder::new();
    
    // Configure histogram buckets for latency metrics (in seconds)
    let builder = builder
        .set_buckets_for_metric(
            Matcher::Full("http_request_duration_seconds".to_string()),
            &[0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0],
        )?
        .set_buckets_for_metric(
            Matcher::Full("transaction_processing_duration_seconds".to_string()),
            &[0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0, 60.0],
        )?;

    let handle = builder.install_recorder()?;
    
    tracing::info!("Prometheus metrics initialized");
    
    Ok(handle)
}

/// Metrics endpoint handler
pub async fn metrics_handler(handle: PrometheusHandle) -> impl IntoResponse {
    handle.render()
}

/// Create metrics router with /metrics endpoint
pub fn metrics_router(handle: PrometheusHandle) -> Router {
    Router::new().route(
        "/metrics",
        get(move || async move { metrics_handler(handle).await }),
    )
}

/// Middleware to track HTTP request metrics
pub async fn track_metrics<B>(req: Request<B>, next: Next<B>) -> Response {
    let start = Instant::now();
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let method = req.method().to_string();

    // Increment request counter
    counter!("http_requests_total", "method" => method.clone(), "path" => path.clone()).increment(1);

    // Process request
    let response = next.run(req).await;

    // Record duration
    let duration = start.elapsed().as_secs_f64();
    histogram!(
        "http_request_duration_seconds",
        "method" => method.clone(),
        "path" => path.clone(),
        "status" => response.status().as_u16().to_string()
    )
    .record(duration);

    // Track status codes
    let status_class = match response.status().as_u16() {
        200..=299 => "2xx",
        300..=399 => "3xx",
        400..=499 => "4xx",
        500..=599 => "5xx",
        _ => "unknown",
    };
    
    counter!(
        "http_responses_total",
        "method" => method,
        "path" => path,
        "status" => response.status().as_u16().to_string(),
        "status_class" => status_class.to_string()
    )
    .increment(1);

    response
}

/// Record transaction metrics
pub fn record_transaction_created(duration_secs: f64, entries_count: usize) {
    counter!("transactions_created_total").increment(1);
    histogram!("transaction_processing_duration_seconds").record(duration_secs);
    histogram!("transaction_entries_count").record(entries_count as f64);
}

/// Record transaction error
pub fn record_transaction_error(error_type: &str) {
    counter!("transaction_errors_total", "error_type" => error_type.to_string()).increment(1);
}

/// Record account metrics
pub fn record_account_created() {
    counter!("accounts_created_total").increment(1);
}

/// Record account error
pub fn record_account_error(error_type: &str) {
    counter!("account_errors_total", "error_type" => error_type.to_string()).increment(1);
}

/// Record reconciliation metrics
pub fn record_reconciliation_batch(
    batch_type: &str,
    total_records: u64,
    matched: u64,
    discrepancies: u64,
) {
    counter!("reconciliation_batches_total", "type" => batch_type.to_string()).increment(1);
    gauge!("reconciliation_total_records", "type" => batch_type.to_string()).set(total_records as f64);
    gauge!("reconciliation_matched_records", "type" => batch_type.to_string()).set(matched as f64);
    gauge!("reconciliation_discrepancies", "type" => batch_type.to_string()).set(discrepancies as f64);
    
    let match_rate = if total_records > 0 {
        (matched as f64 / total_records as f64) * 100.0
    } else {
        100.0
    };
    gauge!("reconciliation_match_rate_percent", "type" => batch_type.to_string()).set(match_rate);
}

/// Record audit metrics
pub fn record_audit_entry_created() {
    counter!("audit_entries_created_total").increment(1);
}

/// Record audit integrity check
pub fn record_audit_integrity_check(success: bool) {
    let status = if success { "success" } else { "failure" };
    counter!("audit_integrity_checks_total", "status" => status.to_string()).increment(1);
}

/// Record lock metrics
pub fn record_lock_acquired(resource_type: &str, duration_secs: f64) {
    counter!("locks_acquired_total", "resource_type" => resource_type.to_string()).increment(1);
    histogram!("lock_acquisition_duration_seconds", "resource_type" => resource_type.to_string())
        .record(duration_secs);
}

/// Record lock timeout
pub fn record_lock_timeout(resource_type: &str) {
    counter!("lock_timeouts_total", "resource_type" => resource_type.to_string()).increment(1);
}

/// Record database connection pool metrics
pub fn record_db_pool_metrics(active: u32, idle: u32, max: u32) {
    gauge!("db_pool_connections_active").set(active as f64);
    gauge!("db_pool_connections_idle").set(idle as f64);
    gauge!("db_pool_connections_max").set(max as f64);
}

/// Record Redis connection pool metrics
pub fn record_redis_pool_metrics(active: u32, idle: u32, max: u32) {
    gauge!("redis_pool_connections_active").set(active as f64);
    gauge!("redis_pool_connections_idle").set(idle as f64);
    gauge!("redis_pool_connections_max").set(max as f64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_initialization() {
        let result = init_metrics();
        assert!(result.is_ok(), "Metrics initialization should succeed");
    }

    #[test]
    fn test_record_transaction_metrics() {
        // Initialize metrics for testing
        let _ = init_metrics();
        
        // Record some metrics
        record_transaction_created(0.5, 5);
        record_transaction_error("validation_error");
        
        // These should not panic
    }

    #[test]
    fn test_record_reconciliation_metrics() {
        let _ = init_metrics();
        
        record_reconciliation_batch("trial_balance", 1000, 950, 50);
        
        // Should not panic
    }
}
