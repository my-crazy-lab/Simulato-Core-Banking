# Observability Implementation

This document describes the observability features implemented in the Core Banking Ledger REST API.

## Overview

The system implements comprehensive observability through:
1. **Distributed Tracing** with OpenTelemetry and Jaeger
2. **Metrics** with Prometheus
3. **Health Checks** for all dependencies

## Tracing

### Setup

Tracing is initialized using OpenTelemetry with Jaeger as the backend:

```rust
use rest_api::init_tracing;

init_tracing("core-banking-ledger")?;
```

### Configuration

- **Format**: JSON structured logs
- **Exporter**: Jaeger (UDP agent pipeline)
- **Environment Filter**: Configurable via `RUST_LOG` environment variable

### Instrumentation

All async functions in handlers and services are instrumented with `#[tracing::instrument]`:

```rust
#[tracing::instrument(skip(self, request))]
async fn create_transaction(&self, request: CreateTransactionRequest) -> Result<Transaction> {
    // Function implementation
}
```

### Viewing Traces

1. Start Jaeger:
   ```bash
   docker run -d --name jaeger \
     -p 6831:6831/udp \
     -p 16686:16686 \
     jaegertracing/all-in-one:latest
   ```

2. Access Jaeger UI at http://localhost:16686

## Metrics

### Setup

Prometheus metrics are initialized and exposed via the `/metrics` endpoint:

```rust
use rest_api::init_metrics;

let metrics_handle = init_metrics()?;
let server = RestApiServer::new(config).with_metrics(metrics_handle);
```

### Available Metrics

#### HTTP Metrics

- `http_requests_total` - Total number of HTTP requests (counter)
  - Labels: `method`, `path`
  
- `http_responses_total` - Total number of HTTP responses (counter)
  - Labels: `method`, `path`, `status`, `status_class`
  
- `http_request_duration_seconds` - HTTP request duration (histogram)
  - Labels: `method`, `path`, `status`
  - Buckets: 1ms, 5ms, 10ms, 25ms, 50ms, 100ms, 250ms, 500ms, 1s, 2.5s, 5s, 10s

#### Transaction Metrics

- `transactions_created_total` - Total transactions created (counter)
- `transaction_errors_total` - Total transaction errors (counter)
  - Labels: `error_type`
- `transaction_processing_duration_seconds` - Transaction processing time (histogram)
  - Buckets: 10ms, 50ms, 100ms, 250ms, 500ms, 1s, 2.5s, 5s, 10s, 30s, 60s
- `transaction_entries_count` - Number of entries per transaction (histogram)

#### Account Metrics

- `accounts_created_total` - Total accounts created (counter)
- `account_errors_total` - Total account errors (counter)
  - Labels: `error_type`

#### Reconciliation Metrics

- `reconciliation_batches_total` - Total reconciliation batches (counter)
  - Labels: `type`
- `reconciliation_total_records` - Total records in batch (gauge)
  - Labels: `type`
- `reconciliation_matched_records` - Matched records (gauge)
  - Labels: `type`
- `reconciliation_discrepancies` - Number of discrepancies (gauge)
  - Labels: `type`
- `reconciliation_match_rate_percent` - Match rate percentage (gauge)
  - Labels: `type`

#### Audit Metrics

- `audit_entries_created_total` - Total audit entries created (counter)
- `audit_integrity_checks_total` - Total integrity checks (counter)
  - Labels: `status` (success/failure)

#### Lock Metrics

- `locks_acquired_total` - Total locks acquired (counter)
  - Labels: `resource_type`
- `lock_timeouts_total` - Total lock timeouts (counter)
  - Labels: `resource_type`
- `lock_acquisition_duration_seconds` - Lock acquisition time (histogram)
  - Labels: `resource_type`

#### Database Pool Metrics

- `db_pool_connections_active` - Active database connections (gauge)
- `db_pool_connections_idle` - Idle database connections (gauge)
- `db_pool_connections_max` - Maximum database connections (gauge)

#### Redis Pool Metrics

- `redis_pool_connections_active` - Active Redis connections (gauge)
- `redis_pool_connections_idle` - Idle Redis connections (gauge)
- `redis_pool_connections_max` - Maximum Redis connections (gauge)

### Prometheus Configuration

Add the following to your `prometheus.yml`:

```yaml
scrape_configs:
  - job_name: 'core-banking-ledger'
    scrape_interval: 15s
    static_configs:
      - targets: ['localhost:8080']
    metrics_path: '/metrics'
```

### Grafana Dashboards

Example queries for Grafana:

**Request Rate**:
```promql
rate(http_requests_total[5m])
```

**Error Rate**:
```promql
rate(http_responses_total{status_class="5xx"}[5m])
```

**P95 Latency**:
```promql
histogram_quantile(0.95, rate(http_request_duration_seconds_bucket[5m]))
```

**Transaction Throughput**:
```promql
rate(transactions_created_total[5m])
```

**Reconciliation Match Rate**:
```promql
reconciliation_match_rate_percent
```

## Health Checks

### Endpoints

#### Basic Health Check

**Endpoint**: `GET /health`

Returns a lightweight health status:

```json
{
  "status": "healthy",
  "version": "0.1.0",
  "timestamp": "2024-01-15T10:30:00Z",
  "checks": {}
}
```

#### Detailed Health Check

**Endpoint**: `GET /health/detailed`

Returns detailed health status with dependency checks:

```json
{
  "status": "healthy",
  "version": "0.1.0",
  "timestamp": "2024-01-15T10:30:00Z",
  "checks": {
    "postgres": {
      "status": "healthy",
      "message": null,
      "latency_ms": 5.2
    },
    "redis": {
      "status": "healthy",
      "message": null,
      "latency_ms": 2.1
    },
    "kafka": {
      "status": "healthy",
      "message": null,
      "latency_ms": null
    }
  }
}
```

### Health Status Values

- `healthy` - All systems operational
- `degraded` - System operational but with reduced performance
- `unhealthy` - Critical systems unavailable

### HTTP Status Codes

- `200 OK` - System is healthy or degraded
- `503 Service Unavailable` - System is unhealthy

### Kubernetes Liveness/Readiness Probes

**Liveness Probe** (basic check):
```yaml
livenessProbe:
  httpGet:
    path: /health
    port: 8080
  initialDelaySeconds: 10
  periodSeconds: 30
```

**Readiness Probe** (detailed check):
```yaml
readinessProbe:
  httpGet:
    path: /health/detailed
    port: 8080
  initialDelaySeconds: 5
  periodSeconds: 10
```

## Running the Example

```bash
# Start Jaeger
docker run -d --name jaeger \
  -p 6831:6831/udp \
  -p 16686:16686 \
  jaegertracing/all-in-one:latest

# Start the server with observability
cargo run --example server_with_observability

# Access endpoints
curl http://localhost:8080/health
curl http://localhost:8080/health/detailed
curl http://localhost:8080/metrics

# View traces in Jaeger
open http://localhost:16686
```

## Environment Variables

- `RUST_LOG` - Log level (e.g., `info`, `debug`, `trace`)
- `JAEGER_AGENT_HOST` - Jaeger agent hostname (default: localhost)
- `JAEGER_AGENT_PORT` - Jaeger agent port (default: 6831)

## Best Practices

1. **Always instrument async functions** with `#[tracing::instrument]`
2. **Record metrics at business logic boundaries** (e.g., after transaction creation)
3. **Use structured logging** with key-value pairs
4. **Monitor error rates** and set up alerts
5. **Track latency percentiles** (P50, P95, P99)
6. **Set up dashboards** for key business metrics
7. **Use health checks** for orchestration (Kubernetes, Docker Swarm)

## Troubleshooting

### Traces not appearing in Jaeger

1. Check Jaeger is running: `docker ps | grep jaeger`
2. Verify UDP port 6831 is accessible
3. Check logs for OpenTelemetry errors
4. Ensure `init_tracing()` is called before any traced operations

### Metrics not updating

1. Verify metrics endpoint is accessible: `curl http://localhost:8080/metrics`
2. Check Prometheus scrape configuration
3. Ensure `init_metrics()` is called and handle is passed to server
4. Verify metrics middleware is applied

### Health check always returns unhealthy

1. Check database connectivity
2. Verify Redis is running
3. Check Kafka broker availability
4. Review detailed health check response for specific failures

## Requirements Validation

This implementation satisfies the following requirements:

- **Requirement 0.9**: Tracing with structured spans and OpenTelemetry integration
- **Requirement 12.1**: Metrics for transaction throughput, latency, and error rates
- **Requirement 12.2**: Request tracing with W3C trace context headers
- **Requirement 12.5**: Health check endpoint with dependency status
- **Requirement 12.8**: Structured JSON logs with trace IDs
- **Requirement 12.11**: Business metrics for reconciliation discrepancies
