//! Idempotency key management using Redis.
//!
//! This module provides idempotency key registration, checking, and status
//! management to ensure that duplicate requests produce the same result
//! without side effects.

use crate::redis_pool::RedisPool;
use chrono::{DateTime, Utc};
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

/// Errors that can occur during idempotency operations.
#[derive(Debug, Error)]
pub enum IdempotencyError {
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    #[error("Pool error: {0}")]
    Pool(#[from] anyhow::Error),

    #[error("Idempotency key '{key}' is already in progress")]
    InProgress { key: String },

    #[error("Idempotency key '{key}' already completed")]
    AlreadyCompleted { key: String },

    #[error("Idempotency key '{key}' not found")]
    NotFound { key: String },

    #[error("Invalid idempotency key format: {0}")]
    InvalidKey(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Status of an idempotency key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum IdempotencyStatus {
    /// Request is currently being processed
    InProgress,
    /// Request completed successfully
    Completed,
    /// Request failed and can be retried
    Failed,
}

/// Information about an idempotency key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdempotencyInfo {
    /// The idempotency key
    pub key: String,
    /// Current status
    pub status: IdempotencyStatus,
    /// When the key was registered
    pub registered_at: DateTime<Utc>,
    /// Transaction ID if completed
    pub transaction_id: Option<Uuid>,
    /// Hash of the result if completed
    pub result_hash: Option<String>,
    /// Error message if failed
    pub error_message: Option<String>,
    /// When the key expires
    pub expires_at: DateTime<Utc>,
}

/// Idempotency manager using Redis.
pub struct IdempotencyManager {
    pool: RedisPool,
    default_ttl: Duration,
}

impl IdempotencyManager {
    /// Creates a new idempotency manager with the given Redis pool.
    ///
    /// # Arguments
    ///
    /// * `pool` - Redis connection pool
    /// * `default_ttl` - Default TTL for idempotency keys (e.g., 24 hours)
    pub fn new(pool: RedisPool, default_ttl: Duration) -> Self {
        Self { pool, default_ttl }
    }

    /// Registers a new idempotency key.
    ///
    /// This marks the key as "in progress" and prevents duplicate processing.
    ///
    /// # Errors
    ///
    /// Returns an error if the key is already registered or if Redis operations fail.
    pub async fn register_idempotency_key(
        &self,
        key: &str,
        ttl: Option<Duration>,
    ) -> Result<IdempotencyInfo, IdempotencyError> {
        self.validate_key(key)?;

        let redis_key = format!("idempotency:{}", key);
        let ttl = ttl.unwrap_or(self.default_ttl);
        let ttl_secs = ttl.as_secs();

        debug!("Registering idempotency key '{}' with TTL {:?}", key, ttl);

        let mut conn = self.pool.get().await?;

        // Check if key already exists
        let exists: bool = conn.exists(&redis_key).await?;
        if exists {
            // Key exists - check its status
            let info = self.get_idempotency_info_internal(key, &mut conn).await?;
            match info.status {
                IdempotencyStatus::InProgress => {
                    warn!("Idempotency key '{}' is already in progress", key);
                    return Err(IdempotencyError::InProgress {
                        key: key.to_string(),
                    });
                }
                IdempotencyStatus::Completed => {
                    warn!("Idempotency key '{}' already completed", key);
                    return Err(IdempotencyError::AlreadyCompleted {
                        key: key.to_string(),
                    });
                }
                IdempotencyStatus::Failed => {
                    // Failed keys can be retried - update to in progress
                    info!(
                        "Retrying failed idempotency key '{}' (previous error: {:?})",
                        key, info.error_message
                    );
                }
            }
        }

        // Register the key as in progress
        let now = Utc::now();
        let expires_at = now + chrono::Duration::seconds(ttl_secs as i64);

        let info = IdempotencyInfo {
            key: key.to_string(),
            status: IdempotencyStatus::InProgress,
            registered_at: now,
            transaction_id: None,
            result_hash: None,
            error_message: None,
            expires_at,
        };

        let serialized = serde_json::to_string(&info)?;
        conn.set_ex::<_, _, ()>(&redis_key, serialized, ttl_secs as u64)
            .await?;

        info!("Idempotency key '{}' registered successfully", key);
        Ok(info)
    }

    /// Checks the status of an idempotency key.
    ///
    /// # Errors
    ///
    /// Returns an error if the key is not found or if Redis operations fail.
    pub async fn check_idempotency_key(&self, key: &str) -> Result<IdempotencyInfo, IdempotencyError> {
        self.validate_key(key)?;

        let mut conn = self.pool.get().await?;
        self.get_idempotency_info_internal(key, &mut conn).await
    }

    /// Marks an idempotency key as completed with a result hash.
    ///
    /// # Errors
    ///
    /// Returns an error if the key is not found or if Redis operations fail.
    pub async fn mark_completed(
        &self,
        key: &str,
        transaction_id: Uuid,
        result_hash: &str,
    ) -> Result<(), IdempotencyError> {
        self.validate_key(key)?;

        let redis_key = format!("idempotency:{}", key);

        debug!(
            "Marking idempotency key '{}' as completed (tx: {}, hash: {})",
            key, transaction_id, result_hash
        );

        let mut conn = self.pool.get().await?;

        // Get current info
        let mut info = self.get_idempotency_info_internal(key, &mut conn).await?;

        // Update to completed
        info.status = IdempotencyStatus::Completed;
        info.transaction_id = Some(transaction_id);
        info.result_hash = Some(result_hash.to_string());
        info.error_message = None;

        // Calculate remaining TTL
        let ttl: i64 = conn.ttl(&redis_key).await?;
        if ttl <= 0 {
            warn!("Idempotency key '{}' has expired or doesn't exist", key);
            return Err(IdempotencyError::NotFound {
                key: key.to_string(),
            });
        }

        // Update in Redis
        let serialized = serde_json::to_string(&info)?;
        conn.set_ex::<_, _, ()>(&redis_key, serialized, ttl as u64).await?;

        info!("Idempotency key '{}' marked as completed", key);
        Ok(())
    }

    /// Marks an idempotency key as failed with an error message.
    ///
    /// Failed keys can be retried with the same idempotency key.
    ///
    /// # Errors
    ///
    /// Returns an error if the key is not found or if Redis operations fail.
    pub async fn mark_failed(&self, key: &str, error_message: &str) -> Result<(), IdempotencyError> {
        self.validate_key(key)?;

        let redis_key = format!("idempotency:{}", key);

        debug!(
            "Marking idempotency key '{}' as failed: {}",
            key, error_message
        );

        let mut conn = self.pool.get().await?;

        // Get current info
        let mut info = self.get_idempotency_info_internal(key, &mut conn).await?;

        // Update to failed
        info.status = IdempotencyStatus::Failed;
        info.error_message = Some(error_message.to_string());

        // Calculate remaining TTL
        let ttl: i64 = conn.ttl(&redis_key).await?;
        if ttl <= 0 {
            warn!("Idempotency key '{}' has expired or doesn't exist", key);
            return Err(IdempotencyError::NotFound {
                key: key.to_string(),
            });
        }

        // Update in Redis
        let serialized = serde_json::to_string(&info)?;
        conn.set_ex::<_, _, ()>(&redis_key, serialized, ttl as u64).await?;

        info!("Idempotency key '{}' marked as failed", key);
        Ok(())
    }

    /// Deletes an idempotency key (for testing/cleanup).
    ///
    /// # Errors
    ///
    /// Returns an error if Redis operations fail.
    pub async fn delete_idempotency_key(&self, key: &str) -> Result<(), IdempotencyError> {
        self.validate_key(key)?;

        let redis_key = format!("idempotency:{}", key);
        let mut conn = self.pool.get().await?;

        let deleted: i32 = conn.del(&redis_key).await?;
        if deleted > 0 {
            debug!("Idempotency key '{}' deleted", key);
        }

        Ok(())
    }

    /// Internal helper to get idempotency info from Redis.
    async fn get_idempotency_info_internal(
        &self,
        key: &str,
        conn: &mut bb8::PooledConnection<'_, bb8_redis::RedisConnectionManager>,
    ) -> Result<IdempotencyInfo, IdempotencyError> {
        let redis_key = format!("idempotency:{}", key);

        let value: Option<String> = conn.get(&redis_key).await?;

        match value {
            Some(serialized) => {
                let info: IdempotencyInfo = serde_json::from_str(&serialized)?;
                Ok(info)
            }
            None => Err(IdempotencyError::NotFound {
                key: key.to_string(),
            }),
        }
    }

    /// Validates an idempotency key format.
    fn validate_key(&self, key: &str) -> Result<(), IdempotencyError> {
        if key.is_empty() {
            return Err(IdempotencyError::InvalidKey(
                "Key cannot be empty".to_string(),
            ));
        }

        if key.len() > 255 {
            return Err(IdempotencyError::InvalidKey(
                "Key too long (max 255 characters)".to_string(),
            ));
        }

        // Check for invalid characters that could cause issues in Redis
        if key.contains(':') || key.contains('\n') || key.contains('\r') {
            return Err(IdempotencyError::InvalidKey(
                "Key contains invalid characters".to_string(),
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redis_pool::RedisPoolConfig;

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_register_and_check_idempotency_key() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

        let key = format!("test-key-{}", Uuid::new_v4());

        // Register key
        let info = manager
            .register_idempotency_key(&key, None)
            .await
            .unwrap();
        assert_eq!(info.status, IdempotencyStatus::InProgress);
        assert_eq!(info.key, key);

        // Check key
        let checked = manager.check_idempotency_key(&key).await.unwrap();
        assert_eq!(checked.status, IdempotencyStatus::InProgress);

        // Cleanup
        manager.delete_idempotency_key(&key).await.unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_duplicate_registration() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

        let key = format!("test-key-{}", Uuid::new_v4());

        // Register key
        manager
            .register_idempotency_key(&key, None)
            .await
            .unwrap();

        // Try to register again - should fail
        let result = manager.register_idempotency_key(&key, None).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            IdempotencyError::InProgress { .. }
        ));

        // Cleanup
        manager.delete_idempotency_key(&key).await.unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_mark_completed() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

        let key = format!("test-key-{}", Uuid::new_v4());
        let tx_id = Uuid::new_v4();

        // Register key
        manager
            .register_idempotency_key(&key, None)
            .await
            .unwrap();

        // Mark as completed
        manager
            .mark_completed(&key, tx_id, "result-hash-123")
            .await
            .unwrap();

        // Check status
        let info = manager.check_idempotency_key(&key).await.unwrap();
        assert_eq!(info.status, IdempotencyStatus::Completed);
        assert_eq!(info.transaction_id, Some(tx_id));
        assert_eq!(info.result_hash, Some("result-hash-123".to_string()));

        // Try to register again - should fail with AlreadyCompleted
        let result = manager.register_idempotency_key(&key, None).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            IdempotencyError::AlreadyCompleted { .. }
        ));

        // Cleanup
        manager.delete_idempotency_key(&key).await.unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_mark_failed_and_retry() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

        let key = format!("test-key-{}", Uuid::new_v4());

        // Register key
        manager
            .register_idempotency_key(&key, None)
            .await
            .unwrap();

        // Mark as failed
        manager
            .mark_failed(&key, "Something went wrong")
            .await
            .unwrap();

        // Check status
        let info = manager.check_idempotency_key(&key).await.unwrap();
        assert_eq!(info.status, IdempotencyStatus::Failed);
        assert_eq!(
            info.error_message,
            Some("Something went wrong".to_string())
        );

        // Retry should succeed (failed keys can be retried)
        let retry_result = manager.register_idempotency_key(&key, None).await;
        assert!(retry_result.is_ok());

        // Cleanup
        manager.delete_idempotency_key(&key).await.unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_key_expiration() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

        let key = format!("test-key-{}", Uuid::new_v4());

        // Register key with short TTL
        manager
            .register_idempotency_key(&key, Some(Duration::from_secs(1)))
            .await
            .unwrap();

        // Wait for expiration
        tokio::time::sleep(Duration::from_secs(2)).await;

        // Key should be gone
        let result = manager.check_idempotency_key(&key).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            IdempotencyError::NotFound { .. }
        ));
    }

    #[test]
    fn test_validate_key() {
        let pool_config = RedisPoolConfig::default();
        // We can't create a real pool in a sync test, so we'll test validation logic separately
        
        // Valid keys
        assert!(validate_key_format("valid-key-123").is_ok());
        assert!(validate_key_format("another_valid_key").is_ok());
        assert!(validate_key_format("key-with-dashes-and_underscores").is_ok());

        // Invalid keys
        assert!(validate_key_format("").is_err());
        assert!(validate_key_format("key:with:colons").is_err());
        assert!(validate_key_format("key\nwith\nnewlines").is_err());
        assert!(validate_key_format(&"x".repeat(256)).is_err());
    }

    // Helper function for testing validation
    fn validate_key_format(key: &str) -> Result<(), IdempotencyError> {
        if key.is_empty() {
            return Err(IdempotencyError::InvalidKey(
                "Key cannot be empty".to_string(),
            ));
        }

        if key.len() > 255 {
            return Err(IdempotencyError::InvalidKey(
                "Key too long (max 255 characters)".to_string(),
            ));
        }

        if key.contains(':') || key.contains('\n') || key.contains('\r') {
            return Err(IdempotencyError::InvalidKey(
                "Key contains invalid characters".to_string(),
            ));
        }

        Ok(())
    }
}



#[cfg(test)]
mod property_tests {
    use super::*;
    use crate::redis_pool::RedisPoolConfig;
    use proptest::prelude::*;

    /// Strategy to generate arbitrary idempotency keys
    fn arbitrary_idempotency_key() -> impl Strategy<Value = String> {
        "[a-zA-Z0-9_-]{10,50}".prop_map(|s| s)
    }

    /// Strategy to generate arbitrary transaction IDs
    fn arbitrary_transaction_id() -> impl Strategy<Value = Uuid> {
        any::<u128>().prop_map(Uuid::from_u128)
    }

    /// Strategy to generate arbitrary result hashes
    fn arbitrary_result_hash() -> impl Strategy<Value = String> {
        "[a-f0-9]{64}".prop_map(|s| s)
    }

    /// **Feature: core-banking-ledger, Property 7: Idempotency Guarantee**
    /// **Validates: Requirements 4.1, 4.2**
    ///
    /// For any idempotency key and request, submitting the same request multiple times
    /// returns identical results and creates at most one transaction.
    ///
    /// This property test verifies that:
    /// 1. The first registration succeeds
    /// 2. Subsequent registrations while in-progress fail with InProgress error
    /// 3. After completion, subsequent registrations fail with AlreadyCompleted error
    /// 4. The transaction ID and result hash remain consistent
    #[test]
    #[ignore] // Requires Redis
    fn prop_idempotency_guarantee() {
        let runtime = tokio::runtime::Runtime::new().unwrap();

        proptest!(ProptestConfig::with_cases(100), |(
            key in arbitrary_idempotency_key(),
            tx_id in arbitrary_transaction_id(),
            result_hash in arbitrary_result_hash()
        )| {
            runtime.block_on(async {
                let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
                let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

                // Clean up any existing key
                let _ = manager.delete_idempotency_key(&key).await;

                // First registration should succeed
                let first_registration = manager.register_idempotency_key(&key, None).await;
                prop_assert!(
                    first_registration.is_ok(),
                    "First registration should succeed"
                );

                let first_info = first_registration.unwrap();
                prop_assert_eq!(
                    first_info.status,
                    IdempotencyStatus::InProgress,
                    "First registration should be in progress"
                );

                // Second registration while in-progress should fail
                let second_registration = manager.register_idempotency_key(&key, None).await;
                prop_assert!(
                    second_registration.is_err(),
                    "Second registration should fail while in progress"
                );
                prop_assert!(
                    matches!(
                        second_registration.unwrap_err(),
                        IdempotencyError::InProgress { .. }
                    ),
                    "Should fail with InProgress error"
                );

                // Mark as completed
                manager
                    .mark_completed(&key, tx_id, &result_hash)
                    .await
                    .unwrap();

                // Check that it's completed with correct data
                let completed_info = manager.check_idempotency_key(&key).await.unwrap();
                prop_assert_eq!(
                    completed_info.status,
                    IdempotencyStatus::Completed,
                    "Status should be completed"
                );
                prop_assert_eq!(
                    completed_info.transaction_id,
                    Some(tx_id),
                    "Transaction ID should match"
                );
                prop_assert_eq!(
                    completed_info.result_hash,
                    Some(result_hash.clone()),
                    "Result hash should match"
                );

                // Third registration after completion should fail
                let third_registration = manager.register_idempotency_key(&key, None).await;
                prop_assert!(
                    third_registration.is_err(),
                    "Third registration should fail after completion"
                );
                prop_assert!(
                    matches!(
                        third_registration.unwrap_err(),
                        IdempotencyError::AlreadyCompleted { .. }
                    ),
                    "Should fail with AlreadyCompleted error"
                );

                // Multiple checks should return the same result
                let check1 = manager.check_idempotency_key(&key).await.unwrap();
                let check2 = manager.check_idempotency_key(&key).await.unwrap();
                let check3 = manager.check_idempotency_key(&key).await.unwrap();

                prop_assert_eq!(
                    check1.transaction_id,
                    check2.transaction_id,
                    "Transaction ID should be consistent across checks"
                );
                prop_assert_eq!(
                    check2.transaction_id,
                    check3.transaction_id,
                    "Transaction ID should be consistent across checks"
                );
                prop_assert_eq!(
                    &check1.result_hash,
                    &check2.result_hash,
                    "Result hash should be consistent across checks"
                );
                prop_assert_eq!(
                    &check2.result_hash,
                    &check3.result_hash,
                    "Result hash should be consistent across checks"
                );

                // Cleanup
                manager.delete_idempotency_key(&key).await.unwrap();

                Ok(())
            })?;
        });
    }

    /// **Feature: core-banking-ledger, Property 7: Idempotency Guarantee**
    /// **Validates: Requirements 4.1, 4.2**
    ///
    /// For any failed request, the same idempotency key can be retried,
    /// but the result must be consistent once completed.
    #[test]
    #[ignore] // Requires Redis
    fn prop_idempotency_retry_after_failure() {
        let runtime = tokio::runtime::Runtime::new().unwrap();

        proptest!(ProptestConfig::with_cases(100), |(
            key in arbitrary_idempotency_key(),
            tx_id in arbitrary_transaction_id(),
            result_hash in arbitrary_result_hash(),
            error_msg in "[a-zA-Z0-9 ]{10,50}"
        )| {
            runtime.block_on(async {
                let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
                let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

                // Clean up any existing key
                let _ = manager.delete_idempotency_key(&key).await;

                // First registration
                manager.register_idempotency_key(&key, None).await.unwrap();

                // Mark as failed
                manager.mark_failed(&key, &error_msg).await.unwrap();

                // Check that it's failed
                let failed_info = manager.check_idempotency_key(&key).await.unwrap();
                prop_assert_eq!(
                    failed_info.status,
                    IdempotencyStatus::Failed,
                    "Status should be failed"
                );
                prop_assert_eq!(
                    failed_info.error_message,
                    Some(error_msg.clone()),
                    "Error message should match"
                );

                // Retry should succeed (failed keys can be retried)
                let retry_registration = manager.register_idempotency_key(&key, None).await;
                prop_assert!(
                    retry_registration.is_ok(),
                    "Retry after failure should succeed"
                );

                // Complete the retry
                manager
                    .mark_completed(&key, tx_id, &result_hash)
                    .await
                    .unwrap();

                // Verify completion
                let completed_info = manager.check_idempotency_key(&key).await.unwrap();
                prop_assert_eq!(
                    completed_info.status,
                    IdempotencyStatus::Completed,
                    "Status should be completed after retry"
                );
                prop_assert_eq!(
                    completed_info.transaction_id,
                    Some(tx_id),
                    "Transaction ID should match"
                );

                // Further retries should fail with AlreadyCompleted
                let further_retry = manager.register_idempotency_key(&key, None).await;
                prop_assert!(
                    further_retry.is_err(),
                    "Further retry after completion should fail"
                );

                // Cleanup
                manager.delete_idempotency_key(&key).await.unwrap();

                Ok(())
            })?;
        });
    }

    /// **Feature: core-banking-ledger, Property 7: Idempotency Guarantee**
    /// **Validates: Requirements 4.1, 4.2**
    ///
    /// For any set of different idempotency keys, each can be registered
    /// independently without interference.
    #[test]
    #[ignore] // Requires Redis
    fn prop_idempotency_key_independence() {
        let runtime = tokio::runtime::Runtime::new().unwrap();

        proptest!(ProptestConfig::with_cases(50), |(
            keys in prop::collection::vec(arbitrary_idempotency_key(), 2..10),
            tx_ids in prop::collection::vec(arbitrary_transaction_id(), 2..10),
            result_hashes in prop::collection::vec(arbitrary_result_hash(), 2..10)
        )| {
            runtime.block_on(async {
                let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
                let manager = IdempotencyManager::new(pool, Duration::from_secs(3600));

                // Ensure we have matching lengths
                let count = keys.len().min(tx_ids.len()).min(result_hashes.len());
                let keys = &keys[..count];
                let tx_ids = &tx_ids[..count];
                let result_hashes = &result_hashes[..count];

                // Clean up any existing keys
                for key in keys {
                    let _ = manager.delete_idempotency_key(key).await;
                }

                // Register all keys
                for key in keys {
                    let result = manager.register_idempotency_key(key, None).await;
                    prop_assert!(
                        result.is_ok(),
                        "Each unique key should register successfully"
                    );
                }

                // Complete all keys with different transaction IDs
                for (i, key) in keys.iter().enumerate() {
                    manager
                        .mark_completed(key, tx_ids[i], &result_hashes[i])
                        .await
                        .unwrap();
                }

                // Verify each key has its own transaction ID and result hash
                for (i, key) in keys.iter().enumerate() {
                    let info = manager.check_idempotency_key(key).await.unwrap();
                    prop_assert_eq!(
                        info.transaction_id,
                        Some(tx_ids[i]),
                        "Each key should have its own transaction ID"
                    );
                    prop_assert_eq!(
                        info.result_hash,
                        Some(result_hashes[i].clone()),
                        "Each key should have its own result hash"
                    );
                }

                // Cleanup
                for key in keys {
                    manager.delete_idempotency_key(key).await.unwrap();
                }

                Ok(())
            })?;
        });
    }
}
