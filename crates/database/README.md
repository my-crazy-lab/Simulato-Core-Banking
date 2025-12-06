# Database Layer

This crate provides the database layer for the Core Banking Ledger system, including:

- PostgreSQL connection pooling with SQLx
- Database migrations
- Repository implementations for Account, Transaction, and Audit domains
- Property-based tests for database operations

## Setup

### Prerequisites

- PostgreSQL 14 or later
- Rust 1.70 or later

### Database Setup

1. Start PostgreSQL (using Docker):

```bash
docker run --name ledger-postgres \
  -e POSTGRES_PASSWORD=postgres \
  -e POSTGRES_DB=ledger \
  -p 5432:5432 \
  -d postgres:14
```

2. Set the DATABASE_URL environment variable:

```bash
export DATABASE_URL="postgres://postgres:postgres@localhost/ledger"
```

3. Run migrations:

```bash
sqlx database create
sqlx migrate run --source crates/database/migrations
```

## Running Tests

### Unit Tests (without database)

```bash
cargo test --package database
```

### Integration Tests (requires running database)

```bash
cargo test --package database -- --ignored
```

### Property-Based Tests

The property-based tests require a running PostgreSQL instance:

```bash
# Start PostgreSQL
docker-compose up -d postgres

# Run property tests
cargo test --package database prop_ -- --ignored --test-threads=1
```

**Note**: Property tests are marked with `#[ignore]` because they require a running database. Use `--test-threads=1` to avoid concurrent database access issues.

## Property Tests

### Property 6: Optimistic Lock Conflict Detection

**Location**: `crates/database/src/repositories/account_test.rs`

**Validates**: Requirements 3.3

**Description**: For any two concurrent updates to the same account with the same initial version, exactly one succeeds and one fails with a version conflict error.

This test verifies that the optimistic locking mechanism correctly detects and prevents concurrent modifications to the same account.

## Migrations

Migrations are located in `crates/database/migrations/` and are applied in order:

1. `20240101000001_create_accounts_table.sql` - Accounts with optimistic locking
2. `20240101000002_create_transactions_table.sql` - Immutable transactions
3. `20240101000003_create_journal_entries_table.sql` - Journal entries with double-entry validation
4. `20240101000004_create_audit_log_table.sql` - Audit log with hash chain
5. `20240101000005_create_idempotency_keys_table.sql` - Idempotency keys with TTL
6. `20240101000006_create_reconciliation_tables.sql` - Reconciliation batches and discrepancies

## Repository Pattern

Each domain has a corresponding repository:

- `AccountRepository` - Account CRUD operations with optimistic locking
- `TransactionRepository` - Transaction creation and retrieval with journal entries
- `AuditRepository` - Append-only audit log with hash chain verification

All repositories use SQLx for compile-time query verification and async/await for non-blocking I/O.
