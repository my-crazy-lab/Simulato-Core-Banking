# Configuration and Environment Setup

This document summarizes the configuration and Docker setup for the Core Banking Ledger system.

## What Was Implemented

### Task 21.1: Configuration Loading

Created a comprehensive configuration system using the `config` crate with:

#### Configuration Crate (`crates/config/`)
- **Hierarchical configuration loading** with multiple sources:
  1. Default configuration (`config/default.toml`)
  2. Environment-specific files (`config/{env}.toml`)
  3. Local overrides (`config/local.toml`)
  4. Environment variables (prefix: `APP_`)

- **Configuration structures** for all system components:
  - `ServerConfig` - REST and gRPC server settings
  - `DatabaseConfig` - PostgreSQL connection and pool settings
  - `RedisConfig` - Redis connection and caching settings
  - `KafkaConfig` - Kafka broker and topic configuration
  - `ObservabilityConfig` - Logging, tracing, and metrics
  - `SecurityConfig` - JWT, encryption, and TLS settings
  - `LimitsConfig` - System limits and timeouts

- **Validation on startup** to catch configuration errors early:
  - Port validation
  - Connection pool size validation
  - Timeout validation
  - Log level validation
  - Required field validation

- **Helper methods** for common operations:
  - `DatabaseConfig::connection_string()` - Generate PostgreSQL connection URL
  - `RedisConfig::connection_string()` - Generate Redis connection URL
  - `KafkaConfig::broker_list()` - Format Kafka broker list

#### Configuration Files

Created environment-specific configuration files:

- **`config/default.toml`** - Base configuration with sensible defaults
- **`config/development.toml`** - Development environment (verbose logging, relaxed timeouts)
- **`config/production.toml`** - Production environment (security-focused, strict limits)
- **`config/test.toml`** - Test environment (fast timeouts, minimal logging)
- **`config/README.md`** - Comprehensive configuration guide

#### Environment Variable Support

All configuration values can be overridden using environment variables:

```bash
export APP_SERVER__REST_PORT=9000
export APP_DATABASE__PASSWORD=secure_password
export APP_REDIS__PASSWORD=redis_secret
```

### Task 21.2: Docker Configuration

Created comprehensive Docker setup for local development and production deployment:

#### Docker Compose (`docker-compose.yml`)

Complete development environment with:
- **PostgreSQL** - Primary database with health checks
- **Redis** - Distributed locking and caching
- **Kafka + Zookeeper** - Event streaming
- **Jaeger** - Distributed tracing
- **Prometheus** - Metrics collection
- **Grafana** - Metrics visualization
- **REST API** - HTTP API service
- **gRPC API** - gRPC service

All services connected via `ledger-network` bridge network with proper health checks.

#### Dockerfiles

Created multiple Dockerfile options:

1. **`docker/Dockerfile.rest-api`** - Optimized REST API image
2. **`docker/Dockerfile.grpc-api`** - Optimized gRPC API image
3. **`docker/Dockerfile`** - Generic multi-service Dockerfile with build args

All Dockerfiles use:
- Multi-stage builds for smaller images
- Non-root user for security
- Health checks
- Proper dependency installation

#### Production Configuration

- **`docker-compose.prod.yml`** - Production deployment with:
  - Service replicas
  - Resource limits
  - Restart policies
  - Overlay network
  - Structured logging

- **`.env.example`** - Template for environment variables
- **`.dockerignore`** - Optimized build context

#### Monitoring Stack

- **`docker/prometheus.yml`** - Prometheus scrape configuration
- **`docker/grafana/datasources/`** - Grafana datasource provisioning
- **`docker/grafana/dashboards/`** - Dashboard provisioning

#### Documentation

- **`docker/README.md`** - Comprehensive Docker usage guide
- **`DEPLOYMENT.md`** - Complete deployment guide for all environments
- **`Makefile`** - Convenient commands for common operations

#### Makefile Commands

```bash
make help          # Show available commands
make up            # Start all services
make down          # Stop all services
make logs          # View logs
make clean         # Clean everything
make infra-up      # Start infrastructure only
make migrate       # Run database migrations
make health        # Check service health
```

## Key Features

### Configuration Management

✅ **Hierarchical loading** - Multiple configuration sources with clear precedence
✅ **Environment-specific** - Separate configs for dev, test, and production
✅ **Environment variable overrides** - Easy configuration in containers
✅ **Validation** - Catch configuration errors at startup
✅ **Type-safe** - Strongly-typed configuration structures
✅ **Documentation** - Comprehensive guides and examples

### Docker Setup

✅ **Complete development environment** - All services in one command
✅ **Production-ready** - Optimized images with security best practices
✅ **Monitoring stack** - Prometheus, Grafana, and Jaeger included
✅ **Health checks** - All services have proper health checks
✅ **Resource management** - CPU and memory limits configured
✅ **Network isolation** - Services communicate via dedicated network
✅ **Logging** - Structured logging with rotation
✅ **Documentation** - Detailed guides for deployment and troubleshooting

## Usage Examples

### Local Development

```bash
# Start infrastructure
make infra-up

# Run migrations
make migrate

# Run services locally
export APP_ENV=development
cargo run -p rest-api
```

### Docker Development

```bash
# Start everything
make up

# View logs
make logs

# Stop everything
make down
```

### Production Deployment

```bash
# Configure environment
cp .env.example .env
vim .env  # Edit with production values

# Build images
docker build -f docker/Dockerfile.rest-api -t ledger-rest-api:1.0.0 .

# Deploy
docker-compose -f docker-compose.prod.yml up -d
```

## Testing

All configuration code includes unit tests:

```bash
cargo test -p ledger-config
```

Tests cover:
- Database connection string generation
- Redis connection string generation (with/without password)
- Kafka broker list formatting
- Configuration validation

## Security Considerations

🔒 **Secrets management** - Never commit secrets to version control
🔒 **Environment variables** - Use for sensitive data in production
🔒 **TLS support** - Configuration for TLS certificates
🔒 **Non-root containers** - All Docker images run as non-root user
🔒 **Network isolation** - Services communicate via private network
🔒 **Resource limits** - Prevent resource exhaustion

## Next Steps

The configuration and Docker setup is complete and ready for use. To continue:

1. **Run the system**: `make up`
2. **Access services**:
   - REST API: http://localhost:8080
   - Jaeger UI: http://localhost:16686
   - Prometheus: http://localhost:9090
   - Grafana: http://localhost:3000
3. **Review logs**: `make logs`
4. **Run tests**: `make test`

For deployment to production, see `DEPLOYMENT.md` for detailed instructions.
