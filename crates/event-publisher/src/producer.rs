use crate::error::{EventPublisherError, Result};
use crate::events::Event;
use rdkafka::config::ClientConfig;
use rdkafka::producer::{FutureProducer, FutureRecord, Producer};
use rdkafka::util::Timeout;
use std::time::Duration;
use tracing::{debug, error, info, instrument, warn};
use uuid::Uuid;

/// Configuration for the event publisher
#[derive(Debug, Clone)]
pub struct EventPublisherConfig {
    /// Kafka broker addresses (comma-separated)
    pub brokers: String,
    
    /// Client ID for the producer
    pub client_id: String,
    
    /// Topic for transaction events
    pub transaction_topic: String,
    
    /// Topic for audit events
    pub audit_topic: String,
    
    /// Timeout for message delivery (in seconds)
    pub delivery_timeout_secs: u64,
    
    /// Number of retries for failed deliveries
    pub max_retries: u32,
    
    /// Enable idempotent producer
    pub enable_idempotence: bool,
    
    /// Compression type (none, gzip, snappy, lz4, zstd)
    pub compression_type: String,
    
    /// Maximum in-flight requests per connection
    pub max_in_flight: u32,
}

impl Default for EventPublisherConfig {
    fn default() -> Self {
        Self {
            brokers: "localhost:9092".to_string(),
            client_id: "core-banking-ledger".to_string(),
            transaction_topic: "banking.transactions".to_string(),
            audit_topic: "banking.audit".to_string(),
            delivery_timeout_secs: 30,
            max_retries: 3,
            enable_idempotence: true,
            compression_type: "snappy".to_string(),
            max_in_flight: 5,
        }
    }
}

/// Event publisher for Kafka
pub struct EventPublisher {
    producer: FutureProducer,
    config: EventPublisherConfig,
}

impl EventPublisher {
    /// Creates a new event publisher with the given configuration
    #[instrument(skip(config))]
    pub fn new(config: EventPublisherConfig) -> Result<Self> {
        info!("Initializing Kafka event publisher");
        
        let mut client_config = ClientConfig::new();
        
        // Basic configuration
        client_config
            .set("bootstrap.servers", &config.brokers)
            .set("client.id", &config.client_id)
            .set("message.timeout.ms", (config.delivery_timeout_secs * 1000).to_string())
            .set("compression.type", &config.compression_type)
            .set("max.in.flight.requests.per.connection", config.max_in_flight.to_string());
        
        // Enable idempotence for exactly-once semantics
        if config.enable_idempotence {
            client_config
                .set("enable.idempotence", "true")
                .set("acks", "all")
                .set("retries", config.max_retries.to_string());
        }
        
        // Additional reliability settings
        client_config
            .set("request.required.acks", "all")
            .set("queue.buffering.max.messages", "100000")
            .set("queue.buffering.max.kbytes", "1048576")
            .set("batch.num.messages", "10000");
        
        let producer: FutureProducer = client_config
            .create()
            .map_err(|e| EventPublisherError::ConfigError(e.to_string()))?;
        
        info!("Kafka event publisher initialized successfully");
        
        Ok(Self { producer, config })
    }
    
    /// Publishes a transaction event to Kafka
    #[instrument(skip(self, event))]
    pub async fn publish_transaction_event<E>(&self, event: &E) -> Result<()>
    where
        E: Event + serde::Serialize,
    {
        let topic = &self.config.transaction_topic;
        let event_type = event.event_type();
        let event_id = event.event_id();
        
        debug!(
            event_type = event_type,
            event_id = %event_id,
            topic = topic,
            "Publishing transaction event"
        );
        
        self.publish_event(topic, event_type, event_id, event).await
    }
    
    /// Publishes an audit event to Kafka
    #[instrument(skip(self, event))]
    pub async fn publish_audit_event<E>(&self, event: &E) -> Result<()>
    where
        E: Event + serde::Serialize,
    {
        let topic = &self.config.audit_topic;
        let event_type = event.event_type();
        let event_id = event.event_id();
        
        debug!(
            event_type = event_type,
            event_id = %event_id,
            topic = topic,
            "Publishing audit event"
        );
        
        self.publish_event(topic, event_type, event_id, event).await
    }
    
    /// Internal method to publish an event to a specific topic
    #[instrument(skip(self, event))]
    async fn publish_event<E>(
        &self,
        topic: &str,
        event_type: &str,
        event_id: Uuid,
        event: &E,
    ) -> Result<()>
    where
        E: Event + serde::Serialize,
    {
        // Serialize event to JSON
        let payload = event.to_json()?;
        
        // Create key string (needs to live long enough)
        let key = event_id.to_string();
        
        // Create Kafka record with key (event_id) and headers
        let record = FutureRecord::to(topic)
            .key(&key)
            .payload(&payload)
            .headers(self.create_headers(event_type, &event_id));
        
        // Send with timeout
        let timeout = Timeout::After(Duration::from_secs(self.config.delivery_timeout_secs));
        
        match self.producer.send(record, timeout).await {
            Ok((partition, offset)) => {
                info!(
                    event_type = event_type,
                    event_id = %event_id,
                    topic = topic,
                    partition = partition,
                    offset = offset,
                    "Event published successfully"
                );
                Ok(())
            }
            Err((kafka_error, _)) => {
                error!(
                    event_type = event_type,
                    event_id = %event_id,
                    topic = topic,
                    error = %kafka_error,
                    "Failed to publish event"
                );
                Err(EventPublisherError::DeliveryFailed(format!(
                    "Failed to deliver event {}: {}",
                    event_id, kafka_error
                )))
            }
        }
    }
    
    /// Creates Kafka headers for the event
    fn create_headers(&self, event_type: &str, event_id: &Uuid) -> rdkafka::message::OwnedHeaders {
        rdkafka::message::OwnedHeaders::new()
            .insert(rdkafka::message::Header {
                key: "event_type",
                value: Some(event_type),
            })
            .insert(rdkafka::message::Header {
                key: "event_id",
                value: Some(&event_id.to_string()),
            })
            .insert(rdkafka::message::Header {
                key: "content_type",
                value: Some("application/json"),
            })
            .insert(rdkafka::message::Header {
                key: "schema_version",
                value: Some("1.0"),
            })
    }
    
    /// Flushes any pending messages
    #[instrument(skip(self))]
    pub async fn flush(&self, timeout_secs: u64) -> Result<()> {
        info!("Flushing pending messages");
        
        let timeout = Duration::from_secs(timeout_secs);
        self.producer
            .flush(timeout)
            .map_err(|e| EventPublisherError::KafkaError(e))?;
        
        info!("All pending messages flushed");
        Ok(())
    }
    
    /// Returns the current configuration
    pub fn config(&self) -> &EventPublisherConfig {
        &self.config
    }
}

impl Drop for EventPublisher {
    fn drop(&mut self) {
        // Attempt to flush on drop (best effort)
        if let Err(e) = self.producer.flush(Duration::from_secs(5)) {
            warn!("Failed to flush messages on drop: {}", e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_default_config() {
        let config = EventPublisherConfig::default();
        assert_eq!(config.brokers, "localhost:9092");
        assert_eq!(config.transaction_topic, "banking.transactions");
        assert_eq!(config.audit_topic, "banking.audit");
        assert!(config.enable_idempotence);
    }
    
    #[test]
    fn test_config_creation() {
        let config = EventPublisherConfig {
            brokers: "kafka1:9092,kafka2:9092".to_string(),
            client_id: "test-client".to_string(),
            transaction_topic: "test.transactions".to_string(),
            audit_topic: "test.audit".to_string(),
            delivery_timeout_secs: 60,
            max_retries: 5,
            enable_idempotence: true,
            compression_type: "gzip".to_string(),
            max_in_flight: 10,
        };
        
        assert_eq!(config.brokers, "kafka1:9092,kafka2:9092");
        assert_eq!(config.delivery_timeout_secs, 60);
        assert_eq!(config.max_retries, 5);
    }
}
