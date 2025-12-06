//! Lock manager implementation using Redis for distributed locking.
//!
//! This module provides distributed lock acquisition, release, and renewal
//! using Redis with SET NX EX for atomic operations and Lua scripts for
//! safe token-based release.

use crate::redis_pool::RedisPool;
use anyhow::{Context, Result};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use domain::lock::{
    DistributedLock, LockError, LockRequest, LockResult, LockStatus, LockType,
    MultiLockRequest,
};
use redis::AsyncCommands;
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

/// Errors that can occur during lock manager operations.
#[derive(Debug, Error)]
pub enum LockManagerError {
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    #[error("Lock error: {0}")]
    Lock(#[from] LockError),

    #[error("Pool error: {0}")]
    Pool(#[from] anyhow::Error),

    #[error("Invalid operation: {0}")]
    InvalidOperation(String),
}

/// Distributed lock manager using Redis.
pub struct LockManager {
    pool: RedisPool,
}

impl LockManager {
    /// Creates a new lock manager with the given Redis pool.
    pub fn new(pool: RedisPool) -> Self {
        Self { pool }
    }

    /// Acquires a lock on a resource.
    ///
    /// Uses Redis SET NX EX for atomic lock acquisition with automatic expiration.
    ///
    /// # Errors
    ///
    /// Returns an error if Redis operations fail or if the lock cannot be acquired
    /// within the timeout period.
    pub async fn acquire_lock(&self, request: LockRequest) -> Result<LockResult, LockManagerError> {
        let start = std::time::Instant::now();
        let lock_key = format!("lock:{}", request.resource_id);
        let lock_token = Uuid::new_v4();
        let ttl_secs = request.ttl.as_secs();

        debug!(
            "Attempting to acquire {:?} lock on '{}' for holder '{}' (timeout: {:?}, ttl: {:?})",
            request.lock_type, request.resource_id, request.holder_id, request.timeout, request.ttl
        );

        // For shared locks, we use a different strategy (not implemented in this basic version)
        if request.lock_type == LockType::Shared {
            return Err(LockManagerError::InvalidOperation(
                "Shared locks not yet implemented".to_string(),
            ));
        }

        // Try to acquire the lock with retries until timeout
        loop {
            let mut conn = self.pool.get().await?;

            // Try SET NX EX - set if not exists with expiration
            let lock_value = format!("{}:{}", request.holder_id, lock_token);
            let result: Result<bool, redis::RedisError> = redis::cmd("SET")
                .arg(&lock_key)
                .arg(&lock_value)
                .arg("NX") // Only set if not exists
                .arg("EX") // Set expiration in seconds
                .arg(ttl_secs)
                .query_async(&mut *conn)
                .await;

            match result {
                Ok(true) => {
                    // Lock acquired successfully
                    let acquired_at = Utc::now();
                    let expires_at = acquired_at + ChronoDuration::seconds(ttl_secs as i64);

                    info!(
                        "Lock acquired on '{}' by '{}' (token: {}, expires: {})",
                        request.resource_id, request.holder_id, lock_token, expires_at
                    );

                    return Ok(LockResult::Acquired(DistributedLock {
                        resource_id: request.resource_id,
                        lock_token,
                        holder_id: request.holder_id,
                        acquired_at,
                        expires_at,
                        lock_type: request.lock_type,
                    }));
                }
                Ok(false) => {
                    // Lock is held by someone else
                    if start.elapsed() >= request.timeout {
                        // Timeout reached
                        let current_holder = self.get_lock_holder(&lock_key, &mut conn).await;
                        warn!(
                            "Lock acquisition timeout for '{}' after {:?}",
                            request.resource_id,
                            start.elapsed()
                        );

                        return Ok(LockResult::Timeout {
                            resource_id: request.resource_id,
                            current_holder,
                            queue_depth: 0, // We don't implement queuing in this basic version
                        });
                    }

                    // Wait a bit before retrying
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(e) => {
                    error!("Redis error during lock acquisition: {}", e);
                    return Err(LockManagerError::Redis(e));
                }
            }
        }
    }

    /// Releases a lock using a Lua script to verify the token.
    ///
    /// This ensures that only the lock holder can release the lock.
    ///
    /// # Errors
    ///
    /// Returns an error if Redis operations fail or if the token is invalid.
    pub async fn release_lock(
        &self,
        resource_id: &str,
        lock_token: Uuid,
        holder_id: &str,
    ) -> Result<(), LockManagerError> {
        let lock_key = format!("lock:{}", resource_id);
        let lock_value = format!("{}:{}", holder_id, lock_token);

        debug!(
            "Releasing lock on '{}' by '{}' (token: {})",
            resource_id, holder_id, lock_token
        );

        let mut conn = self.pool.get().await?;

        // Lua script to atomically check token and delete if it matches
        let script = r#"
            if redis.call("GET", KEYS[1]) == ARGV[1] then
                return redis.call("DEL", KEYS[1])
            else
                return 0
            end
        "#;

        let result: i32 = redis::Script::new(script)
            .key(&lock_key)
            .arg(&lock_value)
            .invoke_async(&mut *conn)
            .await
            .context("Failed to execute release lock script")?;

        if result == 1 {
            info!("Lock released on '{}' by '{}'", resource_id, holder_id);
            Ok(())
        } else {
            warn!(
                "Failed to release lock on '{}': invalid token or already released",
                resource_id
            );
            Err(LockManagerError::Lock(LockError::InvalidToken {
                resource_id: resource_id.to_string(),
            }))
        }
    }

    /// Extends the TTL of an existing lock.
    ///
    /// Only the lock holder with the correct token can extend the lock.
    ///
    /// # Errors
    ///
    /// Returns an error if Redis operations fail or if the token is invalid.
    pub async fn extend_lock(
        &self,
        resource_id: &str,
        lock_token: Uuid,
        holder_id: &str,
        additional_ttl: Duration,
    ) -> Result<DateTime<Utc>, LockManagerError> {
        let lock_key = format!("lock:{}", resource_id);
        let lock_value = format!("{}:{}", holder_id, lock_token);
        let ttl_secs = additional_ttl.as_secs();

        debug!(
            "Extending lock on '{}' by '{}' (token: {}, additional TTL: {:?})",
            resource_id, holder_id, lock_token, additional_ttl
        );

        let mut conn = self.pool.get().await?;

        // Lua script to atomically check token and extend TTL if it matches
        let script = r#"
            if redis.call("GET", KEYS[1]) == ARGV[1] then
                redis.call("EXPIRE", KEYS[1], ARGV[2])
                return redis.call("TTL", KEYS[1])
            else
                return -1
            end
        "#;

        let result: i64 = redis::Script::new(script)
            .key(&lock_key)
            .arg(&lock_value)
            .arg(ttl_secs)
            .invoke_async(&mut *conn)
            .await
            .context("Failed to execute extend lock script")?;

        if result > 0 {
            let new_expires_at = Utc::now() + ChronoDuration::seconds(result);
            info!(
                "Lock extended on '{}' by '{}', new expiry: {}",
                resource_id, holder_id, new_expires_at
            );
            Ok(new_expires_at)
        } else {
            warn!(
                "Failed to extend lock on '{}': invalid token or already released",
                resource_id
            );
            Err(LockManagerError::Lock(LockError::InvalidToken {
                resource_id: resource_id.to_string(),
            }))
        }
    }

    /// Gets the status of a lock.
    ///
    /// # Errors
    ///
    /// Returns an error if Redis operations fail.
    pub async fn get_lock_status(&self, resource_id: &str) -> Result<LockStatus, LockManagerError> {
        let lock_key = format!("lock:{}", resource_id);
        let mut conn = self.pool.get().await?;

        let value: Option<String> = conn.get(&lock_key).await?;

        match value {
            Some(lock_value) => {
                let ttl: i64 = conn.ttl(&lock_key).await?;
                let holder = lock_value.split(':').next().map(|s| s.to_string());

                Ok(LockStatus {
                    resource_id: resource_id.to_string(),
                    is_locked: true,
                    current_holder: holder,
                    queue_depth: 0, // Not implemented in basic version
                    remaining_ttl: if ttl > 0 {
                        Some(Duration::from_secs(ttl as u64))
                    } else {
                        None
                    },
                    lock_type: Some(LockType::Exclusive),
                    metadata: None,
                })
            }
            None => Ok(LockStatus {
                resource_id: resource_id.to_string(),
                is_locked: false,
                current_holder: None,
                queue_depth: 0,
                remaining_ttl: None,
                lock_type: None,
                metadata: None,
            }),
        }
    }

    /// Acquires multiple locks in a deadlock-safe order.
    ///
    /// The locks are acquired in lexicographic order of resource IDs to prevent
    /// circular wait conditions.
    ///
    /// # Errors
    ///
    /// Returns an error if any lock cannot be acquired. If an error occurs,
    /// all previously acquired locks are released.
    pub async fn acquire_multi_lock(
        &self,
        request: MultiLockRequest,
    ) -> Result<Vec<DistributedLock>, LockManagerError> {
        let mut acquired_locks = Vec::new();

        debug!(
            "Acquiring {} locks in order for holder '{}'",
            request.len(),
            request.holder_id
        );

        // Acquire locks in order (already sorted by MultiLockRequest)
        for lock_request in request.requests() {
            match self.acquire_lock(lock_request.clone()).await? {
                LockResult::Acquired(lock) | LockResult::AlreadyHeld(lock) => {
                    acquired_locks.push(lock);
                }
                LockResult::Timeout { resource_id, .. } => {
                    // Failed to acquire a lock - release all previously acquired locks
                    warn!(
                        "Failed to acquire lock on '{}', releasing {} previously acquired locks",
                        resource_id,
                        acquired_locks.len()
                    );

                    for lock in acquired_locks {
                        if let Err(e) = self
                            .release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id)
                            .await
                        {
                            error!("Failed to release lock during rollback: {}", e);
                        }
                    }

                    return Err(LockManagerError::Lock(LockError::Timeout { resource_id }));
                }
            }
        }

        info!(
            "Successfully acquired {} locks for holder '{}'",
            acquired_locks.len(),
            request.holder_id
        );

        Ok(acquired_locks)
    }

    /// Releases multiple locks.
    ///
    /// # Errors
    ///
    /// Returns an error if any lock release fails. Continues attempting to
    /// release all locks even if some fail.
    pub async fn release_multi_lock(&self, locks: Vec<DistributedLock>) -> Result<(), LockManagerError> {
        let mut errors = Vec::new();

        debug!("Releasing {} locks", locks.len());

        for lock in locks {
            if let Err(e) = self
                .release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id)
                .await
            {
                error!("Failed to release lock on '{}': {}", lock.resource_id, e);
                errors.push(e);
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.into_iter().next().unwrap())
        }
    }

    /// Helper to get the current lock holder from Redis.
    async fn get_lock_holder(
        &self,
        lock_key: &str,
        conn: &mut bb8::PooledConnection<'_, bb8_redis::RedisConnectionManager>,
    ) -> Option<String> {
        match conn.get::<_, Option<String>>(lock_key).await {
            Ok(Some(value)) => value.split(':').next().map(|s| s.to_string()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redis_pool::RedisPoolConfig;

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_acquire_and_release_lock() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = LockManager::new(pool);

        let request = LockRequest::exclusive("test:resource:1", "test-holder")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(10));

        // Acquire lock
        let result = manager.acquire_lock(request).await.unwrap();
        assert!(result.is_acquired());

        let lock = result.lock().unwrap();
        assert_eq!(lock.resource_id, "test:resource:1");
        assert_eq!(lock.holder_id, "test-holder");

        // Release lock
        manager
            .release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id)
            .await
            .unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_lock_timeout() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = LockManager::new(pool);

        // Acquire first lock
        let request1 = LockRequest::exclusive("test:resource:2", "holder-1")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(10));

        let result1 = manager.acquire_lock(request1).await.unwrap();
        assert!(result1.is_acquired());

        // Try to acquire same lock with short timeout
        let request2 = LockRequest::exclusive("test:resource:2", "holder-2")
            .with_timeout(Duration::from_millis(100))
            .with_ttl(Duration::from_secs(10));

        let result2 = manager.acquire_lock(request2).await.unwrap();
        assert!(!result2.is_acquired());

        // Cleanup
        let lock1 = result1.lock().unwrap();
        manager
            .release_lock(&lock1.resource_id, lock1.lock_token, &lock1.holder_id)
            .await
            .unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_extend_lock() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = LockManager::new(pool);

        let request = LockRequest::exclusive("test:resource:3", "test-holder")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(5));

        let result = manager.acquire_lock(request).await.unwrap();
        let lock = result.lock().unwrap();

        // Extend the lock
        let new_expiry = manager
            .extend_lock(
                &lock.resource_id,
                lock.lock_token,
                &lock.holder_id,
                Duration::from_secs(10),
            )
            .await
            .unwrap();

        assert!(new_expiry > lock.expires_at);

        // Cleanup
        manager
            .release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id)
            .await
            .unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_get_lock_status() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = LockManager::new(pool);

        // Check unlocked resource
        let status = manager.get_lock_status("test:resource:4").await.unwrap();
        assert!(!status.is_locked);

        // Acquire lock
        let request = LockRequest::exclusive("test:resource:4", "test-holder")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(10));

        let result = manager.acquire_lock(request).await.unwrap();
        let lock = result.lock().unwrap();

        // Check locked resource
        let status = manager.get_lock_status("test:resource:4").await.unwrap();
        assert!(status.is_locked);
        assert_eq!(status.current_holder, Some("test-holder".to_string()));
        assert!(status.remaining_ttl.is_some());

        // Cleanup
        manager
            .release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id)
            .await
            .unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_acquire_multi_lock() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = LockManager::new(pool);

        let resources = vec!["test:multi:c", "test:multi:a", "test:multi:b"];
        let multi_request = MultiLockRequest::exclusive(resources, "multi-holder")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(10));

        // Acquire all locks
        let locks = manager.acquire_multi_lock(multi_request).await.unwrap();
        assert_eq!(locks.len(), 3);

        // Verify they were acquired in sorted order
        assert_eq!(locks[0].resource_id, "test:multi:a");
        assert_eq!(locks[1].resource_id, "test:multi:b");
        assert_eq!(locks[2].resource_id, "test:multi:c");

        // Release all locks
        manager.release_multi_lock(locks).await.unwrap();
    }

    #[tokio::test]
    #[ignore] // Requires Redis
    async fn test_invalid_token_release() {
        let pool = RedisPool::new(RedisPoolConfig::default()).await.unwrap();
        let manager = LockManager::new(pool);

        let request = LockRequest::exclusive("test:resource:5", "holder-1")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(10));

        let result = manager.acquire_lock(request).await.unwrap();
        let lock = result.lock().unwrap();

        // Try to release with wrong token
        let wrong_token = Uuid::new_v4();
        let release_result = manager
            .release_lock(&lock.resource_id, wrong_token, &lock.holder_id)
            .await;

        assert!(release_result.is_err());

        // Cleanup with correct token
        manager
            .release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id)
            .await
            .unwrap();
    }
}

