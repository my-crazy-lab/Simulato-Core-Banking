# Multi-stage build for Core Banking Ledger services
# Usage: docker build --build-arg SERVICE=rest-api -f docker/Dockerfile .

ARG SERVICE=rest-api

FROM rust:1.75-slim as builder

# Install build dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*

# Create app directory
WORKDIR /app

# Copy workspace files
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY config ./config

# Build argument for service name
ARG SERVICE

# Build the application in release mode
RUN cargo build --release -p ${SERVICE}

# Runtime stage
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Create app user
RUN useradd -m -u 1000 ledger

# Create app directory
WORKDIR /app

# Build argument for service name
ARG SERVICE

# Copy binary from builder
COPY --from=builder /app/target/release/${SERVICE} /usr/local/bin/service

# Copy configuration files
COPY --from=builder /app/config /app/config

# Change ownership
RUN chown -R ledger:ledger /app

# Switch to app user
USER ledger

# Expose common ports (override in docker-compose if needed)
EXPOSE 8080 50051 9090

# Run the application
CMD ["service"]
