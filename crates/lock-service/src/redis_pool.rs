//! Redis connection pool management with health checking.
//!
//! This module provides a connection pool for Redis using bb8 for efficient
//! connection management and reuse across async operations.

use anyhow::{Context, Result};
use bb8::Pool;
use bb8_redis::RedisConnectionManager;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::{debug, error, info, warn};

/// Configuration for Redis connection pool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedisPoolConfig {
    /// Redis connection URL (e.g., "redis://localhost:6379")
    pub url: String,
    /// Maximum number of connections in the pool
    pub max_connections: u32,
    /// Minimum idle connections to maintain
    pub min_idle: Option<u32>,
    /// Connection timeout
    pub connection_timeout: Duration,
    /// Maximum lifetime of a connection
    pub max_lifetime: Option<Duration>,
    /// Idle timeout before connection is closed
    pub idle_timeout: Option<Duration>,
}

impl Default for RedisPoolConfig {
    fn default() -> Self {
        Self {
            url: "redis://localhost:6379".to_string(),
            max_connections: 10,
            min_idle: Some(2),
            connection_timeout: Duration::from_secs(5),
            max_lifetime: Some(Duration::from_secs(1800)), // 30 minutes
            idle_timeout: Some(Duration::from_secs(600)),  // 10 minutes
        }
    }
}

/// Redis connection pool wrapper.
#[derive(Clone)]
pub struct RedisPool {
    pool: Pool<RedisConnectionManager>,
    config: RedisPoolConfig,
}

impl RedisPool {
    /// Creates a new Redis connection pool with the given configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if the Redis connection manager cannot be created
    /// or if the pool cannot be built.
    pub async fn new(config: RedisPoolConfig) -> Result<Self> {
        info!("Creating Redis connection pool with URL: {}", config.url);

        let manager = RedisConnectionManager::new(config.url.as_str())
            .context("Failed to create Redis connection manager")?;

        let mut builder = Pool::builder()
            .max_size(config.max_connections)
            .connection_timeout(config.connection_timeout);

        if let Some(min_idle) = config.min_idle {
            builder = builder.min_idle(Some(min_idle));
        }

        if let Some(max_lifetime) = config.max_lifetime {
            builder = builder.max_lifetime(Some(max_lifetime));
        }

        if let Some(idle_timeout) = config.idle_timeout {
            builder = builder.idle_timeout(Some(idle_timeout));
        }

        let pool = builder
            .build(manager)
            .await
            .context("Failed to build Redis connection pool")?;

        info!(
            "Redis connection pool created successfully with {} max connections",
            config.max_connections
        );

        Ok(Self { pool, config })
    }

    /// Gets a connection from the pool.
    ///
    /// # Errors
    ///
    /// Returns an error if a connection cannot be obtained within the timeout.
    pub async fn get(&self) -> Result<bb8::PooledConnection<'_, RedisConnectionManager>> {
        self.pool
            .get()
            .await
            .context("Failed to get connection from Redis pool")
    }

    /// Returns the current state of the connection pool.
    pub fn state(&self) -> bb8::State {
        self.pool.state()
    }

    /// Returns the configuration used by this pool.
    pub fn config(&self) -> &RedisPoolConfig {
        &self.config
    }

    /// Performs a health check on the Redis connection.
    ///
    /// # Errors
    ///
    /// Returns an error if the health check fails.
    pub async fn health_check(&self) -> Result<RedisHealthCheck> {
        let start = std::time::Instant::now();

        match self.get().await {
            Ok(mut conn) => {
                // Try to ping Redis
                match redis::cmd("PING")
                    .query_async::<_, String>(&mut *conn)
                    .await
                {
                    Ok(response) => {
                        let latency = start.elapsed();
                        let state = self.state();
                        if response == "PONG" {
                            debug!("Redis health check passed in {:?}", latency);
                            Ok(RedisHealthCheck {
                                healthy: true,
                                latency_ms: latency.as_millis() as u64,
                                error: None,
                                connections: state.connections,
                                idle_connections: state.idle_connections,
                            })
                        } else {
                            warn!("Redis health check: unexpected response: {}", response);
                            Ok(RedisHealthCheck {
                                healthy: false,
                                latency_ms: latency.as_millis() as u64,
                                error: Some(format!("Unexpected PING response: {}", response)),
                                connections: state.connections,
                                idle_connections: state.idle_connections,
                            })
                        }
                    }
                    Err(e) => {
                        error!("Redis health check failed: PING error: {}", e);
                        let state = self.state();
                        Ok(RedisHealthCheck {
                            healthy: false,
                            latency_ms: start.elapsed().as_millis() as u64,
                            error: Some(format!("PING failed: {}", e)),
                            connections: state.connections,
                            idle_connections: state.idle_connections,
                        })
                    }
                }
            }
            Err(e) => {
                error!("Redis health check failed: connection error: {}", e);
                let state = self.state();
                Ok(RedisHealthCheck {
                    healthy: false,
                    latency_ms: start.elapsed().as_millis() as u64,
                    error: Some(format!("Connection failed: {}", e)),
                    connections: state.connections,
                    idle_connections: state.idle_connections,
                })
            }
        }
    }
}

/// Result of a Redis health check.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedisHealthCheck {
    /// Whether Redis is healthy and responding
    pub healthy: bool,
    /// Latency of the health check in milliseconds
    pub latency_ms: u64,
    /// Error message if unhealthy
    pub error: Option<String>,
    /// Number of connections in the pool
    pub connections: u32,
    /// Number of idle connections
    pub idle_connections: u32,
}

impl RedisHealthCheck {
    /// Returns a summary of the pool state.
    pub fn pool_summary(&self) -> String {
        format!(
            "connections: {}, idle: {}",
            self.connections, self.idle_connections
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redis_pool_config_default() {
        let config = RedisPoolConfig::default();
        assert_eq!(config.url, "redis://localhost:6379");
        assert_eq!(config.max_connections, 10);
        assert_eq!(config.min_idle, Some(2));
    }

    #[test]
    fn test_redis_health_check_pool_summary() {
        let health = RedisHealthCheck {
            healthy: true,
            latency_ms: 5,
            error: None,
            connections: 5,
            idle_connections: 3,
        };

        let summary = health.pool_summary();
        assert!(summary.contains("connections: 5"));
        assert!(summary.contains("idle: 3"));
    }

    // Integration tests require a running Redis instance
    #[tokio::test]
    #[ignore] // Run with: cargo test -- --ignored
    async fn test_redis_pool_creation() {
        let config = RedisPoolConfig::default();
        let pool = RedisPool::new(config).await;
        assert!(pool.is_ok(), "Failed to create Redis pool: {:?}", pool.err());
    }

    #[tokio::test]
    #[ignore] // Run with: cargo test -- --ignored
    async fn test_redis_pool_get_connection() {
        let config = RedisPoolConfig::default();
        let pool = RedisPool::new(config).await.unwrap();
        let conn = pool.get().await;
        assert!(conn.is_ok(), "Failed to get connection: {:?}", conn.err());
    }

    #[tokio::test]
    #[ignore] // Run with: cargo test -- --ignored
    async fn test_redis_health_check() {
        let config = RedisPoolConfig::default();
        let pool = RedisPool::new(config).await.unwrap();
        let health = pool.health_check().await.unwrap();
        assert!(health.healthy, "Redis health check failed: {:?}", health.error);
        assert!(health.latency_ms < 1000, "Health check took too long");
    }

    #[tokio::test]
    #[ignore] // Run with: cargo test -- --ignored
    async fn test_redis_pool_state() {
        let config = RedisPoolConfig::default();
        let max_connections = config.max_connections;
        let pool = RedisPool::new(config).await.unwrap();
        let state = pool.state();
        assert!(state.connections <= max_connections);
    }
}
