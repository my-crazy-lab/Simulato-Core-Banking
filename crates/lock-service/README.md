# Lock Service

Distributed locking and idempotency key management using Redis for the Core Banking Ledger system.

## Features

### Redis Connection Pool (`redis_pool.rs`)
- Connection pooling with bb8 for efficient Redis connection management
- Configurable pool size, timeouts, and connection lifecycle
- Health check functionality with latency monitoring
- Automatic connection recovery and management

### Distributed Lock Manager (`lock_manager.rs`)
- Exclusive lock acquisition using Redis SET NX EX for atomic operations
- Token-based lock release using Lua scripts for safety
- Lock TTL extension for long-running operations
- Multi-lock acquisition in deadlock-safe order (lexicographic ordering)
- Lock status queries with remaining TTL information

### Idempotency Manager (`idempotency.rs`)
- Idempotency key registration with configurable TTL
- Status tracking: InProgress, Completed, Failed
- Result hash storage for completed operations
- Retry support for failed operations
- Automatic expiration of old keys

## Property-Based Tests

The service includes comprehensive property-based tests using proptest:

### Property 7: Idempotency Guarantee
- **Validates Requirements 4.1, 4.2**
- Ensures duplicate requests return identical results
- Verifies at most one transaction is created per idempotency key
- Tests retry behavior after failures
- Validates independence of different idempotency keys

## Usage

### Redis Pool Setup

```rust
use lock_service::{RedisPool, RedisPoolConfig};

let config = RedisPoolConfig {
    url: "redis://localhost:6379".to_string(),
    max_connections: 10,
    min_idle: Some(2),
    connection_timeout: Duration::from_secs(5),
    max_lifetime: Some(Duration::from_secs(1800)),
    idle_timeout: Some(Duration::from_secs(600)),
};

let pool = RedisPool::new(config).await?;
```

### Lock Manager

```rust
use lock_service::LockManager;
use domain::lock::LockRequest;

let manager = LockManager::new(pool);

// Acquire a lock
let request = LockRequest::exclusive("account:123", "service-1")
    .with_timeout(Duration::from_secs(5))
    .with_ttl(Duration::from_secs(60));

let result = manager.acquire_lock(request).await?;

if let Some(lock) = result.lock() {
    // Do work while holding the lock
    
    // Release the lock
    manager.release_lock(&lock.resource_id, lock.lock_token, &lock.holder_id).await?;
}
```

### Multi-Lock Acquisition

```rust
use domain::lock::MultiLockRequest;

// Locks are automatically acquired in sorted order to prevent deadlocks
let resources = vec!["account:789", "account:123", "account:456"];
let multi_request = MultiLockRequest::exclusive(resources, "service-1");

let locks = manager.acquire_multi_lock(multi_request).await?;

// Do work with all locks held

// Release all locks
manager.release_multi_lock(locks).await?;
```

### Idempotency Manager

```rust
use lock_service::IdempotencyManager;

let manager = IdempotencyManager::new(pool, Duration::from_secs(86400)); // 24 hour TTL

// Register idempotency key
let info = manager.register_idempotency_key("request-123", None).await?;

// Process the request...

// Mark as completed
manager.mark_completed("request-123", transaction_id, "result-hash").await?;

// Or mark as failed for retry
manager.mark_failed("request-123", "Error message").await?;
```

## Testing

Run unit tests (non-Redis tests):
```bash
cargo test -p lock-service
```

Run integration tests (requires Redis):
```bash
cargo test -p lock-service -- --ignored
```

Run property-based tests (requires Redis):
```bash
cargo test -p lock-service prop_idempotency -- --ignored
```

## Requirements Validation

This implementation satisfies the following requirements from the design document:

- **Requirement 0.2**: Uses Tokio runtime with async operations
- **Requirement 4.1, 4.2**: Idempotency key checking and duplicate prevention
- **Requirement 4.4, 4.5**: Failed request retry and status tracking
- **Requirement 8.1, 8.2**: Lock acquisition with timeout and automatic expiration
- **Requirement 8.5**: Deadlock prevention through ordered lock acquisition
- **Requirement 8.6, 8.7**: Lock renewal and token-based release

## Architecture Notes

### Deadlock Prevention

The lock manager prevents deadlocks by ensuring all multi-lock acquisitions happen in a consistent lexicographic order. This is implemented in the `domain::lock` module with the `order_resources_for_locking` function and enforced by `MultiLockRequest`.

### Atomic Operations

- Lock acquisition uses Redis `SET NX EX` for atomic set-if-not-exists with expiration
- Lock release uses Lua scripts to atomically verify the token before deletion
- Lock extension uses Lua scripts to atomically verify and update TTL

### Idempotency Guarantees

The idempotency manager ensures:
1. First registration succeeds and marks key as InProgress
2. Duplicate registrations while InProgress return conflict error
3. Completed keys cannot be re-registered
4. Failed keys can be retried with the same key
5. All state transitions are atomic via Redis operations

## Future Enhancements

- Shared lock support (currently only exclusive locks)
- Lock queue implementation with BRPOPLPUSH
- Distributed lock metrics and monitoring
- Lock holder heartbeat for automatic renewal
- Priority-based lock acquisition
