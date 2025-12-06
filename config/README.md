# Configuration Guide

This directory contains configuration files for the Core Banking Ledger system.

## Configuration Loading

Configuration is loaded hierarchically in the following order (later sources override earlier):

1. **Default configuration** (`config/default.toml`) - Base configuration with sensible defaults
2. **Environment-specific configuration** (`config/{env}.toml`) - Environment overrides
3. **Local overrides** (`config/local.toml`) - Optional, not in version control
4. **Environment variables** - Highest priority, prefix with `APP_`

## Environment Selection

Set the `APP_ENV` environment variable to select the configuration environment:

```bash
export APP_ENV=development  # Uses config/development.toml
export APP_ENV=production   # Uses config/production.toml
export APP_ENV=test         # Uses config/test.toml
```

If `APP_ENV` is not set, it defaults to `development`.

## Environment Variable Overrides

All configuration values can be overridden using environment variables with the `APP_` prefix.
Use double underscores (`__`) to separate nested fields:

```bash
# Override server port
export APP_SERVER__REST_PORT=9000

# Override database connection
export APP_DATABASE__HOST=postgres.example.com
export APP_DATABASE__PASSWORD=secure_password

# Override Redis password
export APP_REDIS__PASSWORD=redis_secret

# Override log level
export APP_OBSERVABILITY__LOG_LEVEL=debug
```

## Configuration Files

### default.toml
Base configuration with sensible defaults for all environments.

### development.toml
Optimized for local development:
- Verbose logging (debug level)
- Pretty log format
- Relaxed timeouts
- Local service endpoints

### production.toml
Security-focused production configuration:
- JSON logging
- Strict timeouts
- TLS enabled
- High connection pool limits
- Multiple Kafka brokers

### test.toml
Optimized for automated testing:
- Fast timeouts
- Minimal logging
- Separate database
- Separate Redis database
- Test-specific Kafka topics

### local.toml (optional)
Create this file for personal overrides. It's in `.gitignore` and won't be committed.

Example `config/local.toml`:
```toml
[database]
password = "my_local_password"

[observability]
log_level = "trace"
```

## Security Considerations

### Production Secrets

**NEVER** commit production secrets to version control. Always use environment variables for sensitive data:

```bash
export APP_DATABASE__PASSWORD=actual_db_password
export APP_REDIS__PASSWORD=actual_redis_password
export APP_SECURITY__JWT_SECRET=actual_jwt_secret
export APP_SECURITY__ENCRYPTION_KEY=actual_32_byte_encryption_key
```

### Required Production Overrides

Before deploying to production, ensure these values are overridden:

- `security.jwt_secret` - Strong random secret for JWT signing
- `security.encryption_key` - 32-byte encryption key
- `database.password` - Secure database password
- `redis.password` - Secure Redis password

## Configuration Validation

The configuration is validated on startup. The application will fail to start if:

- Required fields are missing
- Port numbers are invalid (0 or out of range)
- Pool sizes are invalid (min > max)
- Timeouts are zero or negative
- Log level is invalid
- Kafka brokers list is empty

## Example Usage

```rust
use ledger_config::AppConfig;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load configuration
    let config = AppConfig::load()?;
    
    // Access configuration values
    println!("REST API listening on {}:{}", 
        config.server.rest_host, 
        config.server.rest_port
    );
    
    // Get database connection string
    let db_url = config.database.connection_string();
    
    Ok(())
}
```

## Docker Configuration

When running in Docker, mount configuration files or use environment variables:

```bash
docker run \
  -v $(pwd)/config:/app/config \
  -e APP_ENV=production \
  -e APP_DATABASE__PASSWORD=secure_password \
  ledger-service
```
