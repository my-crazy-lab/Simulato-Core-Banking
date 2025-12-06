# Docker Configuration

This directory contains Docker configurations for the Core Banking Ledger system.

## Quick Start

### Start all services

```bash
docker-compose up -d
```

### View logs

```bash
# All services
docker-compose logs -f

# Specific service
docker-compose logs -f rest-api
docker-compose logs -f postgres
```

### Stop all services

```bash
docker-compose down
```

### Stop and remove volumes (clean slate)

```bash
docker-compose down -v
```

## Services

### Infrastructure Services

#### PostgreSQL (port 5432)
- Primary database for ledger data
- Credentials: `ledger_dev` / `dev_password`
- Database: `ledger_dev`
- Health check: `pg_isready`

#### Redis (port 6379)
- Distributed locking and caching
- No password in development
- Health check: `redis-cli ping`

#### Kafka (port 9092)
- Event streaming for transactions and audit logs
- Zookeeper on port 2181
- Topics auto-created on first use
- Health check: broker API versions

#### Jaeger (port 16686)
- Distributed tracing UI
- Collector endpoint: http://localhost:14268
- Access UI: http://localhost:16686

#### Prometheus (port 9090)
- Metrics collection
- Scrapes REST API (port 9091) and gRPC API (port 9092)
- Access UI: http://localhost:9090

#### Grafana (port 3000)
- Metrics visualization
- Default credentials: `admin` / `admin`
- Access UI: http://localhost:3000
- Pre-configured with Prometheus datasource

### Application Services

#### REST API (port 8080)
- HTTP REST API for ledger operations
- Metrics endpoint: http://localhost:9091/metrics
- Health check: http://localhost:8080/health

#### gRPC API (port 50051)
- gRPC API for high-performance operations
- Metrics endpoint: http://localhost:9092/metrics

## Building Images

### Build specific service

```bash
# REST API
docker build -f docker/Dockerfile.rest-api -t ledger-rest-api:latest .

# gRPC API
docker build -f docker/Dockerfile.grpc-api -t ledger-grpc-api:latest .
```

### Build using generic Dockerfile

```bash
docker build --build-arg SERVICE=rest-api -f docker/Dockerfile -t ledger-rest-api:latest .
docker build --build-arg SERVICE=grpc-api -f docker/Dockerfile -t ledger-grpc-api:latest .
```

## Development Workflow

### 1. Start infrastructure only

```bash
docker-compose up -d postgres redis kafka zookeeper jaeger prometheus grafana
```

### 2. Run services locally

```bash
# Set environment
export APP_ENV=development

# Run REST API
cargo run -p rest-api

# Run gRPC API (in another terminal)
cargo run -p grpc-api
```

### 3. Run database migrations

```bash
# Using sqlx-cli
sqlx migrate run --database-url postgres://ledger_dev:dev_password@localhost:5432/ledger_dev
```

## Production Deployment

### Environment Variables

Override configuration using environment variables:

```bash
docker run \
  -e APP_ENV=production \
  -e APP_DATABASE__HOST=prod-postgres.internal \
  -e APP_DATABASE__PASSWORD=secure_password \
  -e APP_REDIS__PASSWORD=redis_secret \
  -e APP_SECURITY__JWT_SECRET=production_jwt_secret \
  -e APP_SECURITY__ENCRYPTION_KEY=32_byte_encryption_key_here! \
  ledger-rest-api:latest
```

### Docker Compose Override

Create `docker-compose.override.yml` for local customization:

```yaml
version: '3.8'

services:
  rest-api:
    environment:
      RUST_LOG: debug
    ports:
      - "8081:8080"
```

### Health Checks

All services include health checks:

```bash
# Check service health
docker-compose ps

# Inspect specific service
docker inspect ledger-rest-api --format='{{.State.Health.Status}}'
```

## Monitoring

### Prometheus Metrics

Access Prometheus UI: http://localhost:9090

Example queries:
```promql
# Request rate
rate(http_requests_total[5m])

# Error rate
rate(http_requests_total{status=~"5.."}[5m])

# Latency percentiles
histogram_quantile(0.95, rate(http_request_duration_seconds_bucket[5m]))
```

### Grafana Dashboards

Access Grafana: http://localhost:3000

1. Login with `admin` / `admin`
2. Navigate to Dashboards
3. Import dashboard or create custom views

### Jaeger Tracing

Access Jaeger UI: http://localhost:16686

1. Select service (rest-api or grpc-api)
2. Search for traces
3. View distributed trace timeline

## Troubleshooting

### Service won't start

```bash
# Check logs
docker-compose logs service-name

# Check health
docker-compose ps

# Restart service
docker-compose restart service-name
```

### Database connection issues

```bash
# Verify PostgreSQL is running
docker-compose ps postgres

# Check PostgreSQL logs
docker-compose logs postgres

# Connect to database
docker-compose exec postgres psql -U ledger_dev -d ledger_dev
```

### Redis connection issues

```bash
# Verify Redis is running
docker-compose ps redis

# Test Redis connection
docker-compose exec redis redis-cli ping
```

### Kafka connection issues

```bash
# Check Kafka logs
docker-compose logs kafka

# List topics
docker-compose exec kafka kafka-topics --list --bootstrap-server localhost:9092

# Check consumer groups
docker-compose exec kafka kafka-consumer-groups --list --bootstrap-server localhost:9092
```

### Port conflicts

If ports are already in use, modify `docker-compose.yml` or create `docker-compose.override.yml`:

```yaml
services:
  rest-api:
    ports:
      - "8081:8080"  # Use 8081 instead of 8080
```

### Clean rebuild

```bash
# Remove all containers and volumes
docker-compose down -v

# Remove images
docker-compose down --rmi all

# Rebuild from scratch
docker-compose build --no-cache
docker-compose up -d
```

## Performance Tuning

### PostgreSQL

Edit `docker-compose.yml` to add PostgreSQL tuning:

```yaml
postgres:
  command:
    - "postgres"
    - "-c"
    - "max_connections=200"
    - "-c"
    - "shared_buffers=256MB"
    - "-c"
    - "effective_cache_size=1GB"
```

### Redis

For production, configure Redis persistence:

```yaml
redis:
  command: redis-server --appendonly yes --appendfsync everysec
```

### Kafka

Adjust Kafka settings for production:

```yaml
kafka:
  environment:
    KAFKA_NUM_PARTITIONS: 3
    KAFKA_DEFAULT_REPLICATION_FACTOR: 3
    KAFKA_MIN_INSYNC_REPLICAS: 2
```

## Security Considerations

### Development vs Production

- Development uses default passwords (DO NOT use in production)
- Production requires secure passwords via environment variables
- Enable TLS for all services in production
- Use secrets management (Docker secrets, Kubernetes secrets, etc.)

### Network Isolation

Services communicate via `ledger-network` bridge network. In production:

- Use separate networks for different tiers
- Restrict external access to API services only
- Use firewall rules to limit traffic

### Secrets Management

Never commit secrets to version control:

```bash
# Use environment variables
export APP_DATABASE__PASSWORD=$(cat /run/secrets/db_password)

# Or Docker secrets
docker secret create db_password /path/to/password/file
```

## Backup and Recovery

### Database Backup

```bash
# Backup
docker-compose exec postgres pg_dump -U ledger_dev ledger_dev > backup.sql

# Restore
docker-compose exec -T postgres psql -U ledger_dev ledger_dev < backup.sql
```

### Volume Backup

```bash
# Backup volume
docker run --rm -v ledger_postgres_data:/data -v $(pwd):/backup \
  alpine tar czf /backup/postgres_backup.tar.gz /data

# Restore volume
docker run --rm -v ledger_postgres_data:/data -v $(pwd):/backup \
  alpine tar xzf /backup/postgres_backup.tar.gz -C /
```
