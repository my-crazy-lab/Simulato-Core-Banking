use crate::error::{DatabaseError, Result};
use domain::audit::{ActorType, AuditActionType, AuditActor, AuditChanges, AuditEntry, AuditResource};
use serde_json;
use sqlx::PgPool;
use uuid::Uuid;

pub struct AuditRepository {
    pool: PgPool,
}

impl AuditRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Append a new audit entry with hash chain
    pub async fn append_audit_entry(&self, entry: &AuditEntry) -> Result<AuditEntry> {
        let action_type_str = format!("{:?}", entry.action_type);
        let actor_type_str = format!("{:?}", entry.actor.actor_type);
        let resource_type_str = entry.resource.resource_type.clone();
        
        let changes_json = entry.changes.as_ref().map(|c| {
            serde_json::json!({
                "before": c.before,
                "after": c.after
            })
        });

        let row = sqlx::query!(
            r#"
            INSERT INTO audit_log (
                id, timestamp, action_type, actor_type, actor_id, ip_address,
                resource_type, resource_id, changes, correlation_id, previous_hash, entry_hash
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            RETURNING id, sequence, timestamp, action_type, actor_type, actor_id, ip_address,
                      resource_type, resource_id, changes, correlation_id::uuid as correlation_id, previous_hash, entry_hash
            "#,
            entry.id,
            entry.timestamp,
            action_type_str,
            actor_type_str,
            entry.actor.actor_id,
            entry.actor.ip_address.as_ref().and_then(|ip| ip.parse::<sqlx::types::ipnetwork::IpNetwork>().ok()),
            resource_type_str,
            entry.resource.resource_id,
            changes_json,
            Uuid::new_v4(), // correlation_id - generate a new one for now
            entry.previous_hash,
            entry.entry_hash
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(self.row_to_audit_entry(
            row.id,
            row.sequence as u64,
            row.timestamp,
            row.action_type,
            row.actor_type,
            row.actor_id,
            row.ip_address.map(|ip| ip.to_string()),
            row.resource_type,
            row.resource_id,
            row.changes,
            row.correlation_id,
            row.previous_hash,
            row.entry_hash,
        ))
    }

    /// Get audit entries with pagination
    pub async fn get_audit_entries(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AuditEntry>> {
        let rows = sqlx::query!(
            r#"
            SELECT id, sequence, timestamp, action_type, actor_type, actor_id, ip_address,
                   resource_type, resource_id, changes, correlation_id::uuid as correlation_id, previous_hash, entry_hash
            FROM audit_log
            ORDER BY sequence
            LIMIT $1 OFFSET $2
            "#,
            limit,
            offset
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| {
                self.row_to_audit_entry(
                    row.id,
                    row.sequence as u64,
                    row.timestamp,
                    row.action_type,
                    row.actor_type,
                    row.actor_id,
                    row.ip_address.map(|ip| ip.to_string()),
                    row.resource_type,
                    row.resource_id,
                    row.changes,
                    row.correlation_id,
                    row.previous_hash,
                    row.entry_hash,
                )
            })
            .collect())
    }

    /// Verify the integrity of the audit chain
    pub async fn verify_chain_integrity(&self) -> Result<bool> {
        let entries = self.get_audit_entries(i64::MAX, 0).await?;

        if entries.is_empty() {
            return Ok(true);
        }

        // Verify each entry's hash
        for entry in &entries {
            if !entry.verify_hash() {
                return Err(DatabaseError::AuditChainIntegrityViolation {
                    sequence: entry.sequence,
                });
            }
        }

        // Verify chain linkage
        for i in 1..entries.len() {
            if entries[i].previous_hash != entries[i - 1].entry_hash {
                return Err(DatabaseError::AuditChainIntegrityViolation {
                    sequence: entries[i].sequence,
                });
            }
        }

        Ok(true)
    }

    /// Get the last audit entry (for computing next previous_hash)
    pub async fn get_last_entry(&self) -> Result<Option<AuditEntry>> {
        let row = sqlx::query!(
            r#"
            SELECT id, sequence, timestamp, action_type, actor_type, actor_id, ip_address,
                   resource_type, resource_id, changes, correlation_id::uuid as correlation_id, previous_hash, entry_hash
            FROM audit_log
            ORDER BY sequence DESC
            LIMIT 1
            "#
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|row| {
            self.row_to_audit_entry(
                row.id,
                row.sequence as u64,
                row.timestamp,
                row.action_type,
                row.actor_type,
                row.actor_id,
                row.ip_address.map(|ip| ip.to_string()),
                row.resource_type,
                row.resource_id,
                row.changes,
                row.correlation_id,
                row.previous_hash,
                row.entry_hash,
            )
        }))
    }

    fn row_to_audit_entry(
        &self,
        id: Uuid,
        sequence: u64,
        timestamp: chrono::DateTime<chrono::Utc>,
        action_type: String,
        actor_type: String,
        actor_id: String,
        ip_address: Option<String>,
        resource_type: String,
        resource_id: String,
        changes: Option<serde_json::Value>,
        _correlation_id: Uuid,
        previous_hash: String,
        entry_hash: String,
    ) -> AuditEntry {
        let action_type = match action_type.as_str() {
            "TransactionCreated" => AuditActionType::TransactionCreated,
            "TransactionReversed" => AuditActionType::TransactionReversed,
            "AccountCreated" => AuditActionType::AccountCreated,
            "AccountUpdated" => AuditActionType::AccountUpdated,
            "BalanceUpdated" => AuditActionType::BalanceUpdated,
            "LockAcquired" => AuditActionType::LockAcquired,
            "LockReleased" => AuditActionType::LockReleased,
            _ => AuditActionType::AccountCreated, // Default fallback
        };

        let actor_type = match actor_type.as_str() {
            "User" => ActorType::User,
            "System" => ActorType::System,
            "Service" => ActorType::Service,
            "Admin" => ActorType::Admin,
            _ => ActorType::System, // Default fallback
        };

        let changes = changes.map(|json| AuditChanges {
            before: json.get("before").cloned(),
            after: json.get("after").cloned(),
        });

        AuditEntry {
            id,
            sequence,
            timestamp,
            action_type,
            actor: AuditActor {
                actor_type,
                actor_id,
                ip_address,
            },
            resource: AuditResource {
                resource_type,
                resource_id,
            },
            changes,
            previous_hash,
            entry_hash,
        }
    }
}

#[cfg(test)]
mod tests {


    #[tokio::test]
    #[ignore] // Requires running PostgreSQL instance
    async fn test_append_audit_entry() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_audit_entries() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_verify_chain_integrity() {
        // This test requires a running database
    }
}
