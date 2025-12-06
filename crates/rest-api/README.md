# REST API

Production-grade REST API for the Core Banking Ledger system, built with Axum and Tower middleware.

## Features

- **Axum HTTP Server**: High-performance async HTTP server
- **Tower Middleware**: Request tracing, CORS, error handling
- **Structured Logging**: Request/response logging with trace IDs
- **Error Handling**: Comprehensive error responses with details
- **CORS Support**: Configurable cross-origin resource sharing

## Architecture

The REST API provides HTTP endpoints for:
- Transaction management (create, retrieve, reverse)
- Account management (create, retrieve, update, statements)
- Audit trail access (list entries, Merkle proofs, integrity verification)
- Reconciliation (trial balance, discrepancy management)

## Endpoints

### Health Check
- `GET /health` - Server health status

### Transactions
- `POST /api/v1/transactions` - Create a new transaction
  - Requires `x-idempotency-key` header
- `GET /api/v1/transactions/:id` - Get transaction by ID
- `POST /api/v1/transactions/:id/reverse` - Reverse a transaction
  - Requires `x-idempotency-key` header

### Accounts
- `POST /api/v1/accounts` - Create a new account
- `GET /api/v1/accounts/:id` - Get account with balance
- `PATCH /api/v1/accounts/:id` - Update account
- `GET /api/v1/accounts/:id/statement` - Get account statement

### Audit
- `GET /api/v1/audit` - List audit entries (with pagination)
- `GET /api/v1/audit/:id/proof` - Get Merkle proof for audit entry
- `POST /api/v1/audit/verify` - Verify audit trail integrity

### Reconciliation
- `POST /api/v1/reconciliation/trial-balance` - Run trial balance
- `GET /api/v1/reconciliation/discrepancies` - List discrepancies

## Middleware Stack

1. **TraceLayer**: OpenTelemetry-compatible request tracing
2. **CorsLayer**: CORS headers for cross-origin requests
3. **TraceIdMiddleware**: Adds unique trace ID to each request
4. **LoggingMiddleware**: Structured logging of requests/responses

## Error Handling

All errors return a consistent JSON format:

```json
{
  "error": {
    "code": "ERROR_CODE",
    "message": "Human-readable error message",
    "details": {
      "field": "additional context"
    },
    "trace_id": "uuid-trace-id",
    "timestamp": "2024-01-15T10:30:00Z"
  }
}
```

## Configuration

```rust
use rest_api::{RestApiServer, RestApiConfig};

let config = RestApiConfig {
    host: "0.0.0.0".to_string(),
    port: 8080,
};

let server = RestApiServer::new(config);
server.serve().await?;
```

## Running the Example

```bash
cargo run --example server -p rest-api
```

Then test the health endpoint:

```bash
curl http://localhost:8080/health
```

## Testing

```bash
cargo test -p rest-api
```

## Requirements Satisfied

- **Requirement 0.6**: HTTP APIs exposed using Axum framework with Tower middleware
- **Requirement 12.2**: Request tracing with W3C trace context headers
- **Requirement 1.1**: Transaction creation endpoint
- **Requirement 4.1**: Idempotency key header handling
- **Requirement 10.1**: Transaction reversal endpoint
- **Requirement 2.1**: Account creation endpoint
- **Requirement 2.3**: Account balance retrieval
- **Requirement 2.10**: Account statement generation
- **Requirement 5.3**: Audit trail integrity verification
- **Requirement 5.4**: Merkle proof generation
- **Requirement 6.1**: Reconciliation batch processing
- **Requirement 6.10**: Trial balance generation
