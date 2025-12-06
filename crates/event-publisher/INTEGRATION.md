# Event Publisher Integration Guide

This guide explains how to integrate the event publisher with existing services in the Core Banking Ledger system.

## Overview

The event publisher provides Kafka-based event streaming for:
- Transaction lifecycle events (created, reversed)
- Audit trail events (immutable audit log entries)

## Integration Steps

### 1. Add Dependency

Add the event-publisher crate to your service's `Cargo.toml`:

```toml
[dependencies]
event-publisher = { path = "../event-publisher" }
```

### 2. Initialize Publisher

Create an event publisher instance during service initialization:

```rust
use event_publisher::{EventPublisher, EventPublisherConfig};

// Load configuration from environment or config file
let config = EventPublisherConfig {
    brokers: std::env::var("KAFKA_BROKERS")
        .unwrap_or_else(|_| "localhost:9092".to_string()),
    client_id: "ledger-service".to_string(),
    transaction_topic: "banking.transactions".to_string(),
    audit_topic: "banking.audit".to_string(),
    delivery_timeout_secs: 30,
    max_retries: 3,
    enable_idempotence: true,
    compression_type: "snappy".to_string(),
    max_in_flight: 5,
};

let publisher = EventPublisher::new(config)?;
```

### 3. Publish Events

#### Ledger Service Integration

In the ledger service, publish transaction events after successful commits:

```rust
use event_publisher::{TransactionCreatedEvent, TransactionReversedEvent};

// After creating a transaction
let event = TransactionCreatedEvent::from(&transaction);
publisher.publish_transaction_event(&event).await?;

// After reversing a transaction
let reversal_event = TransactionReversedEvent {
    event_id: Uuid::new_v4(),
    timestamp: Utc::now(),
    reversal_transaction_id: reversal_tx.id,
    original_transaction_id: original_tx.id,
    correlation_id: reversal_tx.correlation_id,
    reversal_reason: "Customer request".to_string(),
    is_partial: false,
    reversed_amount: None,
    actor_id: actor_id.to_string(),
    reversed_at: Utc::now(),
};
publisher.publish_transaction_event(&reversal_event).await?;
```

#### Audit Service Integration

In the audit service, publish audit events after creating entries:

```rust
use event_publisher::AuditEntryCreatedEvent;

// After creating an audit entry
let event = AuditEntryCreatedEvent::from(&audit_entry);
publisher.publish_audit_event(&event).await?;
```

### 4. Error Handling

Handle publishing errors appropriately:

```rust
match publisher.publish_transaction_event(&event).await {
    Ok(_) => {
        tracing::info!("Event published successfully");
    }
    Err(e) => {
        tracing::error!("Failed to publish event: {}", e);
        // Decide whether to fail the operation or continue
        // For critical events, you may want to fail the transaction
        // For non-critical events, you may want to log and continue
    }
}
```

### 5. Graceful Shutdown

Flush pending messages during service shutdown:

```rust
// In your shutdown handler
publisher.flush(10).await?;
```

## Configuration

### Environment Variables

```bash
# Kafka broker addresses
KAFKA_BROKERS=kafka1:9092,kafka2:9092,kafka3:9092

# Topic names
KAFKA_TRANSACTION_TOPIC=banking.transactions
KAFKA_AUDIT_TOPIC=banking.audit

# Performance tuning
KAFKA_DELIVERY_TIMEOUT_SECS=30
KAFKA_MAX_RETRIES=3
KAFKA_COMPRESSION_TYPE=snappy
KAFKA_MAX_IN_FLIGHT=5
```

### Docker Compose

Add Kafka to your `docker-compose.yml`:

```yaml
services:
  zookeeper:
    image: confluentinc/cp-zookeeper:7.5.0
    environment:
      ZOOKEEPER_CLIENT_PORT: 2181
      ZOOKEEPER_TICK_TIME: 2000

  kafka:
    image: confluentinc/cp-kafka:7.5.0
    depends_on:
      - zookeeper
    ports:
      - "9092:9092"
    environment:
      KAFKA_BROKER_ID: 1
      KAFKA_ZOOKEEPER_CONNECT: zookeeper:2181
      KAFKA_ADVERTISED_LISTENERS: PLAINTEXT://localhost:9092
      KAFKA_OFFSETS_TOPIC_REPLICATION_FACTOR: 1
      KAFKA_TRANSACTION_STATE_LOG_MIN_ISR: 1
      KAFKA_TRANSACTION_STATE_LOG_REPLICATION_FACTOR: 1
```

## Event Schemas

### TransactionCreatedEvent

```json
{
  "event_id": "550e8400-e29b-41d4-a716-446655440000",
  "timestamp": "2024-01-15T10:30:00Z",
  "transaction_id": "123e4567-e89b-12d3-a456-426614174000",
  "idempotency_key": "idempotency-abc123",
  "correlation_id": "789e0123-e89b-12d3-a456-426614174000",
  "causation_id": null,
  "entries": [
    {
      "id": "entry-1",
      "account_id": "account-1",
      "entry_type": "Debit",
      "amount": "100.00",
      "currency": "USD",
      "description": "Payment",
      "sequence": 0
    }
  ],
  "status": "Committed",
  "metadata": {
    "reference": "REF-001",
    "tags": ["payment"],
    "source_system": "api",
    "actor_id": "user-123"
  },
  "created_at": "2024-01-15T10:30:00Z",
  "committed_at": "2024-01-15T10:30:01Z"
}
```

### TransactionReversedEvent

```json
{
  "event_id": "660e8400-e29b-41d4-a716-446655440000",
  "timestamp": "2024-01-15T11:00:00Z",
  "reversal_transaction_id": "reversal-123",
  "original_transaction_id": "123e4567-e89b-12d3-a456-426614174000",
  "correlation_id": "789e0123-e89b-12d3-a456-426614174000",
  "reversal_reason": "Customer request",
  "is_partial": false,
  "reversed_amount": null,
  "actor_id": "admin-456",
  "reversed_at": "2024-01-15T11:00:00Z"
}
```

### AuditEntryCreatedEvent

```json
{
  "event_id": "770e8400-e29b-41d4-a716-446655440000",
  "timestamp": "2024-01-15T10:30:00Z",
  "audit_entry_id": "audit-123",
  "sequence": 1,
  "action_type": "TransactionCreated",
  "actor_type": "User",
  "actor_id": "user-123",
  "actor_ip": "192.168.1.1",
  "resource_type": "Transaction",
  "resource_id": "123e4567-e89b-12d3-a456-426614174000",
  "previous_hash": "genesis",
  "entry_hash": "abc123def456",
  "created_at": "2024-01-15T10:30:00Z"
}
```

## Monitoring

### Metrics

The event publisher emits tracing spans for:
- Event publishing operations
- Delivery confirmations
- Flush operations

### Kafka Headers

Each message includes headers:
- `event_type`: Type of the event (e.g., "transaction.created")
- `event_id`: Unique event identifier
- `content_type`: "application/json"
- `schema_version`: "1.0"

## Best Practices

1. **Idempotency**: Always use idempotent producer mode (enabled by default)
2. **Error Handling**: Decide on error handling strategy based on event criticality
3. **Batching**: The producer automatically batches messages for efficiency
4. **Compression**: Use snappy compression for good balance of speed and size
5. **Monitoring**: Monitor delivery failures and latency
6. **Graceful Shutdown**: Always flush pending messages before shutdown

## Testing

### Unit Tests

Test event serialization and deserialization:

```rust
#[test]
fn test_event_serialization() {
    let event = TransactionCreatedEvent { /* ... */ };
    let json = event.to_json().unwrap();
    let deserialized: TransactionCreatedEvent = serde_json::from_str(&json).unwrap();
    assert_eq!(event, deserialized);
}
```

### Integration Tests

Use a test Kafka instance or mock:

```rust
#[tokio::test]
async fn test_publish_event() {
    let config = EventPublisherConfig::default();
    let publisher = EventPublisher::new(config).unwrap();
    
    let event = TransactionCreatedEvent { /* ... */ };
    let result = publisher.publish_transaction_event(&event).await;
    
    assert!(result.is_ok());
}
```

## Troubleshooting

### Connection Issues

If you see connection errors:
1. Verify Kafka brokers are accessible
2. Check network connectivity
3. Verify broker addresses in configuration

### Delivery Failures

If messages fail to deliver:
1. Check Kafka broker health
2. Verify topic exists and is writable
3. Check producer configuration (retries, timeout)
4. Monitor Kafka logs for errors

### Performance Issues

If publishing is slow:
1. Increase `max_in_flight` for higher throughput
2. Adjust batch settings
3. Use compression
4. Monitor network latency
