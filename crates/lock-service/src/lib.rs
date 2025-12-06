//! Lock Service - Distributed locking and idempotency key management using Redis.
//!
//! This service provides:
//! - Distributed lock acquisition and release with Redis
//! - Idempotency key storage and validation
//! - Deadlock prevention through ordered lock acquisition
//! - Automatic lock expiration and renewal

pub mod redis_pool;
pub mod lock_manager;
pub mod idempotency;

pub use redis_pool::{RedisPool, RedisPoolConfig, RedisHealthCheck};
pub use lock_manager::{LockManager, LockManagerError};
pub use idempotency::{IdempotencyManager, IdempotencyStatus, IdempotencyError};
