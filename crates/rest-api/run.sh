#!/bin/bash
# Simple script to run the REST API server

set -e

echo "Starting Core Banking Ledger REST API..."
echo "Server will be available at http://127.0.0.1:8080"
echo ""
echo "Endpoints:"
echo "  Health:         GET  http://127.0.0.1:8080/health"
echo "  Transactions:   POST http://127.0.0.1:8080/api/v1/transactions"
echo "  Accounts:       POST http://127.0.0.1:8080/api/v1/accounts"
echo "  Audit:          GET  http://127.0.0.1:8080/api/v1/audit"
echo "  Reconciliation: POST http://127.0.0.1:8080/api/v1/reconciliation/trial-balance"
echo ""

cargo run --example server -p rest-api
