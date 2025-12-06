# gRPC API

This crate provides gRPC server implementations for the Core Banking Ledger system using Tonic.

## Overview

The gRPC API exposes three main services:
- **LedgerService**: Transaction processing and double-entry validation
- **AccountService**: Account lifecycle management and hierarchy
- **AuditService**: Immutable audit trail with Merkle tree integrity

## Protocol Buffers

The API is defined using Protocol Buffers v3 in the `proto/` directory:

- `transaction.proto`: Transaction and journal entry messages
- `account.proto`: Account, balance, and hierarchy messages
- `audit.proto`: Audit entry and Merkle proof messages

## Services

### LedgerService

Provides transaction operations:
- `CreateTransaction`: Create a new double-entry transaction
- `GetTransaction`: Retrieve a transaction by ID
- `ReverseTransaction`: Reverse a transaction with offsetting entries
- `GetTransactionByIdempotencyKey`: Get transaction by idempotency key (not yet implemented)

### AccountService

Provides account management:
- `CreateAccount`: Create a new account with validation
- `GetAccount`: Retrieve account with all balance components
- `UpdateAccount`: Update account metadata and limits
- `DeactivateAccount`: Deactivate an account after verifying zero balance
- `GetAccountStatement`: Generate paginated account statement
- `GetAccountHierarchy`: Get account hierarchy tree

### AuditService

Provides audit trail operations:
- `CreateAuditEntry`: Create a new audit entry (internal use)
- `GetAuditEntries`: Retrieve audit entries with pagination
- `VerifyAuditIntegrity`: Verify the entire audit chain integrity
- `GetMerkleProof`: Get Merkle proof for an audit entry
- `VerifyMerkleProof`: Verify a Merkle proof

## Type Conversions

The `conversions` module provides bidirectional conversions between:
- Domain types (from the `domain` crate)
- Protocol Buffer types (generated from `.proto` files)

Key features:
- Decimal precision preservation using string representation
- UUID validation and conversion
- Timestamp conversion with nanosecond precision
- Enum mapping with error handling

## Error Handling

gRPC errors are mapped from service errors to appropriate status codes:
- `INVALID_ARGUMENT`: Validation errors, malformed requests
- `NOT_FOUND`: Resource not found
- `FAILED_PRECONDITION`: Business rule violations (insufficient funds, etc.)
- `ALREADY_EXISTS`: Idempotency conflicts
- `ABORTED`: Version conflicts (optimistic locking)
- `UNAVAILABLE`: Lock acquisition failures, service unavailable
- `INTERNAL`: Database errors, internal errors
- `DATA_LOSS`: Audit integrity violations

## Usage

```rust
use grpc_api::server::{LedgerServiceImpl, AccountServiceImpl, AuditServiceImpl};
use tonic::transport::Server;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = "[::1]:50051".parse()?;
    
    // Create service implementations
    let ledger_service = LedgerServiceImpl::new(ledger_service);
    let account_service = AccountServiceImpl::new(account_service);
    let audit_service = AuditServiceImpl::new(audit_service);
    
    // Start gRPC server
    Server::builder()
        .add_service(ledger_service_server::LedgerServiceServer::new(ledger_service))
        .add_service(account_service_server::AccountServiceServer::new(account_service))
        .add_service(audit_service_server::AuditServiceServer::new(audit_service))
        .serve(addr)
        .await?;
    
    Ok(())
}
```

## Testing

Unit tests are provided for request validation:
- Idempotency key validation
- Required field validation
- UUID format validation
- Enum value validation

Run tests with:
```bash
cargo test -p grpc-api
```

## Build

The crate uses `tonic-build` to generate Rust code from Protocol Buffers at build time.

Build the crate:
```bash
cargo build -p grpc-api
```

## Requirements

Implements requirements:
- **0.4**: Tonic gRPC with Protocol Buffers for type-safe messaging
- **7.8**: Service RPCs for each domain (transaction, account, audit)

## Notes

- Some service methods have simplified implementations due to differences between the gRPC API design and the current service trait interfaces
- The `GetTransactionByIdempotencyKey` method is not yet implemented in the underlying service
- Audit entry filtering by resource type, actor, and time range is not yet supported
- All decimal values are transmitted as strings to preserve precision
- UUIDs are transmitted as strings in standard format
