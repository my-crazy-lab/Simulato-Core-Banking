use crate::conversions::ConversionError;
use crate::proto::ledger::v1::*;
use account_service::{AccountServiceTrait, CreateAccountRequest as ServiceCreateRequest};
use tonic::{Request, Response, Status};
use tracing::{error, info, instrument};

/// gRPC server implementation for AccountService
pub struct AccountServiceImpl<A> {
    account_service: A,
}

impl<A> AccountServiceImpl<A> {
    pub fn new(account_service: A) -> Self {
        Self { account_service }
    }
}

#[tonic::async_trait]
impl<A> account_service_server::AccountService for AccountServiceImpl<A>
where
    A: AccountServiceTrait + Send + Sync + 'static,
{
    #[instrument(skip(self, request))]
    async fn create_account(
        &self,
        request: Request<CreateAccountRequest>,
    ) -> Result<Response<CreateAccountResponse>, Status> {
        info!("Received CreateAccount request");

        let req = request.into_inner();

        // Validate request
        if req.code.is_empty() {
            return Err(Status::invalid_argument("code is required"));
        }

        if req.name.is_empty() {
            return Err(Status::invalid_argument("name is required"));
        }

        // Convert account type
        let account_type = crate::conversions::account_type_from_proto(req.account_type)
            .map_err(|e| Status::invalid_argument(format!("Invalid account_type: {}", e)))?;

        // Parse currency
        let currency = domain::currency::Currency::from_str(&req.currency)
            .map_err(|e| Status::invalid_argument(format!("Invalid currency: {}", e)))?;

        // Parse parent_id if provided
        let parent_id = req
            .parent_id
            .map(|id| uuid::Uuid::parse_str(&id))
            .transpose()
            .map_err(|_| Status::invalid_argument("Invalid parent_id"))?;

        // Convert limits
        let limits = req
            .limits
            .map(|l| l.try_into())
            .transpose()
            .map_err(|e: ConversionError| {
                Status::invalid_argument(format!("Invalid limits: {}", e))
            })?;

        // Build service request
        let service_request = ServiceCreateRequest {
            code: req.code,
            name: req.name,
            account_type,
            currency,
            parent_id,
            limits,
        };

        // Call service
        match self.account_service.create_account(service_request).await {
            Ok(account) => {
                info!(account_id = %account.id, "Account created successfully");
                Ok(Response::new(CreateAccountResponse {
                    account: Some(account.into()),
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to create account");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_account(
        &self,
        request: Request<GetAccountRequest>,
    ) -> Result<Response<GetAccountResponse>, Status> {
        let req = request.into_inner();

        let id = uuid::Uuid::parse_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid account ID"))?;

        match self.account_service.get_account(id).await {
            Ok(Some(account)) => Ok(Response::new(GetAccountResponse {
                account: Some(account.into()),
            })),
            Ok(None) => Err(Status::not_found("Account not found")),
            Err(e) => {
                error!(error = %e, "Failed to get account");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn update_account(
        &self,
        request: Request<UpdateAccountRequest>,
    ) -> Result<Response<UpdateAccountResponse>, Status> {
        let req = request.into_inner();

        let id = uuid::Uuid::parse_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid account ID"))?;

        let limits = req
            .limits
            .map(|l| l.try_into())
            .transpose()
            .map_err(|e: ConversionError| {
                Status::invalid_argument(format!("Invalid limits: {}", e))
            })?;

        let service_request = account_service::UpdateAccountRequest {
            id,
            name: req.name,
            limits,
            status: None, // Not exposed in gRPC API for now
        };

        match self.account_service.update_account(service_request).await {
            Ok(account) => {
                info!(account_id = %account.id, "Account updated successfully");
                Ok(Response::new(UpdateAccountResponse {
                    account: Some(account.into()),
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to update account");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn deactivate_account(
        &self,
        request: Request<DeactivateAccountRequest>,
    ) -> Result<Response<DeactivateAccountResponse>, Status> {
        let req = request.into_inner();

        let id = uuid::Uuid::parse_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid account ID"))?;

        let service_request = account_service::DeactivateAccountRequest {
            id,
            reason: "Deactivated via gRPC API".to_string(),
        };

        match self
            .account_service
            .deactivate_account(service_request)
            .await
        {
            Ok(account) => {
                info!(account_id = %account.id, "Account deactivated successfully");
                Ok(Response::new(DeactivateAccountResponse {
                    account: Some(account.into()),
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to deactivate account");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_account_statement(
        &self,
        request: Request<GetAccountStatementRequest>,
    ) -> Result<Response<GetAccountStatementResponse>, Status> {
        let req = request.into_inner();

        let account_id = uuid::Uuid::parse_str(&req.account_id)
            .map_err(|_| Status::invalid_argument("Invalid account_id"))?;

        let start_date = req
            .start_date
            .map(|ts| {
                chrono::DateTime::from_timestamp(ts.seconds, ts.nanos as u32)
                    .ok_or_else(|| Status::invalid_argument("Invalid start_date"))
            })
            .transpose()?;

        let end_date = req
            .end_date
            .map(|ts| {
                chrono::DateTime::from_timestamp(ts.seconds, ts.nanos as u32)
                    .ok_or_else(|| Status::invalid_argument("Invalid end_date"))
            })
            .transpose()?;

        let page = req.page.unwrap_or(1).max(1) as usize;
        let page_size = req.page_size.unwrap_or(50).clamp(1, 1000) as usize;

        match self
            .account_service
            .get_account_statement(account_id, start_date, end_date, page, page_size)
            .await
        {
            Ok(statement) => {
                // Convert statement entries to proto format
                let proto_entries: Vec<StatementEntry> = statement
                    .entries
                    .into_iter()
                    .map(|e| {
                        let (debit, credit) = match e.entry_type {
                            domain::transaction::EntryType::Debit => (e.amount.to_string(), String::new()),
                            domain::transaction::EntryType::Credit => (String::new(), e.amount.to_string()),
                        };

                        StatementEntry {
                            transaction_id: e.transaction_id.to_string(),
                            timestamp: Some(crate::conversions::datetime_to_timestamp(e.timestamp)),
                            description: e.description.unwrap_or_default(),
                            debit,
                            credit,
                            running_balance: e.running_balance.to_string(),
                        }
                    })
                    .collect();

                Ok(Response::new(GetAccountStatementResponse {
                    entries: proto_entries,
                    total_count: statement.total_entries as i32,
                    page: statement.page as i32,
                    page_size: statement.page_size as i32,
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to get account statement");
                Err(map_service_error(e))
            }
        }
    }

    #[instrument(skip(self, request))]
    async fn get_account_hierarchy(
        &self,
        request: Request<GetAccountHierarchyRequest>,
    ) -> Result<Response<GetAccountHierarchyResponse>, Status> {
        let req = request.into_inner();

        let root_account_id = req
            .root_account_id
            .map(|id| uuid::Uuid::parse_str(&id))
            .transpose()
            .map_err(|_| Status::invalid_argument("Invalid root_account_id"))?
            .ok_or_else(|| Status::invalid_argument("root_account_id is required"))?;

        match self
            .account_service
            .get_account_hierarchy(root_account_id)
            .await
        {
            Ok(hierarchy) => {
                // Convert hierarchy to proto format
                fn convert_node(node: account_service::AccountHierarchyNode) -> AccountNode {
                    AccountNode {
                        account: Some(node.account.into()),
                        children: node.children.into_iter().map(convert_node).collect(),
                        aggregated_balance: node.aggregated_balance.to_string(),
                    }
                }

                let proto_node = convert_node(hierarchy);
                Ok(Response::new(GetAccountHierarchyResponse {
                    nodes: vec![proto_node],
                }))
            }
            Err(e) => {
                error!(error = %e, "Failed to get account hierarchy");
                Err(map_service_error(e))
            }
        }
    }
}

/// Map service errors to gRPC Status codes
fn map_service_error(error: account_service::AccountServiceError) -> Status {
    use account_service::AccountServiceError;

    match error {
        AccountServiceError::ValidationError(_) => Status::invalid_argument(error.to_string()),
        AccountServiceError::AccountNotFound { .. } => Status::not_found(error.to_string()),
        AccountServiceError::AccountNotActive { .. } => {
            Status::failed_precondition(error.to_string())
        }
        AccountServiceError::NonZeroBalance { .. } => {
            Status::failed_precondition(error.to_string())
        }
        AccountServiceError::HierarchyDepthExceeded { .. } => {
            Status::invalid_argument(error.to_string())
        }
        AccountServiceError::ParentNotFound { .. } => Status::not_found(error.to_string()),
        AccountServiceError::DatabaseError(_) => Status::internal("Database error"),
        AccountServiceError::Internal(_) => Status::internal("Internal error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mock service for testing
    struct MockAccountService;

    #[tonic::async_trait]
    impl AccountServiceTrait for MockAccountService {
        async fn create_account(
            &self,
            _request: ServiceCreateRequest,
        ) -> Result<domain::account::Account, account_service::AccountServiceError> {
            unimplemented!()
        }

        async fn get_account(
            &self,
            _id: uuid::Uuid,
        ) -> Result<domain::account::Account, account_service::AccountServiceError> {
            unimplemented!()
        }

        async fn update_account(
            &self,
            _request: account_service::UpdateAccountRequest,
        ) -> Result<domain::account::Account, account_service::AccountServiceError> {
            unimplemented!()
        }

        async fn deactivate_account(
            &self,
            _request: account_service::DeactivateAccountRequest,
        ) -> Result<domain::account::Account, account_service::AccountServiceError> {
            unimplemented!()
        }

        async fn get_account_hierarchy(
            &self,
            _root_id: uuid::Uuid,
        ) -> Result<account_service::AccountHierarchyNode, account_service::AccountServiceError>
        {
            unimplemented!()
        }

        async fn get_account_statement(
            &self,
            _account_id: uuid::Uuid,
            _start_date: Option<chrono::DateTime<chrono::Utc>>,
            _end_date: Option<chrono::DateTime<chrono::Utc>>,
            _page: usize,
            _page_size: usize,
        ) -> Result<account_service::AccountStatement, account_service::AccountServiceError> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn test_create_account_validates_code() {
        let service = AccountServiceImpl::new(MockAccountService);

        let request = Request::new(CreateAccountRequest {
            code: String::new(),
            name: "Test Account".to_string(),
            account_type: AccountType::AccountTypeAsset as i32,
            currency: "USD".to_string(),
            parent_id: None,
            limits: Some(AccountLimits {
                per_transaction: None,
                daily: None,
                weekly: None,
                monthly: None,
                allow_overdraft: false,
                overdraft_limit: None,
            }),
        });

        let result = service.create_account(request).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code(), tonic::Code::InvalidArgument);
    }

    #[tokio::test]
    async fn test_create_account_validates_name() {
        let service = AccountServiceImpl::new(MockAccountService);

        let request = Request::new(CreateAccountRequest {
            code: "ACC001".to_string(),
            name: String::new(),
            account_type: AccountType::AccountTypeAsset as i32,
            currency: "USD".to_string(),
            parent_id: None,
            limits: Some(AccountLimits {
                per_transaction: None,
                daily: None,
                weekly: None,
                monthly: None,
                allow_overdraft: false,
                overdraft_limit: None,
            }),
        });

        let result = service.create_account(request).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code(), tonic::Code::InvalidArgument);
    }
}
