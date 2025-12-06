use axum::{middleware, Router};
use metrics_exporter_prometheus::PrometheusHandle;
use std::net::SocketAddr;
use tower::ServiceBuilder;
use tower_http::trace::TraceLayer;

use crate::{metrics, middleware as api_middleware, routes};

/// REST API server configuration
#[derive(Debug, Clone)]
pub struct RestApiConfig {
    pub host: String,
    pub port: u16,
}

impl Default for RestApiConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8080,
        }
    }
}

/// REST API server
pub struct RestApiServer {
    config: RestApiConfig,
    metrics_handle: Option<PrometheusHandle>,
}

impl RestApiServer {
    pub fn new(config: RestApiConfig) -> Self {
        Self {
            config,
            metrics_handle: None,
        }
    }

    /// Create a new server with metrics enabled
    pub fn with_metrics(mut self, handle: PrometheusHandle) -> Self {
        self.metrics_handle = Some(handle);
        self
    }

    /// Build the application with all middleware
    pub fn build_app(&self) -> Router {
        let mut router = routes::build_router();

        // Add metrics endpoint if metrics are enabled
        if let Some(handle) = &self.metrics_handle {
            router = router.merge(metrics::metrics_router(handle.clone()));
        }

        router.layer(
            ServiceBuilder::new()
                // Add tracing
                .layer(TraceLayer::new_for_http())
                // Add CORS
                .layer(api_middleware::cors_layer())
                // Add custom middleware
                .layer(middleware::from_fn(api_middleware::trace_id_middleware))
                .layer(middleware::from_fn(api_middleware::logging_middleware))
                // Add metrics middleware if enabled
                .layer(middleware::from_fn(metrics::track_metrics)),
        )
    }

    /// Start the server
    pub async fn serve(self) -> Result<(), std::io::Error> {
        let addr = format!("{}:{}", self.config.host, self.config.port)
            .parse::<SocketAddr>()
            .expect("Invalid socket address");

        tracing::info!("Starting REST API server on {}", addr);

        let app = self.build_app();
        let listener = tokio::net::TcpListener::bind(addr).await?;

        axum::serve(listener, app).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_health_check() {
        let server = RestApiServer::new(RestApiConfig::default());
        let app = server.build_app();

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/health")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
