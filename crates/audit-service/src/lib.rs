use async_trait::async_trait;
use chrono::{DateTime, Utc};
use database::repositories::audit::AuditRepository;
use domain::audit::{AuditActionType, AuditActor, AuditChanges, AuditEntry, AuditResource, MerkleProof, MerkleTree};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{error, info, warn};
use uuid::Uuid;

/// Errors that can occur in the audit service
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    #[error("Database error: {0}")]
    DatabaseError(#[from] database::error::DatabaseError),
    
    #[error("Audit chain integrity violation at sequence {sequence}")]
    IntegrityViolation { sequence: u64 },
    
    #[error("Merkle tree not built yet")]
    MerkleTreeNotBuilt,
    
    #[error("Invalid leaf index: {index}")]
    InvalidLeafIndex { index: usize },
    
    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

pub type Result<T> = std::result::Result<T, AuditError>;

/// Result of an integrity check
#[derive(Debug, Clone, PartialEq)]
pub enum IntegrityCheckResult {
    /// The audit chain is valid
    Valid,
    /// The audit chain is corrupted
    Corrupted {
        /// Sequence number where corruption was detected
        sequence: u64,
        /// Reason for the corruption
        reason: String,
    },
}

/// Details about a corrupted segment
#[derive(Debug, Clone, PartialEq)]
pub struct CorruptionDetails {
    /// Sequence number of the corrupted entry
    pub sequence: u64,
    /// Type of corruption detected
    pub corruption_type: CorruptionType,
    /// ID of the corrupted entry
    pub entry_id: Uuid,
}

/// Type of corruption detected
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorruptionType {
    /// The entry's hash does not match its computed hash
    HashMismatch,
    /// The entry's previous_hash does not match the previous entry's hash
    ChainBreak,
}

/// Audit service trait defining the interface for audit operations
#[async_trait]
pub trait AuditServiceTrait: Send + Sync {
    /// Creates a new audit entry and appends it to the chain
    async fn create_entry(
        &self,
        action_type: AuditActionType,
        actor: AuditActor,
        resource: AuditResource,
        changes: Option<AuditChanges>,
    ) -> Result<AuditEntry>;
    
    /// Verifies the integrity of the entire audit chain
    async fn verify_integrity(&self) -> Result<bool>;
    
    /// Gets audit entries with pagination
    async fn get_entries(&self, limit: i64, offset: i64) -> Result<Vec<AuditEntry>>;
    
    /// Gets a Merkle proof for a specific entry
    async fn get_merkle_proof(&self, entry_index: usize) -> Result<MerkleProof>;
    
    /// Builds the Merkle tree from current audit entries
    async fn build_merkle_tree(&self) -> Result<()>;
}

/// Implementation of the audit service
pub struct AuditService {
    repository: Arc<AuditRepository>,
    merkle_tree: Arc<RwLock<Option<MerkleTree>>>,
}

impl AuditService {
    /// Creates a new audit service instance
    pub fn new(repository: Arc<AuditRepository>) -> Self {
        Self {
            repository,
            merkle_tree: Arc::new(RwLock::new(None)),
        }
    }
    
    /// Verifies the hash chain on startup
    /// This implements tamper detection by verifying the entire chain
    /// and alerting on any integrity failures
    pub async fn verify_on_startup(&self) -> Result<()> {
        info!("Verifying audit chain integrity on startup");
        
        match self.verify_integrity_with_details().await {
            Ok(IntegrityCheckResult::Valid) => {
                info!("✓ Audit chain integrity verified successfully");
                Ok(())
            }
            Ok(IntegrityCheckResult::Corrupted { sequence, reason }) => {
                error!(
                    "🚨 CRITICAL: Audit chain integrity violation detected at sequence {}: {}",
                    sequence, reason
                );
                error!("🚨 ALERT: Potential tampering detected in audit trail");
                error!("🚨 ACTION REQUIRED: Investigate audit log corruption immediately");
                Err(AuditError::IntegrityViolation { sequence })
            }
            Err(e) => {
                error!("Error during audit chain verification: {}", e);
                Err(e)
            }
        }
    }
    
    /// Identifies the corrupted segment in the audit chain
    /// Returns the sequence number of the first corrupted entry
    pub async fn identify_corrupted_segment(&self) -> Result<Option<CorruptionDetails>> {
        let entries = self.repository.get_audit_entries(i64::MAX, 0).await?;
        
        if entries.is_empty() {
            return Ok(None);
        }
        
        // Check each entry's hash
        for entry in &entries {
            if !entry.verify_hash() {
                warn!(
                    "Corrupted entry found at sequence {}: hash mismatch",
                    entry.sequence
                );
                return Ok(Some(CorruptionDetails {
                    sequence: entry.sequence,
                    corruption_type: CorruptionType::HashMismatch,
                    entry_id: entry.id,
                }));
            }
        }
        
        // Check chain linkage
        for i in 1..entries.len() {
            if entries[i].previous_hash != entries[i - 1].entry_hash {
                warn!(
                    "Chain break detected at sequence {}: previous_hash does not match",
                    entries[i].sequence
                );
                return Ok(Some(CorruptionDetails {
                    sequence: entries[i].sequence,
                    corruption_type: CorruptionType::ChainBreak,
                    entry_id: entries[i].id,
                }));
            }
        }
        
        Ok(None)
    }
    
    /// Verifies integrity with detailed results
    async fn verify_integrity_with_details(&self) -> Result<IntegrityCheckResult> {
        let entries = self.repository.get_audit_entries(i64::MAX, 0).await?;
        
        if entries.is_empty() {
            return Ok(IntegrityCheckResult::Valid);
        }
        
        // Check each entry's hash
        for entry in &entries {
            if !entry.verify_hash() {
                return Ok(IntegrityCheckResult::Corrupted {
                    sequence: entry.sequence,
                    reason: format!(
                        "Hash mismatch for entry {}: computed hash does not match stored hash",
                        entry.id
                    ),
                });
            }
        }
        
        // Check chain linkage
        for i in 1..entries.len() {
            if entries[i].previous_hash != entries[i - 1].entry_hash {
                return Ok(IntegrityCheckResult::Corrupted {
                    sequence: entries[i].sequence,
                    reason: format!(
                        "Chain break at entry {}: previous_hash does not match previous entry's hash",
                        entries[i].id
                    ),
                });
            }
        }
        
        Ok(IntegrityCheckResult::Valid)
    }
}

#[async_trait]
impl AuditServiceTrait for AuditService {
    async fn create_entry(
        &self,
        action_type: AuditActionType,
        actor: AuditActor,
        resource: AuditResource,
        changes: Option<AuditChanges>,
    ) -> Result<AuditEntry> {
        // Get the last entry to determine the previous hash
        let last_entry = self.repository.get_last_entry().await?;
        let previous_hash = last_entry
            .map(|e| e.entry_hash)
            .unwrap_or_else(|| "genesis".to_string());
        
        // Create the new entry
        let mut entry = AuditEntry {
            id: Uuid::new_v4(),
            sequence: 0, // Will be set by database
            timestamp: Utc::now(),
            action_type,
            actor,
            resource,
            changes,
            previous_hash,
            entry_hash: String::new(), // Will be computed
        };
        
        // Compute the hash
        entry.entry_hash = entry.compute_hash();
        
        // Append to database
        let saved_entry = self.repository.append_audit_entry(&entry).await?;
        
        Ok(saved_entry)
    }
    
    async fn verify_integrity(&self) -> Result<bool> {
        match self.repository.verify_chain_integrity().await {
            Ok(valid) => Ok(valid),
            Err(database::error::DatabaseError::AuditChainIntegrityViolation { sequence }) => {
                Err(AuditError::IntegrityViolation { sequence })
            }
            Err(e) => Err(AuditError::DatabaseError(e)),
        }
    }
    
    async fn get_entries(&self, limit: i64, offset: i64) -> Result<Vec<AuditEntry>> {
        let entries = self.repository.get_audit_entries(limit, offset).await?;
        Ok(entries)
    }
    
    async fn get_merkle_proof(&self, entry_index: usize) -> Result<MerkleProof> {
        let tree_guard = self.merkle_tree.read().await;
        
        let tree = tree_guard
            .as_ref()
            .ok_or(AuditError::MerkleTreeNotBuilt)?;
        
        let proof = tree
            .generate_proof(entry_index)
            .ok_or(AuditError::InvalidLeafIndex { index: entry_index })?;
        
        Ok(proof)
    }
    
    async fn build_merkle_tree(&self) -> Result<()> {
        info!("Building Merkle tree from audit entries");
        
        // Get all audit entries
        let entries = self.repository.get_audit_entries(i64::MAX, 0).await?;
        
        if entries.is_empty() {
            warn!("No audit entries found, skipping Merkle tree build");
            return Ok(());
        }
        
        // Extract entry hashes
        let hashes: Vec<String> = entries.iter().map(|e| e.entry_hash.clone()).collect();
        
        // Build the tree
        let tree = MerkleTree::build(hashes);
        
        // Store the tree
        let mut tree_guard = self.merkle_tree.write().await;
        *tree_guard = Some(tree);
        
        info!("Merkle tree built successfully with {} leaves", entries.len());
        
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::audit::ActorType;
    
    // Helper function to create a test actor
    fn create_test_actor() -> AuditActor {
        AuditActor {
            actor_type: ActorType::System,
            actor_id: "test-system".to_string(),
            ip_address: Some("127.0.0.1".to_string()),
        }
    }
    
    // Helper function to create a test resource
    fn create_test_resource() -> AuditResource {
        AuditResource {
            resource_type: "Transaction".to_string(),
            resource_id: Uuid::new_v4().to_string(),
        }
    }
    
    #[tokio::test]
    #[ignore] // Requires running PostgreSQL instance
    async fn test_create_entry() {
        // This test requires a running database
        // It would create an audit service with a real repository
        // and test creating entries
    }
    
    #[tokio::test]
    #[ignore]
    async fn test_verify_integrity() {
        // This test requires a running database
    }
    
    #[tokio::test]
    #[ignore]
    async fn test_build_merkle_tree() {
        // This test requires a running database
    }
}
