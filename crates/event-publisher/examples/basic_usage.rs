use chrono::Utc;
use event_publisher::{
    AuditEntryCreatedEvent, EventPublisher, EventPublisherConfig, TransactionCreatedEvent,
    TransactionReversedEvent, TransactionMetadataData,
};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::fmt::init();

    // Create event publisher configuration
    let config = EventPublisherConfig {
        brokers: std::env::var("KAFKA_BROKERS").unwrap_or_else(|_| "localhost:9092".to_string()),
        client_id: "example-publisher".to_string(),
        transaction_topic: "banking.transactions".to_string(),
        audit_topic: "banking.audit".to_string(),
        delivery_timeout_secs: 30,
        max_retries: 3,
        enable_idempotence: true,
        compression_type: "snappy".to_string(),
        max_in_flight: 5,
    };

    println!("Creating event publisher...");
    let publisher = EventPublisher::new(config)?;

    // Example 1: Publish a transaction created event
    println!("\n1. Publishing TransactionCreatedEvent...");
    let tx_event = TransactionCreatedEvent {
        event_id: Uuid::new_v4(),
        timestamp: Utc::now(),
        transaction_id: Uuid::new_v4(),
        idempotency_key: format!("idempotency-{}", Uuid::new_v4()),
        correlation_id: Uuid::new_v4(),
        causation_id: None,
        entries: vec![],
        status: domain::transaction::TransactionStatus::Committed,
        metadata: TransactionMetadataData {
            reference: Some("REF-001".to_string()),
            tags: vec!["payment".to_string()],
            source_system: "example".to_string(),
            actor_id: "user-123".to_string(),
        },
        created_at: Utc::now(),
        committed_at: Some(Utc::now()),
    };

    match publisher.publish_transaction_event(&tx_event).await {
        Ok(_) => println!("✓ Transaction event published successfully"),
        Err(e) => println!("✗ Failed to publish transaction event: {}", e),
    }

    // Example 2: Publish a transaction reversed event
    println!("\n2. Publishing TransactionReversedEvent...");
    let reversal_event = TransactionReversedEvent {
        event_id: Uuid::new_v4(),
        timestamp: Utc::now(),
        reversal_transaction_id: Uuid::new_v4(),
        original_transaction_id: tx_event.transaction_id,
        correlation_id: Uuid::new_v4(),
        reversal_reason: "Customer request".to_string(),
        is_partial: false,
        reversed_amount: None,
        actor_id: "admin-456".to_string(),
        reversed_at: Utc::now(),
    };

    match publisher.publish_transaction_event(&reversal_event).await {
        Ok(_) => println!("✓ Reversal event published successfully"),
        Err(e) => println!("✗ Failed to publish reversal event: {}", e),
    }

    // Example 3: Publish an audit entry created event
    println!("\n3. Publishing AuditEntryCreatedEvent...");
    let audit_event = AuditEntryCreatedEvent {
        event_id: Uuid::new_v4(),
        timestamp: Utc::now(),
        audit_entry_id: Uuid::new_v4(),
        sequence: 1,
        action_type: domain::audit::AuditActionType::TransactionCreated,
        actor_type: "User".to_string(),
        actor_id: "user-123".to_string(),
        actor_ip: Some("192.168.1.1".to_string()),
        resource_type: "Transaction".to_string(),
        resource_id: tx_event.transaction_id.to_string(),
        previous_hash: "genesis".to_string(),
        entry_hash: "abc123def456".to_string(),
        created_at: Utc::now(),
    };

    match publisher.publish_audit_event(&audit_event).await {
        Ok(_) => println!("✓ Audit event published successfully"),
        Err(e) => println!("✗ Failed to publish audit event: {}", e),
    }

    // Flush pending messages
    println!("\n4. Flushing pending messages...");
    match publisher.flush(10).await {
        Ok(_) => println!("✓ All messages flushed successfully"),
        Err(e) => println!("✗ Failed to flush messages: {}", e),
    }

    println!("\n✓ Example completed successfully!");
    Ok(())
}
