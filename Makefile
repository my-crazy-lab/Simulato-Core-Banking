.PHONY: help build up down logs clean test migrate

# Default target
help:
	@echo "Core Banking Ledger - Docker Commands"
	@echo ""
	@echo "Usage: make [target]"
	@echo ""
	@echo "Targets:"
	@echo "  help          Show this help message"
	@echo "  build         Build all Docker images"
	@echo "  up            Start all services"
	@echo "  down          Stop all services"
	@echo "  logs          View logs from all services"
	@echo "  clean         Stop services and remove volumes"
	@echo "  test          Run tests"
	@echo "  migrate       Run database migrations"
	@echo "  infra-up      Start infrastructure services only"
	@echo "  infra-down    Stop infrastructure services"
	@echo "  restart       Restart all services"
	@echo "  ps            Show running services"
	@echo "  health        Check service health"

# Build all images
build:
	docker-compose build

# Start all services
up:
	docker-compose up -d
	@echo "Services started. Access points:"
	@echo "  REST API:    http://localhost:8080"
	@echo "  gRPC API:    localhost:50051"
	@echo "  Jaeger UI:   http://localhost:16686"
	@echo "  Prometheus:  http://localhost:9090"
	@echo "  Grafana:     http://localhost:3000 (admin/admin)"

# Stop all services
down:
	docker-compose down

# View logs
logs:
	docker-compose logs -f

# Clean everything
clean:
	docker-compose down -v --rmi all
	@echo "All services stopped, volumes and images removed"

# Run tests
test:
	cargo test --workspace

# Run database migrations
migrate:
	@echo "Running database migrations..."
	sqlx migrate run --database-url postgres://ledger_dev:dev_password@localhost:5432/ledger_dev

# Start infrastructure services only
infra-up:
	docker-compose up -d postgres redis kafka zookeeper jaeger prometheus grafana
	@echo "Infrastructure services started"

# Stop infrastructure services
infra-down:
	docker-compose stop postgres redis kafka zookeeper jaeger prometheus grafana

# Restart all services
restart:
	docker-compose restart

# Show running services
ps:
	docker-compose ps

# Check service health
health:
	@echo "Checking service health..."
	@docker-compose ps | grep -E "(healthy|Up)"
	@echo ""
	@echo "REST API health:"
	@curl -s http://localhost:8080/health | jq . || echo "REST API not responding"
