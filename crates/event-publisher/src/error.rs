use thiserror::Error;

pub type Result<T> = std::result::Result<T, EventPublisherError>;

#[derive(Debug, Error)]
pub enum EventPublisherError {
    #[error("Kafka error: {0}")]
    KafkaError(#[from] rdkafka::error::KafkaError),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Delivery failed: {0}")]
    DeliveryFailed(String),

    #[error("Producer not initialized")]
    ProducerNotInitialized,

    #[error("Configuration error: {0}")]
    ConfigError(String),
}
