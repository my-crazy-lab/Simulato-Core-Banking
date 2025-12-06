use crate::conversions::ConversionError;
use crate::proto::ledger::v1::*;
use ledger_service::{LedgerServiceTrait, CreateTransactionRequest as ServiceCreateRequest, ReverseTransactionRequest as ServiceReverseRequest};
use tonic::{Request, Response, Status};
use tracing::{error, info, instrument};

/// gRPC server implementation for LedgerService
pub struct LedgerServiceImpl<L> {
    ledger_service: L,
}

impl<L> LedgerServiceImpl<L> {
    pub fn new(ledger_service: L) -> Self {
        Self { ledger_service }
    }
}

#[tonic::async_trait]
impl<L> ledger_service_server::LedgerService for LedgerServiceImpl<L>
where
    L: LedgerServiceTrait + Send + Sync + 'static,
{
    #[instrument(skip(self, request))]
    async fn create_transaction(
        &self,
        request: Request<CreateTransactionRequest>,
    ) -> Result<Response<CreateTransactionResponse>, Status> {
        info!("Received CreateTransaction request");

        let req = request.into_inner();

        // Validate request
        if req.idempotency_key.is_empty() {
            return Err(Status::invalid_argument("idempotency_key is required"));
        }

        if req.entries.is_empty() {
            return Err(Status::invalid_argument(
                "at least one journal entry is required",
            ));
        }

        // Convert entries
        let entries: Vec<domain::transaction::JournalEntry> = req
            .entries
            .into_iter()
            .map(|e| e.try_into())
            .collect::<Result<Vec<_>, ConversionError>>()
            .map_err(|e| Status::invalid_argument(format!("Invalid entry: {}", e)))?;

        let metadata = req
            .metadata
            .ok_or_else(|| Status::invalid_argument("metadata is required"))?
            .try_into()
            .map_err(|e: ConversionError| {
                Status::invalid_argument(format!("Invalid metadata: {}", e))
            })?;

        // Build service request
        let service_request = ServiceCreateRequest {
            idempotency_key: req.idempotency_key,
            entries,
            reference: metadata.reference,
            tags: metadata.tags,
            source_system: metadata.source_system,
            actor_id: metadata.actor_id,
        };

        // Call service
        match self
            .ledger_service
            .create_transaction(service_request)
            .await
        {
            Ok(transaction) => {
                info!(transaction_id = %transaction.id, "Transaction created successfully");
                Ok(Response::new(CreateTransactionResponse {
                    transaction: Some(transaction.into()),
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to create transaction");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_transaction(
        &self,
        request: Request<GetTransactionRequest>,
    ) -> Result<Response<GetTransactionResponse>, Status> {
        let req = request.into_inner();

        let id = uuid::Uuid::parse_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid transaction ID"))?;

        match self.ledger_service.get_transaction(id).await {
            Ok(Some(transaction)) => Ok(Response::new(GetTransactionResponse {
                transaction: Some(transaction.into()),
            })),
            Ok(None) => Err(Status::not_found("Transaction not found")),
            Err(e) => {
                error!(error = %e, "Failed to get transaction");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn reverse_transaction(
        &self,
        request: Request<ReverseTransactionRequest>,
    ) -> Result<Response<ReverseTransactionResponse>, Status> {
        let req = request.into_inner();

        if req.idempotency_key.is_empty() {
            return Err(Status::invalid_argument("idempotency_key is required"));
        }

        let transaction_id = uuid::Uuid::parse_str(&req.transaction_id)
            .map_err(|_| Status::invalid_argument("Invalid transaction_id"))?;

        let partial_amount = req
            .partial_amount
            .map(|s| {
                rust_decimal::Decimal::from_str_exact(&s)
                    .map_err(|_| Status::invalid_argument("Invalid partial_amount"))
            })
            .transpose()?;

        let service_request = ServiceReverseRequest {
            original_transaction_id: transaction_id,
            idempotency_key: req.idempotency_key,
            reason: req.reason,
            actor_id: "grpc-api".to_string(), // TODO: Extract from auth context
            partial_amount,
        };

        match self
            .ledger_service
            .reverse_transaction(service_request)
            .await
        {
            Ok(reversal) => {
                info!(reversal_id = %reversal.id, "Transaction reversed successfully");
                Ok(Response::new(ReverseTransactionResponse {
                    reversal_transaction: Some(reversal.into()),
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to reverse transaction");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_transaction_by_idempotency_key(
        &self,
        request: Request<GetTransactionByIdempotencyKeyRequest>,
    ) -> Result<Response<GetTransactionResponse>, Status> {
        let _req = request.into_inner();

        // This method is not implemented in the service trait yet
        // For now, return unimplemented
        Err(Status::unimplemented(
            "get_transaction_by_idempotency_key is not yet implemented",
        ))
    }
}

/// Map service errors to gRPC Status codes
fn map_service_error(error: ledger_service::LedgerServiceError) -> Status {
    use ledger_service::LedgerServiceError;

    match error {
        LedgerServiceError::ValidationError(_) => Status::invalid_argument(error.to_string()),
        LedgerServiceError::AccountNotFound { .. } => Status::not_found(error.to_string()),
        LedgerServiceError::InsufficientFunds { .. } => {
            Status::failed_precondition(error.to_string())
        }
        LedgerServiceError::IdempotencyConflict { .. } => {
            Status::already_exists(error.to_string())
        }
        LedgerServiceError::LockFailed { .. } => Status::unavailable(error.to_string()),
        LedgerServiceError::TransactionNotFound { .. } => Status::not_found(error.to_string()),
        LedgerServiceError::AlreadyReversed { .. } => {
            Status::failed_precondition(error.to_string())
        }
        LedgerServiceError::NotCommitted { .. } => Status::failed_precondition(error.to_string()),
        LedgerServiceError::DatabaseError(_) => Status::internal("Database error"),
        LedgerServiceError::LockServiceError(_) => Status::internal("Lock service error"),
        LedgerServiceError::IdempotencyServiceError(_) => {
            Status::internal("Idempotency service error")
        }
        LedgerServiceError::Internal(_) => Status::internal("Internal error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mock service for testing
    struct MockLedgerService;

    #[tonic::async_trait]
    impl LedgerServiceTrait for MockLedgerService {
        async fn create_transaction(
            &self,
            _request: ServiceCreateRequest,
        ) -> Result<domain::transaction::Transaction, ledger_service::LedgerServiceError> {
            unimplemented!()
        }

        async fn get_transaction(
            &self,
            _id: uuid::Uuid,
        ) -> Result<domain::transaction::Transaction, ledger_service::LedgerServiceError> {
            unimplemented!()
        }

        async fn reverse_transaction(
            &self,
            _request: ServiceReverseRequest,
        ) -> Result<domain::transaction::Transaction, ledger_service::LedgerServiceError> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn test_create_transaction_validates_idempotency_key() {
        let service = LedgerServiceImpl::new(MockLedgerService);

        let request = Request::new(CreateTransactionRequest {
            idempotency_key: String::new(),
            correlation_id: uuid::Uuid::new_v4().to_string(),
            causation_id: None,
            entries: vec![],
            metadata: None,
        });

        let result = service.create_transaction(request).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code(), tonic::Code::InvalidArgument);
    }

    #[tokio::test]
    async fn test_create_transaction_validates_entries() {
        let service = LedgerServiceImpl::new(MockLedgerService);

        let request = Request::new(CreateTransactionRequest {
            idempotency_key: "test-key".to_string(),
            correlation_id: uuid::Uuid::new_v4().to_string(),
            causation_id: None,
            entries: vec![],
            metadata: Some(TransactionMetadata {
                reference: None,
                tags: vec![],
                source_system: "test".to_string(),
                actor_id: "test-actor".to_string(),
            }),
        });

        let result = service.create_transaction(request).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code(), tonic::Code::InvalidArgument);
    }
}
