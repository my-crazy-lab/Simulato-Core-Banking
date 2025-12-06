# Event Publisher

Kafka-based event publishing for the Core Banking Ledger system.

## Overview

This crate provides event publishing capabilities using Apache Kafka with the following features:

- **Reliable Delivery**: Idempotent producer with exactly-once semantics
- **Event Schemas**: Strongly-typed event definitions for transactions and audit entries
- **Delivery Confirmation**: Async/await-based delivery with confirmation handling
- **Observability**: Integrated tracing for event publishing operations
- **Compression**: Configurable compression (snappy, gzip, lz4, zstd)

## Event Types

### TransactionCreatedEvent
Emitted when a new transaction is created and committed to the ledger.

### TransactionReversedEvent
Emitted when a transaction is reversed (full or partial reversal).

### AuditEntryCreatedEvent
Emitted when a new audit entry is added to the immutable audit trail.

## Usage

```rust
use event_publisher::{EventPublisher, EventPublisherConfig, TransactionCreatedEvent};

// Create publisher
let config = EventPublisherConfig {
    brokers: "kafka1:9092,kafka2:9092".to_string(),
    ..Default::default()
};

let publisher = EventPublisher::new(config)?;

// Publish transaction event
let event = TransactionCreatedEvent::from(&transaction);
publisher.publish_transaction_event(&event).await?;

// Publish audit event
let event = AuditEntryCreatedEvent::from(&audit_entry);
publisher.publish_audit_event(&event).await?;

// Flush pending messages
publisher.flush(10).await?;
```

## Configuration

- `brokers`: Kafka broker addresses (comma-separated)
- `client_id`: Client identifier for the producer
- `transaction_topic`: Topic for transaction events (default: `banking.transactions`)
- `audit_topic`: Topic for audit events (default: `banking.audit`)
- `delivery_timeout_secs`: Timeout for message delivery (default: 30)
- `max_retries`: Number of retries for failed deliveries (default: 3)
- `enable_idempotence`: Enable idempotent producer (default: true)
- `compression_type`: Compression algorithm (default: snappy)
- `max_in_flight`: Maximum in-flight requests per connection (default: 5)

## Event Schema

All events are serialized to JSON with the following structure:

```json
{
  "event_id": "uuid",
  "timestamp": "2024-01-15T10:30:00Z",
  "event_type": "transaction.created",
  ...event-specific fields...
}
```

Kafka message headers include:
- `event_type`: Type of the event
- `event_id`: Unique event identifier
- `content_type`: application/json
- `schema_version`: 1.0

## Requirements

Validates Requirements 5.1 (audit event publishing) and 7.1 (transaction serialization).
