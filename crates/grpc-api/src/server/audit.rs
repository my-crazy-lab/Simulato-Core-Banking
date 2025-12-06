use crate::proto::ledger::v1::*;
use audit_service::AuditServiceTrait;
use tonic::{Request, Response, Status};
use tracing::{error, info, instrument};

/// gRPC server implementation for AuditService
pub struct AuditServiceImpl<A> {
    audit_service: A,
}

impl<A> AuditServiceImpl<A> {
    pub fn new(audit_service: A) -> Self {
        Self { audit_service }
    }
}

#[tonic::async_trait]
impl<A> audit_service_server::AuditService for AuditServiceImpl<A>
where
    A: AuditServiceTrait + Send + Sync + 'static,
{
    #[instrument(skip(self, request))]
    async fn create_audit_entry(
        &self,
        request: Request<CreateAuditEntryRequest>,
    ) -> Result<Response<CreateAuditEntryResponse>, Status> {
        info!("Received CreateAuditEntry request");

        let req = request.into_inner();

        // Convert action type
        let action_type = audit_action_type_from_proto(req.action_type)
            .map_err(|e| Status::invalid_argument(format!("Invalid action_type: {}", e)))?;

        // Convert actor
        let actor = req
            .actor
            .ok_or_else(|| Status::invalid_argument("actor is required"))?;
        let actor = domain::audit::AuditActor {
            actor_type: actor_type_from_proto(actor.actor_type)
                .map_err(|e| Status::invalid_argument(format!("Invalid actor_type: {}", e)))?,
            actor_id: actor.actor_id,
            ip_address: actor.ip_address,
        };

        // Convert resource
        let resource = req
            .resource
            .ok_or_else(|| Status::invalid_argument("resource is required"))?;
        let resource = domain::audit::AuditResource {
            resource_type: resource.resource_type,
            resource_id: resource.resource_id,
        };

        // Convert changes if provided
        let changes = req.changes.map(|c| domain::audit::AuditChanges {
            before: c
                .before
                .and_then(|s| serde_json::from_str(&s).ok()),
            after: c.after.and_then(|s| serde_json::from_str(&s).ok()),
        });

        // Call service (note: correlation_id is not used in the current service trait)
        match self
            .audit_service
            .create_entry(action_type, actor, resource, changes)
            .await
        {
            Ok(entry) => {
                info!(entry_id = %entry.id, sequence = entry.sequence, "Audit entry created");
                Ok(Response::new(CreateAuditEntryResponse {
                    entry: Some(entry.into()),
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to create audit entry");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_audit_entries(
        &self,
        request: Request<GetAuditEntriesRequest>,
    ) -> Result<Response<GetAuditEntriesResponse>, Status> {
        let req = request.into_inner();

        let start_time = req
            .start_time
            .map(|ts| {
                chrono::DateTime::from_timestamp(ts.seconds, ts.nanos as u32)
                    .ok_or_else(|| Status::invalid_argument("Invalid start_time"))
            })
            .transpose()?;

        let end_time = req
            .end_time
            .map(|ts| {
                chrono::DateTime::from_timestamp(ts.seconds, ts.nanos as u32)
                    .ok_or_else(|| Status::invalid_argument("Invalid end_time"))
            })
            .transpose()?;

        let page = req.page.unwrap_or(1).max(1) as i64;
        let page_size = req.page_size.unwrap_or(50).clamp(1, 1000) as i64;
        
        let offset = (page - 1) * page_size;

        // Note: The current service trait doesn't support filtering by resource_type, resource_id, actor_id, or time range
        // This is a simplified implementation
        match self.audit_service.get_entries(page_size, offset).await {
            Ok(entries) => {
                let proto_entries: Vec<AuditEntry> =
                    entries.into_iter().map(Into::into).collect();

                Ok(Response::new(GetAuditEntriesResponse {
                    entries: proto_entries,
                    total_count: 0, // Not available in current service trait
                    page: page as i32,
                    page_size: page_size as i32,
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to get audit entries");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn verify_audit_integrity(
        &self,
        request: Request<VerifyAuditIntegrityRequest>,
    ) -> Result<Response<VerifyAuditIntegrityResponse>, Status> {
        let _req = request.into_inner();

        // Note: The current service trait doesn't support range-based verification
        match self.audit_service.verify_integrity().await {
            Ok(is_valid) => {
                if is_valid {
                    info!("Audit chain integrity verified");
                    Ok(Response::new(VerifyAuditIntegrityResponse {
                        is_valid: true,
                        corrupted_sequence: None,
                        message: "Audit chain integrity verified".to_string(),
                    }))
                } else {
                    error!("Audit chain integrity violation detected");
                    Ok(Response::new(VerifyAuditIntegrityResponse {
                        is_valid: false,
                        corrupted_sequence: None,
                        message: "Audit chain integrity violation detected".to_string(),
                    }))
                }
            }
            Err(e) => {
                error!(error = %e, "Failed to verify audit integrity");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_merkle_proof(
        &self,
        request: Request<GetMerkleProofRequest>,
    ) -> Result<Response<GetMerkleProofResponse>, Status> {
        let req = request.into_inner();

        // Parse entry_id as index (the service trait expects usize index, not UUID)
        let entry_index = req
            .entry_id
            .parse::<usize>()
            .map_err(|_| Status::invalid_argument("entry_id must be a valid index"))?;

        match self.audit_service.get_merkle_proof(entry_index).await {
            Ok(proof) => Ok(Response::new(GetMerkleProofResponse {
                proof: Some(proof.into()),
            })),
            Err(e) => {
                error!(error = %e, "Failed to get Merkle proof");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn verify_merkle_proof(
        &self,
        request: Request<VerifyMerkleProofRequest>,
    ) -> Result<Response<VerifyMerkleProofResponse>, Status> {
        let req = request.into_inner();

        let proof = req
            .proof
            .ok_or_else(|| Status::invalid_argument("proof is required"))?;

        // Convert proto proof to domain proof
        let domain_proof = domain::audit::MerkleProof {
            leaf_hash: proof.leaf_hash,
            proof: proof
                .proof
                .into_iter()
                .map(|elem| {
                    let position = match Position::try_from(elem.position) {
                        Ok(Position::PositionLeft) => domain::audit::Position::Left,
                        Ok(Position::PositionRight) => domain::audit::Position::Right,
                        _ => domain::audit::Position::Left, // Default
                    };
                    domain::audit::ProofElement {
                        hash: elem.hash,
                        position,
                    }
                })
                .collect(),
            root: proof.root,
        };

        let is_valid = domain_proof.verify();

        Ok(Response::new(VerifyMerkleProofResponse {
            is_valid,
            message: if is_valid {
                "Merkle proof is valid".to_string()
            } else {
                "Merkle proof is invalid".to_string()
            },
        }))
    }
}

// Helper functions for enum conversions
fn audit_action_type_from_proto(
    proto: i32,
) -> Result<domain::audit::AuditActionType, ConversionError> {
    match AuditActionType::try_from(proto) {
        Ok(AuditActionType::AuditActionTypeTransactionCreated) => {
            Ok(domain::audit::AuditActionType::TransactionCreated)
        }
        Ok(AuditActionType::AuditActionTypeTransactionReversed) => {
            Ok(domain::audit::AuditActionType::TransactionReversed)
        }
        Ok(AuditActionType::AuditActionTypeAccountCreated) => {
            Ok(domain::audit::AuditActionType::AccountCreated)
        }
        Ok(AuditActionType::AuditActionTypeAccountUpdated) => {
            Ok(domain::audit::AuditActionType::AccountUpdated)
        }
        Ok(AuditActionType::AuditActionTypeBalanceUpdated) => {
            Ok(domain::audit::AuditActionType::BalanceUpdated)
        }
        Ok(AuditActionType::AuditActionTypeLockAcquired) => {
            Ok(domain::audit::AuditActionType::LockAcquired)
        }
        Ok(AuditActionType::AuditActionTypeLockReleased) => {
            Ok(domain::audit::AuditActionType::LockReleased)
        }
        _ => Err(ConversionError::InvalidEnum(
            "AuditActionType".to_string(),
        )),
    }
}

fn actor_type_from_proto(proto: i32) -> Result<domain::audit::ActorType, ConversionError> {
    match ActorType::try_from(proto) {
        Ok(ActorType::ActorTypeUser) => Ok(domain::audit::ActorType::User),
        Ok(ActorType::ActorTypeService) => Ok(domain::audit::ActorType::Service),
        Ok(ActorType::ActorTypeSystem) => Ok(domain::audit::ActorType::System),
        _ => Err(ConversionError::InvalidEnum("ActorType".to_string())),
    }
}

#[derive(Debug)]
enum ConversionError {
    InvalidEnum(String),
}

impl std::fmt::Display for ConversionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConversionError::InvalidEnum(s) => write!(f, "Invalid enum: {}", s),
        }
    }
}

/// Map service errors to gRPC Status codes
fn map_service_error(error: audit_service::AuditServiceError) -> Status {
    use audit_service::AuditServiceError;

    match error {
        AuditServiceError::ValidationError(_) => Status::invalid_argument(error.to_string()),
        AuditServiceError::EntryNotFound { .. } => Status::not_found(error.to_string()),
        AuditServiceError::IntegrityViolation { .. } => Status::data_loss(error.to_string()),
        AuditServiceError::MerkleTreeNotBuilt => Status::failed_precondition(error.to_string()),
        AuditServiceError::DatabaseError(_) => Status::internal("Database error"),
        AuditServiceError::Internal(_) => Status::internal("Internal error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mock service for testing
    struct MockAuditService;

    #[tonic::async_trait]
    impl AuditServiceTrait for MockAuditService {
        async fn create_entry(
            &self,
            _action_type: domain::audit::AuditActionType,
            _actor: domain::audit::AuditActor,
            _resource: domain::audit::AuditResource,
            _changes: Option<domain::audit::AuditChanges>,
        ) -> Result<domain::audit::AuditEntry, audit_service::AuditServiceError> {
            unimplemented!()
        }

        async fn verify_integrity(
            &self,
        ) -> Result<bool, audit_service::AuditServiceError> {
            unimplemented!()
        }

        async fn get_entries(
            &self,
            _limit: i64,
            _offset: i64,
        ) -> Result<Vec<domain::audit::AuditEntry>, audit_service::AuditServiceError> {
            unimplemented!()
        }

        async fn get_merkle_proof(
            &self,
            _entry_index: usize,
        ) -> Result<domain::audit::MerkleProof, audit_service::AuditServiceError> {
            unimplemented!()
        }

        async fn build_merkle_tree(&self) -> Result<(), audit_service::AuditServiceError> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn test_create_audit_entry_validates_actor() {
        let service = AuditServiceImpl::new(MockAuditService);

        let request = Request::new(CreateAuditEntryRequest {
            action_type: AuditActionType::AuditActionTypeTransactionCreated as i32,
            actor: None,
            resource: Some(AuditResource {
                resource_type: "transaction".to_string(),
                resource_id: uuid::Uuid::new_v4().to_string(),
            }),
            changes: None,
            correlation_id: uuid::Uuid::new_v4().to_string(),
        });

        let result = service.create_audit_entry(request).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code(), tonic::Code::InvalidArgument);
    }

    #[tokio::test]
    async fn test_create_audit_entry_validates_resource() {
        let service = AuditServiceImpl::new(MockAuditService);

        let request = Request::new(CreateAuditEntryRequest {
            action_type: AuditActionType::AuditActionTypeTransactionCreated as i32,
            actor: Some(AuditActor {
                actor_type: ActorType::ActorTypeUser as i32,
                actor_id: "user-123".to_string(),
                ip_address: None,
            }),
            resource: None,
            changes: None,
            correlation_id: uuid::Uuid::new_v4().to_string(),
        });

        let result = service.create_audit_entry(request).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code(), tonic::Code::InvalidArgument);
    }
}
