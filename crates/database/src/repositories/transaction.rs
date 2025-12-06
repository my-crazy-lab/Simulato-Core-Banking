use crate::error::{DatabaseError, Result};
use domain::transaction::{EntryType, JournalEntry, Transaction, TransactionMetadata, TransactionStatus};
use sqlx::PgPool;
use uuid::Uuid;

pub struct TransactionRepository {
    pool: PgPool,
}

impl TransactionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Create a new transaction with journal entries atomically
    pub async fn create_transaction(&self, transaction: &Transaction) -> Result<Transaction> {
        let mut tx = self.pool.begin().await?;

        let status_str = format!("{:?}", transaction.status);
        let tags: Vec<String> = transaction.metadata.tags.clone();

        // Insert transaction
        let _tx_row = sqlx::query!(
            r#"
            INSERT INTO transactions (
                id, idempotency_key, correlation_id, causation_id, status,
                reference, source_system, actor_id, tags, created_at, committed_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            RETURNING id, idempotency_key, correlation_id, causation_id, status,
                      reference, source_system, actor_id, tags, created_at, committed_at
            "#,
            transaction.id,
            transaction.idempotency_key,
            transaction.correlation_id,
            transaction.causation_id,
            status_str,
            transaction.metadata.reference,
            transaction.metadata.source_system,
            transaction.metadata.actor_id,
            &tags,
            transaction.created_at,
            transaction.committed_at
        )
        .fetch_one(&mut *tx)
        .await?;

        // Insert journal entries
        for entry in &transaction.entries {
            let entry_type_str = format!("{:?}", entry.entry_type);
            let currency_str = entry.currency.code();

            sqlx::query!(
                r#"
                INSERT INTO journal_entries (
                    id, transaction_id, account_id, entry_type, amount, currency, description, sequence, created_at
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW())
                "#,
                entry.id,
                transaction.id,
                entry.account_id,
                entry_type_str,
                entry.amount,
                currency_str,
                entry.description,
                entry.sequence as i32
            )
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;

        // Return the created transaction
        self.get_transaction_by_id(transaction.id).await
    }

    /// Get transaction by ID with all journal entries
    pub async fn get_transaction_by_id(&self, id: Uuid) -> Result<Transaction> {
        // Get transaction
        let tx_row = sqlx::query!(
            r#"
            SELECT id, idempotency_key, correlation_id, causation_id, status,
                   reference, source_system, actor_id, tags, created_at, committed_at
            FROM transactions
            WHERE id = $1
            "#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DatabaseError::TransactionNotFound { id })?;

        // Get journal entries
        let entry_rows = sqlx::query!(
            r#"
            SELECT id, transaction_id, account_id, entry_type, amount, currency, description, sequence, created_at
            FROM journal_entries
            WHERE transaction_id = $1
            ORDER BY sequence
            "#,
            id
        )
        .fetch_all(&self.pool)
        .await?;

        let entries: Vec<JournalEntry> = entry_rows
            .into_iter()
            .map(|row| {
                let entry_type = match row.entry_type.as_str() {
                    "Debit" => EntryType::Debit,
                    "Credit" => EntryType::Credit,
                    _ => EntryType::Debit, // Default fallback
                };

                let currency = domain::currency::Currency::new(&row.currency)
                    .unwrap_or(domain::currency::Currency::USD);

                JournalEntry {
                    id: row.id,
                    account_id: row.account_id,
                    entry_type,
                    amount: row.amount,
                    currency,
                    description: row.description,
                    sequence: row.sequence as u32,
                }
            })
            .collect();

        let status = match tx_row.status.as_str() {
            "Pending" => TransactionStatus::Pending,
            "Committed" => TransactionStatus::Committed,
            "Failed" => TransactionStatus::Failed,
            "Reversed" => TransactionStatus::Reversed,
            _ => TransactionStatus::Pending, // Default fallback
        };

        Ok(Transaction {
            id: tx_row.id,
            idempotency_key: tx_row.idempotency_key,
            correlation_id: tx_row.correlation_id,
            causation_id: tx_row.causation_id,
            entries,
            metadata: TransactionMetadata {
                reference: tx_row.reference,
                tags: tx_row.tags.unwrap_or_default(),
                source_system: tx_row.source_system,
                actor_id: tx_row.actor_id,
            },
            status,
            created_at: tx_row.created_at,
            committed_at: tx_row.committed_at,
        })
    }

    /// Get transaction by idempotency key
    pub async fn get_by_idempotency_key(&self, key: &str) -> Result<Option<Transaction>> {
        let tx_row = sqlx::query!(
            r#"
            SELECT id
            FROM transactions
            WHERE idempotency_key = $1
            "#,
            key
        )
        .fetch_optional(&self.pool)
        .await?;

        match tx_row {
            Some(row) => Ok(Some(self.get_transaction_by_id(row.id).await?)),
            None => Ok(None),
        }
    }

    /// Get journal entries for an account with pagination
    pub async fn get_journal_entries_by_account(
        &self,
        account_id: Uuid,
        start_date: Option<chrono::DateTime<chrono::Utc>>,
        end_date: Option<chrono::DateTime<chrono::Utc>>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<(JournalEntry, Uuid, chrono::DateTime<chrono::Utc>)>> {
        let rows = sqlx::query!(
            r#"
            SELECT je.id, je.transaction_id, je.account_id, je.entry_type, je.amount, 
                   je.currency, je.description, je.sequence, je.created_at,
                   t.id as tx_id, t.created_at as tx_created_at
            FROM journal_entries je
            JOIN transactions t ON je.transaction_id = t.id
            WHERE je.account_id = $1
              AND ($2::timestamptz IS NULL OR je.created_at >= $2)
              AND ($3::timestamptz IS NULL OR je.created_at <= $3)
            ORDER BY je.created_at ASC, je.sequence ASC
            LIMIT $4 OFFSET $5
            "#,
            account_id,
            start_date,
            end_date,
            limit,
            offset
        )
        .fetch_all(&self.pool)
        .await?;

        let entries = rows
            .into_iter()
            .map(|row| {
                let entry_type = match row.entry_type.as_str() {
                    "Debit" => EntryType::Debit,
                    "Credit" => EntryType::Credit,
                    _ => EntryType::Debit,
                };

                let currency = domain::currency::Currency::new(&row.currency)
                    .unwrap_or(domain::currency::Currency::USD);

                let entry = JournalEntry {
                    id: row.id,
                    account_id: row.account_id,
                    entry_type,
                    amount: row.amount,
                    currency,
                    description: row.description,
                    sequence: row.sequence as u32,
                };

                (entry, row.transaction_id, row.created_at)
            })
            .collect();

        Ok(entries)
    }

    /// Count journal entries for an account
    pub async fn count_journal_entries_by_account(
        &self,
        account_id: Uuid,
        start_date: Option<chrono::DateTime<chrono::Utc>>,
        end_date: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<i64> {
        let count = if let (Some(start), Some(end)) = (start_date, end_date) {
            sqlx::query!(
                r#"
                SELECT COUNT(*) as count
                FROM journal_entries
                WHERE account_id = $1 
                  AND created_at >= $2 
                  AND created_at <= $3
                "#,
                account_id,
                start,
                end
            )
            .fetch_one(&self.pool)
            .await?
            .count
            .unwrap_or(0)
        } else {
            sqlx::query!(
                r#"
                SELECT COUNT(*) as count
                FROM journal_entries
                WHERE account_id = $1
                "#,
                account_id
            )
            .fetch_one(&self.pool)
            .await?
            .count
            .unwrap_or(0)
        };

        Ok(count)
    }
}

#[cfg(test)]
mod tests {


    #[tokio::test]
    #[ignore] // Requires running PostgreSQL instance
    async fn test_create_transaction() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_transaction_by_id() {
        // This test requires a running database
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_by_idempotency_key() {
        // This test requires a running database
    }
}
