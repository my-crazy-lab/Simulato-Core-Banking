# REST API Examples

This document provides example requests and responses for the Core Banking Ledger REST API.

## Base URL

```
http://localhost:8080
```

## Authentication

All requests should include appropriate authentication headers (to be implemented).

## Transaction Endpoints

### Create Transaction

Create a new double-entry transaction.

**Request:**
```bash
curl -X POST http://localhost:8080/api/v1/transactions \
  -H "Content-Type: application/json" \
  -H "x-idempotency-key: unique-key-123" \
  -d '{
    "entries": [
      {
        "account_id": "123e4567-e89b-12d3-a456-426614174000",
        "entry_type": "Debit",
        "amount": "100.00",
        "currency": "USD",
        "description": "Payment received"
      },
      {
        "account_id": "123e4567-e89b-12d3-a456-426614174001",
        "entry_type": "Credit",
        "amount": "100.00",
        "currency": "USD",
        "description": "Revenue"
      }
    ],
    "reference": "INV-001",
    "tags": ["invoice", "payment"],
    "source_system": "billing-system",
    "actor_id": "user-123"
  }'
```

**Response (201 Created):**
```json
{
  "id": "987e6543-e21b-12d3-a456-426614174000",
  "idempotency_key": "unique-key-123",
  "correlation_id": "abc12345-e89b-12d3-a456-426614174000",
  "status": "Committed",
  "entries": [
    {
      "id": "111e1111-e89b-12d3-a456-426614174000",
      "account_id": "123e4567-e89b-12d3-a456-426614174000",
      "entry_type": "Debit",
      "amount": "100.00",
      "currency": "USD",
      "description": "Payment received"
    },
    {
      "id": "222e2222-e89b-12d3-a456-426614174000",
      "account_id": "123e4567-e89b-12d3-a456-426614174001",
      "entry_type": "Credit",
      "amount": "100.00",
      "currency": "USD",
      "description": "Revenue"
    }
  ],
  "created_at": "2024-01-15T10:30:00Z",
  "committed_at": "2024-01-15T10:30:00.123Z"
}
```

### Get Transaction

Retrieve a transaction by ID.

**Request:**
```bash
curl http://localhost:8080/api/v1/transactions/987e6543-e21b-12d3-a456-426614174000
```

**Response (200 OK):**
```json
{
  "id": "987e6543-e21b-12d3-a456-426614174000",
  "idempotency_key": "unique-key-123",
  "correlation_id": "abc12345-e89b-12d3-a456-426614174000",
  "status": "Committed",
  "entries": [...],
  "created_at": "2024-01-15T10:30:00Z",
  "committed_at": "2024-01-15T10:30:00.123Z"
}
```

### Reverse Transaction

Reverse a previously committed transaction.

**Request:**
```bash
curl -X POST http://localhost:8080/api/v1/transactions/987e6543-e21b-12d3-a456-426614174000/reverse \
  -H "Content-Type: application/json" \
  -H "x-idempotency-key: reversal-key-456" \
  -d '{
    "reason": "Customer refund",
    "partial_amount": null
  }'
```

**Response (201 Created):**
```json
{
  "id": "999e9999-e21b-12d3-a456-426614174000",
  "idempotency_key": "reversal-key-456",
  "correlation_id": "def67890-e89b-12d3-a456-426614174000",
  "status": "Committed",
  "entries": [...],
  "created_at": "2024-01-15T11:00:00Z",
  "committed_at": "2024-01-15T11:00:00.456Z"
}
```

## Account Endpoints

### Create Account

Create a new account in the chart of accounts.

**Request:**
```bash
curl -X POST http://localhost:8080/api/v1/accounts \
  -H "Content-Type: application/json" \
  -d '{
    "code": "1000",
    "name": "Cash Account",
    "account_type": "Asset",
    "currency": "USD",
    "parent_id": null,
    "limits": {
      "per_transaction": "10000.00",
      "daily": "50000.00",
      "weekly": "200000.00",
      "monthly": "500000.00",
      "allow_overdraft": false,
      "overdraft_limit": null
    }
  }'
```

**Response (201 Created):**
```json
{
  "id": "acc11111-e89b-12d3-a456-426614174000",
  "code": "1000",
  "name": "Cash Account",
  "account_type": "Asset",
  "currency": "USD",
  "parent_id": null,
  "status": "Active",
  "balance": {
    "current": "0.00",
    "available": "0.00",
    "pending": "0.00",
    "hold": "0.00"
  },
  "limits": {
    "per_transaction": "10000.00",
    "daily": "50000.00",
    "weekly": "200000.00",
    "monthly": "500000.00",
    "allow_overdraft": false,
    "overdraft_limit": null
  },
  "version": 1,
  "created_at": "2024-01-15T10:00:00Z",
  "updated_at": "2024-01-15T10:00:00Z"
}
```

### Get Account

Retrieve account details with current balance.

**Request:**
```bash
curl http://localhost:8080/api/v1/accounts/acc11111-e89b-12d3-a456-426614174000
```

**Response (200 OK):**
```json
{
  "id": "acc11111-e89b-12d3-a456-426614174000",
  "code": "1000",
  "name": "Cash Account",
  "account_type": "Asset",
  "currency": "USD",
  "parent_id": null,
  "status": "Active",
  "balance": {
    "current": "15000.00",
    "available": "14500.00",
    "pending": "500.00",
    "hold": "0.00"
  },
  "limits": {...},
  "version": 5,
  "created_at": "2024-01-15T10:00:00Z",
  "updated_at": "2024-01-15T12:00:00Z"
}
```

### Update Account

Update account properties.

**Request:**
```bash
curl -X PATCH http://localhost:8080/api/v1/accounts/acc11111-e89b-12d3-a456-426614174000 \
  -H "Content-Type: application/json" \
  -d '{
    "name": "Primary Cash Account",
    "limits": {
      "per_transaction": "15000.00",
      "daily": "75000.00",
      "allow_overdraft": false
    }
  }'
```

**Response (200 OK):**
```json
{
  "id": "acc11111-e89b-12d3-a456-426614174000",
  "code": "1000",
  "name": "Primary Cash Account",
  "account_type": "Asset",
  "currency": "USD",
  "parent_id": null,
  "status": "Active",
  "balance": {...},
  "limits": {
    "per_transaction": "15000.00",
    "daily": "75000.00",
    "weekly": "200000.00",
    "monthly": "500000.00",
    "allow_overdraft": false,
    "overdraft_limit": null
  },
  "version": 6,
  "created_at": "2024-01-15T10:00:00Z",
  "updated_at": "2024-01-15T13:00:00Z"
}
```

### Get Account Statement

Retrieve transaction history for an account.

**Request:**
```bash
curl "http://localhost:8080/api/v1/accounts/acc11111-e89b-12d3-a456-426614174000/statement?page=1&page_size=50"
```

**Response (200 OK):**
```json
{
  "account_id": "acc11111-e89b-12d3-a456-426614174000",
  "entries": [
    {
      "transaction_id": "tx111111-e89b-12d3-a456-426614174000",
      "timestamp": "2024-01-15T10:30:00Z",
      "entry_type": "Debit",
      "amount": "100.00",
      "running_balance": "100.00",
      "description": "Payment received"
    },
    {
      "transaction_id": "tx222222-e89b-12d3-a456-426614174000",
      "timestamp": "2024-01-15T11:00:00Z",
      "entry_type": "Credit",
      "amount": "50.00",
      "running_balance": "50.00",
      "description": "Transfer out"
    }
  ],
  "page": 1,
  "page_size": 50,
  "total_entries": 2
}
```

## Audit Endpoints

### List Audit Entries

Retrieve audit trail entries with filtering.

**Request:**
```bash
curl "http://localhost:8080/api/v1/audit?action_type=TransactionCreated&page=1&page_size=50"
```

**Response (200 OK):**
```json
{
  "entries": [
    {
      "id": "audit111-e89b-12d3-a456-426614174000",
      "sequence": 1,
      "timestamp": "2024-01-15T10:30:00Z",
      "action_type": "TransactionCreated",
      "actor": {
        "actor_type": "User",
        "actor_id": "user-123",
        "ip_address": "192.168.1.100"
      },
      "resource": {
        "resource_type": "Transaction",
        "resource_id": "tx111111-e89b-12d3-a456-426614174000"
      },
      "changes": {
        "before": null,
        "after": {...}
      },
      "previous_hash": "abc123...",
      "entry_hash": "def456..."
    }
  ],
  "page": 1,
  "page_size": 50,
  "total_entries": 1
}
```

### Get Merkle Proof

Get cryptographic proof for an audit entry.

**Request:**
```bash
curl http://localhost:8080/api/v1/audit/audit111-e89b-12d3-a456-426614174000/proof
```

**Response (200 OK):**
```json
{
  "leaf_hash": "abc123def456...",
  "proof": [
    {
      "hash": "789ghi012jkl...",
      "position": "Left"
    },
    {
      "hash": "345mno678pqr...",
      "position": "Right"
    }
  ],
  "root": "root123456..."
}
```

### Verify Integrity

Verify audit trail integrity.

**Request:**
```bash
curl -X POST http://localhost:8080/api/v1/audit/verify \
  -H "Content-Type: application/json" \
  -d '{
    "from_sequence": 1,
    "to_sequence": 1000
  }'
```

**Response (200 OK):**
```json
{
  "is_valid": true,
  "verified_entries": 1000,
  "merkle_root": "root123456...",
  "corrupted_segments": []
}
```

## Reconciliation Endpoints

### Run Trial Balance

Execute trial balance reconciliation.

**Request:**
```bash
curl -X POST http://localhost:8080/api/v1/reconciliation/trial-balance \
  -H "Content-Type: application/json" \
  -d '{
    "as_of_date": "2024-01-15T23:59:59Z",
    "account_types": ["Asset", "Liability", "Equity"]
  }'
```

**Response (200 OK):**
```json
{
  "batch_id": "batch111-e89b-12d3-a456-426614174000",
  "as_of_date": "2024-01-15T23:59:59Z",
  "total_debits": "1000000.00",
  "total_credits": "1000000.00",
  "is_balanced": true,
  "difference": "0.00",
  "accounts": [
    {
      "account_id": "acc11111-e89b-12d3-a456-426614174000",
      "account_code": "1000",
      "account_name": "Cash Account",
      "account_type": "Asset",
      "debit_balance": "50000.00",
      "credit_balance": "0.00"
    },
    {
      "account_id": "acc22222-e89b-12d3-a456-426614174000",
      "account_code": "2000",
      "account_name": "Accounts Payable",
      "account_type": "Liability",
      "debit_balance": "0.00",
      "credit_balance": "30000.00"
    }
  ]
}
```

### List Discrepancies

Retrieve reconciliation discrepancies.

**Request:**
```bash
curl "http://localhost:8080/api/v1/reconciliation/discrepancies?severity=High&status=Open&page=1&page_size=50"
```

**Response (200 OK):**
```json
{
  "discrepancies": [
    {
      "id": "disc111-e89b-12d3-a456-426614174000",
      "batch_id": "batch111-e89b-12d3-a456-426614174000",
      "discrepancy_type": "BalanceMismatch",
      "severity": "High",
      "amount_difference": "100.00",
      "affected_accounts": [
        "acc11111-e89b-12d3-a456-426614174000",
        "acc22222-e89b-12d3-a456-426614174000"
      ],
      "description": "Balance mismatch detected between GL and subledger",
      "status": "Open",
      "created_at": "2024-01-15T14:00:00Z",
      "resolved_at": null,
      "resolved_by": null
    }
  ],
  "page": 1,
  "page_size": 50,
  "total_discrepancies": 1
}
```

## Error Responses

All errors follow a consistent format:

**Example Error (400 Bad Request):**
```json
{
  "error": {
    "code": "BAD_REQUEST",
    "message": "Missing x-idempotency-key header",
    "details": null,
    "trace_id": "trace-abc-123",
    "timestamp": "2024-01-15T10:30:00Z"
  }
}
```

**Example Error (422 Unprocessable Entity):**
```json
{
  "error": {
    "code": "UNPROCESSABLE_ENTITY",
    "message": "Insufficient funds: account=acc11111-e89b-12d3-a456-426614174000, available=100.00, required=150.00",
    "details": {
      "account_id": "acc11111-e89b-12d3-a456-426614174000",
      "available_balance": "100.00",
      "required_amount": "150.00"
    },
    "trace_id": "trace-def-456",
    "timestamp": "2024-01-15T10:30:00Z"
  }
}
```

## Headers

### Request Headers

- `Content-Type: application/json` - Required for POST/PATCH requests
- `x-idempotency-key: <unique-key>` - Required for mutating operations (transactions, reversals)

### Response Headers

- `x-trace-id: <uuid>` - Unique trace ID for request tracking
- `access-control-allow-origin: *` - CORS header
- `content-type: application/json` - Response content type
