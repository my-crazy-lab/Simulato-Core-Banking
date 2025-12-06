use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;
use std::path::Path;

/// Application configuration with hierarchical loading and validation
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    pub kafka: KafkaConfig,
    pub observability: ObservabilityConfig,
    pub security: SecurityConfig,
    pub limits: LimitsConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub rest_host: String,
    pub rest_port: u16,
    pub grpc_host: String,
    pub grpc_port: u16,
    pub shutdown_timeout_secs: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub database: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub connection_timeout_secs: u64,
    pub idle_timeout_secs: u64,
    pub max_lifetime_secs: u64,
}

impl DatabaseConfig {
    pub fn connection_string(&self) -> String {
        format!(
            "postgres://{}:{}@{}:{}/{}",
            self.username, self.password, self.host, self.port, self.database
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedisConfig {
    pub host: String,
    pub port: u16,
    pub password: Option<String>,
    pub database: u8,
    pub max_connections: u32,
    pub connection_timeout_secs: u64,
    pub lock_ttl_secs: u64,
    pub idempotency_ttl_secs: u64,
}

impl RedisConfig {
    pub fn connection_string(&self) -> String {
        if let Some(password) = &self.password {
            format!("redis://:{}@{}:{}/{}", password, self.host, self.port, self.database)
        } else {
            format!("redis://{}:{}/{}", self.host, self.port, self.database)
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct KafkaConfig {
    pub brokers: Vec<String>,
    pub topic_transactions: String,
    pub topic_audit: String,
    pub producer_timeout_ms: u64,
    pub producer_retries: u32,
    pub compression_type: String,
}

impl KafkaConfig {
    pub fn broker_list(&self) -> String {
        self.brokers.join(",")
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ObservabilityConfig {
    pub log_level: String,
    pub log_format: String,
    pub tracing_enabled: bool,
    pub jaeger_endpoint: Option<String>,
    pub metrics_enabled: bool,
    pub metrics_port: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SecurityConfig {
    pub jwt_secret: String,
    pub jwt_expiration_secs: u64,
    pub encryption_key: String,
    pub tls_enabled: bool,
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LimitsConfig {
    pub max_transaction_entries: usize,
    pub max_batch_size: usize,
    pub request_timeout_secs: u64,
    pub lock_timeout_secs: u64,
    pub transaction_timeout_secs: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigValidationError {
    #[error("Invalid port number: {0}")]
    InvalidPort(u16),
    #[error("Invalid connection pool size: min={min}, max={max}")]
    InvalidPoolSize { min: u32, max: u32 },
    #[error("Invalid timeout: {field} must be greater than 0")]
    InvalidTimeout { field: String },
    #[error("Missing required field: {0}")]
    MissingField(String),
    #[error("Invalid log level: {0}")]
    InvalidLogLevel(String),
}

impl AppConfig {
    /// Load configuration from files and environment variables
    /// 
    /// Configuration is loaded in the following order (later sources override earlier):
    /// 1. Default configuration (config/default.toml)
    /// 2. Environment-specific configuration (config/{env}.toml)
    /// 3. Local overrides (config/local.toml) - optional, not in version control
    /// 4. Environment variables with prefix APP_ (e.g., APP_SERVER__REST_PORT=8080)
    pub fn load() -> Result<Self, ConfigError> {
        let env = std::env::var("APP_ENV").unwrap_or_else(|_| "development".to_string());
        
        let config = Config::builder()
            // Start with default configuration
            .add_source(File::with_name("config/default").required(false))
            // Add environment-specific configuration
            .add_source(File::with_name(&format!("config/{}", env)).required(false))
            // Add local overrides (not in version control)
            .add_source(File::with_name("config/local").required(false))
            // Add environment variables with APP_ prefix
            // Use __ as separator for nested fields (e.g., APP_SERVER__REST_PORT)
            .add_source(
                Environment::with_prefix("APP")
                    .separator("__")
                    .try_parsing(true)
            )
            .build()?;
        
        let app_config: AppConfig = config.try_deserialize()?;
        app_config.validate()?;
        
        Ok(app_config)
    }
    
    /// Load configuration from a specific file path
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> Result<Self, ConfigError> {
        let config = Config::builder()
            .add_source(File::from(path.as_ref()))
            .add_source(
                Environment::with_prefix("APP")
                    .separator("__")
                    .try_parsing(true)
            )
            .build()?;
        
        let app_config: AppConfig = config.try_deserialize()?;
        app_config.validate()?;
        
        Ok(app_config)
    }
    
    /// Validate configuration values
    pub fn validate(&self) -> Result<(), ConfigError> {
        // Validate server ports
        if self.server.rest_port == 0 {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidPort(self.server.rest_port).to_string()
            ));
        }
        if self.server.grpc_port == 0 {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidPort(self.server.grpc_port).to_string()
            ));
        }
        
        // Validate database pool configuration
        if self.database.min_connections > self.database.max_connections {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidPoolSize {
                    min: self.database.min_connections,
                    max: self.database.max_connections,
                }.to_string()
            ));
        }
        
        // Validate timeouts
        if self.database.connection_timeout_secs == 0 {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidTimeout {
                    field: "database.connection_timeout_secs".to_string()
                }.to_string()
            ));
        }
        
        if self.redis.lock_ttl_secs == 0 {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidTimeout {
                    field: "redis.lock_ttl_secs".to_string()
                }.to_string()
            ));
        }
        
        if self.limits.transaction_timeout_secs == 0 {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidTimeout {
                    field: "limits.transaction_timeout_secs".to_string()
                }.to_string()
            ));
        }
        
        // Validate log level
        let valid_log_levels = ["trace", "debug", "info", "warn", "error"];
        if !valid_log_levels.contains(&self.observability.log_level.to_lowercase().as_str()) {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidLogLevel(self.observability.log_level.clone()).to_string()
            ));
        }
        
        // Validate Kafka brokers
        if self.kafka.brokers.is_empty() {
            return Err(ConfigError::Message(
                ConfigValidationError::MissingField("kafka.brokers".to_string()).to_string()
            ));
        }
        
        // Validate limits
        if self.limits.max_transaction_entries == 0 {
            return Err(ConfigError::Message(
                ConfigValidationError::InvalidTimeout {
                    field: "limits.max_transaction_entries".to_string()
                }.to_string()
            ));
        }
        
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_database_connection_string() {
        let config = DatabaseConfig {
            host: "localhost".to_string(),
            port: 5432,
            username: "user".to_string(),
            password: "pass".to_string(),
            database: "ledger".to_string(),
            max_connections: 10,
            min_connections: 2,
            connection_timeout_secs: 30,
            idle_timeout_secs: 600,
            max_lifetime_secs: 1800,
        };
        
        assert_eq!(
            config.connection_string(),
            "postgres://user:pass@localhost:5432/ledger"
        );
    }
    
    #[test]
    fn test_redis_connection_string_with_password() {
        let config = RedisConfig {
            host: "localhost".to_string(),
            port: 6379,
            password: Some("secret".to_string()),
            database: 0,
            max_connections: 10,
            connection_timeout_secs: 5,
            lock_ttl_secs: 30,
            idempotency_ttl_secs: 86400,
        };
        
        assert_eq!(
            config.connection_string(),
            "redis://:secret@localhost:6379/0"
        );
    }
    
    #[test]
    fn test_redis_connection_string_without_password() {
        let config = RedisConfig {
            host: "localhost".to_string(),
            port: 6379,
            password: None,
            database: 0,
            max_connections: 10,
            connection_timeout_secs: 5,
            lock_ttl_secs: 30,
            idempotency_ttl_secs: 86400,
        };
        
        assert_eq!(
            config.connection_string(),
            "redis://localhost:6379/0"
        );
    }
    
    #[test]
    fn test_kafka_broker_list() {
        let config = KafkaConfig {
            brokers: vec![
                "localhost:9092".to_string(),
                "localhost:9093".to_string(),
            ],
            topic_transactions: "transactions".to_string(),
            topic_audit: "audit".to_string(),
            producer_timeout_ms: 5000,
            producer_retries: 3,
            compression_type: "snappy".to_string(),
        };
        
        assert_eq!(config.broker_list(), "localhost:9092,localhost:9093");
    }
}
