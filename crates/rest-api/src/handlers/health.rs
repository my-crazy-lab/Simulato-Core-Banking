use axum::{http::StatusCode, Json};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
    pub timestamp: DateTime<Utc>,
    pub checks: HashMap<String, HealthCheck>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthCheck {
    pub status: String,
    pub message: Option<String>,
    pub latency_ms: Option<f64>,
}

impl HealthCheck {
    pub fn healthy() -> Self {
        Self {
            status: "healthy".to_string(),
            message: None,
            latency_ms: None,
        }
    }

    pub fn healthy_with_latency(latency_ms: f64) -> Self {
        Self {
            status: "healthy".to_string(),
            message: None,
            latency_ms: Some(latency_ms),
        }
    }

    pub fn unhealthy(message: String) -> Self {
        Self {
            status: "unhealthy".to_string(),
            message: Some(message),
            latency_ms: None,
        }
    }

    pub fn degraded(message: String, latency_ms: f64) -> Self {
        Self {
            status: "degraded".to_string(),
            message: Some(message),
            latency_ms: Some(latency_ms),
        }
    }
}

/// Basic health check endpoint (lightweight)
#[tracing::instrument]
pub async fn health_check() -> (StatusCode, Json<HealthResponse>) {
    (
        StatusCode::OK,
        Json(HealthResponse {
            status: "healthy".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            timestamp: Utc::now(),
            checks: HashMap::new(),
        }),
    )
}

/// Detailed health check endpoint with dependency checks
#[tracing::instrument]
pub async fn health_check_detailed() -> (StatusCode, Json<HealthResponse>) {
    let mut checks = HashMap::new();
    let mut overall_status = "healthy";

    // Check PostgreSQL connectivity
    let postgres_check = check_postgres().await;
    if postgres_check.status != "healthy" {
        overall_status = "unhealthy";
    }
    checks.insert("postgres".to_string(), postgres_check);

    // Check Redis connectivity
    let redis_check = check_redis().await;
    if redis_check.status != "healthy" {
        overall_status = "degraded"; // Redis is not critical for reads
    }
    checks.insert("redis".to_string(), redis_check);

    // Check Kafka connectivity
    let kafka_check = check_kafka().await;
    if kafka_check.status != "healthy" {
        overall_status = "degraded"; // Kafka is not critical for synchronous operations
    }
    checks.insert("kafka".to_string(), kafka_check);

    let status_code = match overall_status {
        "healthy" => StatusCode::OK,
        "degraded" => StatusCode::OK, // Still operational but with degraded performance
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };

    (
        status_code,
        Json(HealthResponse {
            status: overall_status.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            timestamp: Utc::now(),
            checks,
        }),
    )
}

/// Check PostgreSQL connectivity
async fn check_postgres() -> HealthCheck {
    // TODO: Implement actual PostgreSQL health check
    // This would require injecting the database pool into the handler
    // For now, return a placeholder
    
    // Example implementation:
    // let start = std::time::Instant::now();
    // match pool.acquire().await {
    //     Ok(_) => {
    //         let latency = start.elapsed().as_secs_f64() * 1000.0;
    //         if latency > 100.0 {
    //             HealthCheck::degraded(
    //                 format!("High latency: {:.2}ms", latency),
    //                 latency
    //             )
    //         } else {
    //             HealthCheck::healthy_with_latency(latency)
    //         }
    //     }
    //     Err(e) => HealthCheck::unhealthy(format!("Connection failed: {}", e)),
    // }
    
    HealthCheck::healthy_with_latency(5.0)
}

/// Check Redis connectivity
async fn check_redis() -> HealthCheck {
    // TODO: Implement actual Redis health check
    // This would require injecting the Redis pool into the handler
    // For now, return a placeholder
    
    // Example implementation:
    // let start = std::time::Instant::now();
    // match redis_pool.get().await {
    //     Ok(mut conn) => {
    //         match redis::cmd("PING").query_async::<_, String>(&mut conn).await {
    //             Ok(_) => {
    //                 let latency = start.elapsed().as_secs_f64() * 1000.0;
    //                 HealthCheck::healthy_with_latency(latency)
    //             }
    //             Err(e) => HealthCheck::unhealthy(format!("PING failed: {}", e)),
    //         }
    //     }
    //     Err(e) => HealthCheck::unhealthy(format!("Connection failed: {}", e)),
    // }
    
    HealthCheck::healthy_with_latency(2.0)
}

/// Check Kafka connectivity
async fn check_kafka() -> HealthCheck {
    // TODO: Implement actual Kafka health check
    // This would require injecting the Kafka producer into the handler
    // For now, return a placeholder
    
    // Example implementation:
    // match producer.client().fetch_metadata(None, Duration::from_secs(5)) {
    //     Ok(_) => HealthCheck::healthy(),
    //     Err(e) => HealthCheck::unhealthy(format!("Metadata fetch failed: {}", e)),
    // }
    
    HealthCheck::healthy()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_basic_health_check() {
        let (status, response) = health_check().await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response.0.status, "healthy");
    }

    #[tokio::test]
    async fn test_detailed_health_check() {
        let (status, response) = health_check_detailed().await;
        assert_eq!(status, StatusCode::OK);
        assert!(response.0.checks.contains_key("postgres"));
        assert!(response.0.checks.contains_key("redis"));
        assert!(response.0.checks.contains_key("kafka"));
    }

    #[test]
    fn test_health_check_constructors() {
        let healthy = HealthCheck::healthy();
        assert_eq!(healthy.status, "healthy");
        assert!(healthy.message.is_none());

        let unhealthy = HealthCheck::unhealthy("test error".to_string());
        assert_eq!(unhealthy.status, "unhealthy");
        assert_eq!(unhealthy.message, Some("test error".to_string()));

        let degraded = HealthCheck::degraded("slow".to_string(), 150.0);
        assert_eq!(degraded.status, "degraded");
        assert_eq!(degraded.latency_ms, Some(150.0));
    }
}
