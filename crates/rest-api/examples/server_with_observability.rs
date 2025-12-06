use rest_api::{init_metrics, init_tracing, shutdown_tracing, RestApiServer};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing with OpenTelemetry and Jaeger
    init_tracing("core-banking-ledger")?;

    // Initialize Prometheus metrics
    let metrics_handle = init_metrics()?;

    // Create and configure the server
    let config = rest_api::server::RestApiConfig {
        host: "0.0.0.0".to_string(),
        port: 8080,
    };

    let server = RestApiServer::new(config).with_metrics(metrics_handle);

    tracing::info!("Starting Core Banking Ledger REST API");
    tracing::info!("Metrics available at http://0.0.0.0:8080/metrics");
    tracing::info!("Health check available at http://0.0.0.0:8080/health");
    tracing::info!("Detailed health check available at http://0.0.0.0:8080/health/detailed");

    // Start the server
    let result = server.serve().await;

    // Shutdown tracing gracefully
    shutdown_tracing();

    result.map_err(|e| e.into())
}
