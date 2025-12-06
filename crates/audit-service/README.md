# Audit Service

The Audit Service provides cryptographically secured, immutable audit trail functionality for the Core Banking Ledger system.

## Features

### Core Functionality (Task 14.1)

- **AuditServiceTrait**: Async trait defining the audit service interface
  - `create_entry()`: Creates and appends new audit entries to the chain
  - `verify_integrity()`: Verifies the entire audit chain integrity
  - `get_entries()`: Retrieves audit entries with pagination
  - `get_merkle_proof()`: Generates Merkle proofs for specific entries
  - `build_merkle_tree()`: Builds Merkle tree from current audit entries

- **AuditService**: Implementation with hash chain state management
  - Maintains cryptographic hash chain linking all entries
  - Stores Merkle tree in memory for efficient proof generation
  - Thread-safe using Arc and RwLock for concurrent access

### Tamper Detection (Task 14.2)

- **Startup Verification**: `verify_on_startup()`
  - Verifies complete audit chain on service startup
  - Alerts with critical error messages on integrity failures
  - Prevents service startup if tampering is detected

- **Corruption Identification**: `identify_corrupted_segment()`
  - Identifies the exact sequence number of corrupted entries
  - Distinguishes between hash mismatches and chain breaks
  - Returns detailed corruption information including entry ID

- **Detailed Integrity Checks**: `verify_integrity_with_details()`
  - Provides detailed reasons for integrity failures
  - Checks both individual entry hashes and chain linkage
  - Returns structured results for programmatic handling

## Error Handling

The service defines comprehensive error types:

- `DatabaseError`: Database operation failures
- `IntegrityViolation`: Audit chain tampering detected
- `MerkleTreeNotBuilt`: Merkle tree not yet constructed
- `InvalidLeafIndex`: Invalid index for proof generation
- `Internal`: Unexpected internal errors

## Corruption Detection

The service can detect two types of corruption:

1. **HashMismatch**: Entry's stored hash doesn't match computed hash
2. **ChainBreak**: Entry's previous_hash doesn't match previous entry's hash

## Usage Example

```rust
use audit_service::{AuditService, AuditServiceTrait};
use database::repositories::audit::AuditRepository;
use domain::audit::{AuditActionType, AuditActor, AuditResource, ActorType};
use std::sync::Arc;

// Create the service
let repository = Arc::new(AuditRepository::new(pool));
let service = AuditService::new(repository);

// Verify integrity on startup
service.verify_on_startup().await?;

// Create an audit entry
let actor = AuditActor {
    actor_type: ActorType::User,
    actor_id: "user123".to_string(),
    ip_address: Some("192.168.1.1".to_string()),
};

let resource = AuditResource {
    resource_type: "Transaction".to_string(),
    resource_id: transaction_id.to_string(),
};

let entry = service.create_entry(
    AuditActionType::TransactionCreated,
    actor,
    resource,
    None,
).await?;

// Build Merkle tree periodically
service.build_merkle_tree().await?;

// Get Merkle proof for verification
let proof = service.get_merkle_proof(entry_index).await?;
assert!(proof.verify());
```

## Requirements Satisfied

This implementation satisfies the following requirements from the design document:

- **Requirement 5.1**: Creates immutable audit entries within 100ms
- **Requirement 5.2**: Computes SHA-256 hash including previous entry hash
- **Requirement 5.3**: Validates complete hash chain from genesis
- **Requirement 5.4**: Returns entries with Merkle proof for verification
- **Requirement 5.5**: Detects tampering and identifies corrupted segments

## Property-Based Tests

The domain layer includes comprehensive property-based tests:

- **Property 8: Audit Hash Chain Integrity** (Requirements 5.2, 5.3)
  - Verifies hash chain integrity across all entries
  - Tests chain linkage from genesis to current
  - Validates tampering detection

- **Property 9: Merkle Proof Verification** (Requirement 5.4)
  - Verifies all generated proofs are valid
  - Tests proof generation for all leaves
  - Validates proof verification against root

All tests pass with 100+ iterations per property.

## Architecture

The service follows a layered architecture:

```
┌─────────────────────────────────────┐
│      AuditService (Service Layer)   │
│  - Business logic                   │
│  - Hash chain management            │
│  - Merkle tree construction         │
└─────────────────────────────────────┘
                 │
                 ▼
┌─────────────────────────────────────┐
│   AuditRepository (Data Layer)      │
│  - Database operations              │
│  - Query execution                  │
│  - Chain verification               │
└─────────────────────────────────────┘
                 │
                 ▼
┌─────────────────────────────────────┐
│      Domain Models                  │
│  - AuditEntry                       │
│  - MerkleTree                       │
│  - Hash computation                 │
└─────────────────────────────────────┘
```

## Security Considerations

- All audit entries are immutable once created
- Hash chain prevents undetected tampering
- Merkle tree enables efficient verification
- Startup verification ensures data integrity
- Critical alerts on tampering detection
- Detailed corruption identification for forensics
