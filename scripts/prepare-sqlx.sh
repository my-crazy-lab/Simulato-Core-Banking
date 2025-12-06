#!/bin/bash
set -e

echo "Starting PostgreSQL..."
docker-compose up -d postgres

echo "Waiting for PostgreSQL to be ready..."
sleep 5

echo "Setting DATABASE_URL..."
export DATABASE_URL="postgres://postgres:postgres@localhost/ledger"

echo "Creating database..."
sqlx database create || true

echo "Running migrations..."
sqlx migrate run --source crates/database/migrations

echo "Preparing SQLx offline data..."
cargo sqlx prepare --package database

echo "Done! You can now build without DATABASE_URL set."
