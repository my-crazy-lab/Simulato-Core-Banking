# Deployment Guide

This guide covers deploying the Core Banking Ledger system to various environments.

## Prerequisites

- Docker 20.10+
- Docker Compose 2.0+
- PostgreSQL 14+
- Redis 7+
- Apache Kafka 3.0+

## Local Development

### 1. Start Infrastructure

```bash
make infra-up
```

Or manually:

```bash
docker-compose up -d postgres redis kafka zookeeper jaeger prometheus grafana
```

### 2. Run Database Migrations

```bash
make migrate
```

Or manually:

```bash
sqlx migrate run --database-url postgres://ledger_dev:dev_password@localhost:5432/ledger_dev
```

### 3. Run Services Locally

```bash
# Terminal 1: REST API
export APP_ENV=development
cargo run -p rest-api

# Terminal 2: gRPC API
export APP_ENV=development
cargo run -p grpc-api
```

### 4. Access Services

- REST API: http://localhost:8080
- gRPC API: localhost:50051
- Jaeger UI: http://localhost:16686
- Prometheus: http://localhost:9090
- Grafana: http://localhost:3000 (admin/admin)

## Docker Deployment

### Development Environment

```bash
# Start all services
docker-compose up -d

# View logs
docker-compose logs -f

# Stop services
docker-compose down
```

### Production Environment

#### 1. Build Images

```bash
# Build REST API
docker build -f docker/Dockerfile.rest-api -t ledger-rest-api:1.0.0 .

# Build gRPC API
docker build -f docker/Dockerfile.grpc-api -t ledger-grpc-api:1.0.0 .

# Tag for registry
docker tag ledger-rest-api:1.0.0 registry.example.com/ledger-rest-api:1.0.0
docker tag ledger-grpc-api:1.0.0 registry.example.com/ledger-grpc-api:1.0.0

# Push to registry
docker push registry.example.com/ledger-rest-api:1.0.0
docker push registry.example.com/ledger-grpc-api:1.0.0
```

#### 2. Configure Environment

```bash
# Copy example environment file
cp .env.example .env

# Edit .env with production values
vim .env
```

Required environment variables:
- `DB_PASSWORD` - Secure database password
- `REDIS_PASSWORD` - Secure Redis password
- `JWT_SECRET` - Strong random secret for JWT signing
- `ENCRYPTION_KEY` - 32-byte encryption key
- `KAFKA_BROKERS` - Kafka broker addresses

#### 3. Deploy with Docker Compose

```bash
# Deploy production stack
docker-compose -f docker-compose.prod.yml up -d

# Check status
docker-compose -f docker-compose.prod.yml ps

# View logs
docker-compose -f docker-compose.prod.yml logs -f
```

## Kubernetes Deployment

### 1. Create Namespace

```bash
kubectl create namespace ledger
```

### 2. Create Secrets

```bash
# Database credentials
kubectl create secret generic db-credentials \
  --from-literal=username=ledger_prod \
  --from-literal=password=secure_password \
  -n ledger

# Redis credentials
kubectl create secret generic redis-credentials \
  --from-literal=password=redis_password \
  -n ledger

# Application secrets
kubectl create secret generic app-secrets \
  --from-literal=jwt-secret=jwt_secret_here \
  --from-literal=encryption-key=32_byte_encryption_key_here \
  -n ledger
```

### 3. Create ConfigMap

```bash
kubectl create configmap ledger-config \
  --from-file=config/production.toml \
  -n ledger
```

### 4. Deploy Services

```bash
# Apply Kubernetes manifests
kubectl apply -f k8s/ -n ledger

# Check deployment status
kubectl get pods -n ledger
kubectl get services -n ledger
```

### 5. Verify Deployment

```bash
# Check pod status
kubectl get pods -n ledger

# View logs
kubectl logs -f deployment/rest-api -n ledger

# Port forward for testing
kubectl port-forward service/rest-api 8080:8080 -n ledger
```

## Database Setup

### Initial Setup

```bash
# Create database
psql -h postgres-host -U postgres -c "CREATE DATABASE core_banking_ledger;"

# Create user
psql -h postgres-host -U postgres -c "CREATE USER ledger_prod WITH PASSWORD 'secure_password';"

# Grant privileges
psql -h postgres-host -U postgres -c "GRANT ALL PRIVILEGES ON DATABASE core_banking_ledger TO ledger_prod;"
```

### Run Migrations

```bash
# Using sqlx-cli
sqlx migrate run --database-url postgres://ledger_prod:secure_password@postgres-host:5432/core_banking_ledger

# Or using Docker
docker run --rm \
  -v $(pwd)/crates/database/migrations:/migrations \
  migrate/migrate \
  -path=/migrations \
  -database postgres://ledger_prod:secure_password@postgres-host:5432/core_banking_ledger \
  up
```

## Redis Setup

### Standalone Redis

```bash
# Start Redis with password
redis-server --requirepass redis_password

# Test connection
redis-cli -a redis_password ping
```

### Redis Cluster

For production, use Redis Cluster or Redis Sentinel for high availability.

## Kafka Setup

### Create Topics

```bash
# Create transactions topic
kafka-topics --create \
  --bootstrap-server kafka:9092 \
  --topic ledger.transactions \
  --partitions 3 \
  --replication-factor 3

# Create audit topic
kafka-topics --create \
  --bootstrap-server kafka:9092 \
  --topic ledger.audit \
  --partitions 3 \
  --replication-factor 3
```

## Monitoring Setup

### Prometheus

1. Configure Prometheus to scrape metrics endpoints
2. Update `docker/prometheus.yml` with production targets
3. Set up alerting rules

### Grafana

1. Import dashboards from `docker/grafana/dashboards/`
2. Configure datasources
3. Set up alerts and notifications

### Jaeger

1. Configure Jaeger collector endpoint
2. Set sampling rate in application config
3. Configure storage backend (Elasticsearch, Cassandra)

## Health Checks

### REST API

```bash
curl http://localhost:8080/health
```

Expected response:
```json
{
  "status": "healthy",
  "version": "1.0.0",
  "dependencies": {
    "database": "healthy",
    "redis": "healthy",
    "kafka": "healthy"
  }
}
```

### gRPC API

```bash
# Using grpcurl
grpcurl -plaintext localhost:50051 grpc.health.v1.Health/Check
```

## Scaling

### Horizontal Scaling

```bash
# Scale REST API
docker-compose -f docker-compose.prod.yml up -d --scale rest-api=5

# Scale gRPC API
docker-compose -f docker-compose.prod.yml up -d --scale grpc-api=5
```

### Load Balancing

Use a load balancer (nginx, HAProxy, or cloud load balancer) to distribute traffic:

```nginx
upstream rest_api {
    least_conn;
    server rest-api-1:8080;
    server rest-api-2:8080;
    server rest-api-3:8080;
}

server {
    listen 80;
    location / {
        proxy_pass http://rest_api;
    }
}
```

## Backup and Recovery

### Database Backup

```bash
# Automated backup
pg_dump -h postgres-host -U ledger_prod core_banking_ledger | gzip > backup_$(date +%Y%m%d).sql.gz

# Restore
gunzip -c backup_20240101.sql.gz | psql -h postgres-host -U ledger_prod core_banking_ledger
```

### Redis Backup

```bash
# Trigger save
redis-cli -a redis_password BGSAVE

# Copy RDB file
cp /var/lib/redis/dump.rdb /backup/redis_$(date +%Y%m%d).rdb
```

## Rollback Procedure

### Docker Compose

```bash
# Stop current version
docker-compose -f docker-compose.prod.yml down

# Deploy previous version
VERSION=1.0.0 docker-compose -f docker-compose.prod.yml up -d
```

### Kubernetes

```bash
# Rollback deployment
kubectl rollout undo deployment/rest-api -n ledger

# Check rollout status
kubectl rollout status deployment/rest-api -n ledger
```

## Security Checklist

- [ ] Change all default passwords
- [ ] Use strong JWT secret (min 32 characters)
- [ ] Use 32-byte encryption key
- [ ] Enable TLS for all services
- [ ] Configure firewall rules
- [ ] Set up network policies (Kubernetes)
- [ ] Enable audit logging
- [ ] Configure secrets management
- [ ] Set up monitoring and alerting
- [ ] Regular security updates
- [ ] Backup encryption
- [ ] Access control and RBAC

## Troubleshooting

### Service Won't Start

1. Check logs: `docker-compose logs service-name`
2. Verify configuration: `docker-compose config`
3. Check dependencies: `docker-compose ps`
4. Verify environment variables

### Database Connection Issues

1. Verify database is running
2. Check connection string
3. Verify credentials
4. Check network connectivity
5. Review firewall rules

### Performance Issues

1. Check resource usage: `docker stats`
2. Review metrics in Prometheus
3. Check database query performance
4. Review Redis memory usage
5. Check Kafka lag

## Support

For issues and questions:
- Check logs: `docker-compose logs -f`
- Review metrics: http://localhost:9090
- Check traces: http://localhost:16686
- Consult documentation: `docker/README.md`
