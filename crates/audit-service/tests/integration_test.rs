//! Integration tests for audit trail verification
//!
//! These tests verify:
//! - Hash chain integrity after multiple entries
//! - Merkle proof generation and verification
//! - Tamper detection
//!
//! Requirements: 5.2, 5.3, 5.4

use audit_service::{AuditService, AuditServiceTrait};
use database::pool::{create_pool, PoolConfig};
use database::repositories::audit::AuditRepository;
use domain::audit::{ActorType, AuditActionType, AuditActor, AuditChanges, AuditResource};
use std::sync::Arc;
use uuid::Uuid;

/// Helper function to create a test actor
fn create_test_actor(actor_id: &str) -> AuditActor {
    AuditActor {
        actor_type: ActorType::System,
        actor_id: actor_id.to_string(),
        ip_address: Some("127.0.0.1".to_string()),
    }
}

/// Helper function to create a test resource
fn create_test_resource(resource_type: &str, resource_id: &str) -> AuditResource {
    AuditResource {
        resource_type: resource_type.to_string(),
        resource_id: resource_id.to_string(),
    }
}

/// Helper function to setup test environment
async fn setup_test_environment() -> (AuditService, AuditRepository, sqlx::PgPool) {
    // Create database pool
    let db_config = PoolConfig::default();
    let pool = create_pool(db_config)
        .await
        .expect("Failed to create database pool");

    // Create repository
    let repository = Arc::new(AuditRepository::new(pool.clone()));

    // Create audit service
    let audit_service = AuditService::new(repository.clone());

    // Create a second repository instance for test access
    let test_repository = AuditRepository::new(pool.clone());

    (audit_service, test_repository, pool)
}

/// Helper function to cleanup test data
async fn cleanup_test_data(pool: &sqlx::PgPool, entry_ids: &[Uuid]) {
    for entry_id in entry_ids {
        let _ = sqlx::query("DELETE FROM audit_log WHERE id = $1")
            .bind(entry_id)
            .execute(pool)
            .await;
    }
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_hash_chain_integrity_after_multiple_entries() {
    // Setup
    let (audit_service, repository, pool) = setup_test_environment().await;

    let mut entry_ids = Vec::new();

    // Create multiple audit entries
    let num_entries = 10;
    for i in 0..num_entries {
        let actor = create_test_actor(&format!("test-actor-{}", i));
        let resource = create_test_resource("Transaction", &Uuid::new_v4().to_string());

        let entry = audit_service
            .create_entry(
                AuditActionType::TransactionCreated,
                actor,
                resource,
                None,
            )
            .await
            .expect("Failed to create audit entry");

        entry_ids.push(entry.id);
    }

    // Verify hash chain integrity
    let integrity_result = audit_service
        .verify_integrity()
        .await
        .expect("Failed to verify integrity");

    assert!(
        integrity_result,
        "Hash chain should be valid after creating entries"
    );

    // Retrieve all entries and manually verify the chain
    let entries = repository
        .get_audit_entries(100, 0)
        .await
        .expect("Failed to retrieve entries");

    // Filter to only our test entries
    let test_entries: Vec<_> = entries
        .iter()
        .filter(|e| entry_ids.contains(&e.id))
        .collect();

    assert_eq!(
        test_entries.len(),
        num_entries,
        "Should retrieve all created entries"
    );

    // Verify each entry's hash
    for entry in &test_entries {
        assert!(
            entry.verify_hash(),
            "Entry {} should have valid hash",
            entry.id
        );
    }

    // Verify chain linkage
    for i in 1..test_entries.len() {
        assert_eq!(
            test_entries[i].previous_hash,
            test_entries[i - 1].entry_hash,
            "Entry {} should link to previous entry",
            test_entries[i].id
        );
    }

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_merkle_proof_generation_and_verification() {
    // Setup
    let (audit_service, repository, pool) = setup_test_environment().await;

    let mut entry_ids = Vec::new();

    // Create multiple audit entries to build a Merkle tree
    let num_entries = 16; // Power of 2 for clean tree structure
    for i in 0..num_entries {
        let actor = create_test_actor(&format!("merkle-test-actor-{}", i));
        let resource = create_test_resource("Account", &Uuid::new_v4().to_string());

        let entry = audit_service
            .create_entry(
                AuditActionType::AccountCreated,
                actor,
                resource,
                None,
            )
            .await
            .expect("Failed to create audit entry");

        entry_ids.push(entry.id);
    }

    // Build Merkle tree
    audit_service
        .build_merkle_tree()
        .await
        .expect("Failed to build Merkle tree");

    // Get all entries to find their indices
    let all_entries = repository
        .get_audit_entries(1000, 0)
        .await
        .expect("Failed to retrieve entries");

    // Find indices of our test entries
    let test_entry_indices: Vec<usize> = entry_ids
        .iter()
        .filter_map(|id| all_entries.iter().position(|e| &e.id == id))
        .collect();

    // Generate and verify Merkle proofs for each entry
    for (i, &entry_index) in test_entry_indices.iter().enumerate() {
        let proof = audit_service
            .get_merkle_proof(entry_index)
            .await
            .expect(&format!("Failed to get Merkle proof for entry {}", i));

        // Verify the proof
        assert!(
            proof.verify(),
            "Merkle proof for entry {} should be valid",
            i
        );

        // Verify the leaf hash matches the entry hash
        assert_eq!(
            proof.leaf_hash,
            all_entries[entry_index].entry_hash,
            "Proof leaf hash should match entry hash"
        );
    }

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_tamper_detection() {
    // Setup
    let (audit_service, repository, pool) = setup_test_environment().await;

    let mut entry_ids = Vec::new();

    // Create a chain of audit entries
    let num_entries = 5;
    for i in 0..num_entries {
        let actor = create_test_actor(&format!("tamper-test-actor-{}", i));
        let resource = create_test_resource("Transaction", &Uuid::new_v4().to_string());

        let entry = audit_service
            .create_entry(
                AuditActionType::TransactionCreated,
                actor,
                resource,
                None,
            )
            .await
            .expect("Failed to create audit entry");

        entry_ids.push(entry.id);
    }

    // Verify integrity before tampering
    let integrity_before = audit_service
        .verify_integrity()
        .await
        .expect("Failed to verify integrity");
    assert!(
        integrity_before,
        "Chain should be valid before tampering"
    );

    // Simulate tampering by modifying an entry's hash in the database
    let tampered_entry_id = entry_ids[2]; // Tamper with the middle entry
    let _ = sqlx::query(
        "UPDATE audit_log SET entry_hash = 'tampered_hash_12345' WHERE id = $1"
    )
    .bind(tampered_entry_id)
    .execute(&pool)
    .await
    .expect("Failed to tamper with entry");

    // Verify integrity after tampering - should detect the tampering
    let integrity_after = audit_service
        .verify_integrity()
        .await
        .expect("Failed to verify integrity");
    assert!(
        !integrity_after,
        "Chain should be invalid after tampering"
    );

    // Identify the corrupted segment
    let corruption_details = audit_service
        .identify_corrupted_segment()
        .await
        .expect("Failed to identify corrupted segment");

    assert!(
        corruption_details.is_some(),
        "Should identify corrupted segment"
    );

    let details = corruption_details.unwrap();
    assert_eq!(
        details.entry_id, tampered_entry_id,
        "Should identify the tampered entry"
    );

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_audit_chain_with_changes() {
    // Setup
    let (audit_service, repository, pool) = setup_test_environment().await;

    let mut entry_ids = Vec::new();

    // Create audit entries with before/after changes
    let account_id = Uuid::new_v4();

    // Entry 1: Account created
    let actor = create_test_actor("test-system");
    let resource = create_test_resource("Account", &account_id.to_string());
    let changes = AuditChanges {
        before: None,
        after: Some(serde_json::json!({
            "id": account_id.to_string(),
            "balance": "0.00",
            "status": "Active"
        })),
    };

    let entry1 = audit_service
        .create_entry(
            AuditActionType::AccountCreated,
            actor.clone(),
            resource.clone(),
            Some(changes),
        )
        .await
        .expect("Failed to create entry 1");
    entry_ids.push(entry1.id);

    // Entry 2: Balance updated
    let changes = AuditChanges {
        before: Some(serde_json::json!({
            "balance": "0.00"
        })),
        after: Some(serde_json::json!({
            "balance": "1000.00"
        })),
    };

    let entry2 = audit_service
        .create_entry(
            AuditActionType::BalanceUpdated,
            actor.clone(),
            resource.clone(),
            Some(changes),
        )
        .await
        .expect("Failed to create entry 2");
    entry_ids.push(entry2.id);

    // Entry 3: Balance updated again
    let changes = AuditChanges {
        before: Some(serde_json::json!({
            "balance": "1000.00"
        })),
        after: Some(serde_json::json!({
            "balance": "750.00"
        })),
    };

    let entry3 = audit_service
        .create_entry(
            AuditActionType::BalanceUpdated,
            actor,
            resource,
            Some(changes),
        )
        .await
        .expect("Failed to create entry 3");
    entry_ids.push(entry3.id);

    // Verify the chain is valid
    let integrity = audit_service
        .verify_integrity()
        .await
        .expect("Failed to verify integrity");
    assert!(integrity, "Chain with changes should be valid");

    // Retrieve entries and verify they contain the changes
    let entries = repository
        .get_audit_entries(100, 0)
        .await
        .expect("Failed to retrieve entries");

    let test_entries: Vec<_> = entries
        .iter()
        .filter(|e| entry_ids.contains(&e.id))
        .collect();

    assert_eq!(test_entries.len(), 3, "Should have 3 entries");

    // Verify first entry has no before state
    assert!(
        test_entries[0].changes.is_some(),
        "First entry should have changes"
    );
    let changes1 = test_entries[0].changes.as_ref().unwrap();
    assert!(
        changes1.before.is_none(),
        "First entry should have no before state"
    );
    assert!(
        changes1.after.is_some(),
        "First entry should have after state"
    );

    // Verify subsequent entries have both before and after states
    for i in 1..test_entries.len() {
        assert!(
            test_entries[i].changes.is_some(),
            "Entry {} should have changes",
            i
        );
        let changes = test_entries[i].changes.as_ref().unwrap();
        assert!(
            changes.before.is_some(),
            "Entry {} should have before state",
            i
        );
        assert!(
            changes.after.is_some(),
            "Entry {} should have after state",
            i
        );
    }

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_verify_on_startup() {
    // Setup
    let (audit_service, _repository, pool) = setup_test_environment().await;

    let mut entry_ids = Vec::new();

    // Create a valid chain
    for i in 0..5 {
        let actor = create_test_actor(&format!("startup-test-{}", i));
        let resource = create_test_resource("Transaction", &Uuid::new_v4().to_string());

        let entry = audit_service
            .create_entry(
                AuditActionType::TransactionCreated,
                actor,
                resource,
                None,
            )
            .await
            .expect("Failed to create audit entry");

        entry_ids.push(entry.id);
    }

    // Verify on startup should succeed
    let result = audit_service.verify_on_startup().await;
    assert!(
        result.is_ok(),
        "Verify on startup should succeed for valid chain"
    );

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_verify_on_startup_with_corruption() {
    // Setup
    let (audit_service, _repository, pool) = setup_test_environment().await;

    let mut entry_ids = Vec::new();

    // Create a chain
    for i in 0..5 {
        let actor = create_test_actor(&format!("corruption-test-{}", i));
        let resource = create_test_resource("Transaction", &Uuid::new_v4().to_string());

        let entry = audit_service
            .create_entry(
                AuditActionType::TransactionCreated,
                actor,
                resource,
                None,
            )
            .await
            .expect("Failed to create audit entry");

        entry_ids.push(entry.id);
    }

    // Tamper with an entry
    let tampered_entry_id = entry_ids[2];
    let _ = sqlx::query(
        "UPDATE audit_log SET entry_hash = 'corrupted_hash' WHERE id = $1"
    )
    .bind(tampered_entry_id)
    .execute(&pool)
    .await
    .expect("Failed to tamper with entry");

    // Verify on startup should fail
    let result = audit_service.verify_on_startup().await;
    assert!(
        result.is_err(),
        "Verify on startup should fail for corrupted chain"
    );

    // Verify the error is an integrity violation
    match result {
        Err(audit_service::AuditError::IntegrityViolation { sequence }) => {
            assert!(sequence > 0, "Should report sequence number of corruption");
        }
        _ => panic!("Expected IntegrityViolation error"),
    }

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_empty_audit_log() {
    // Setup - fresh environment with no entries
    let (audit_service, _repository, _pool) = setup_test_environment().await;

    // Verify integrity of empty log should succeed
    let integrity = audit_service
        .verify_integrity()
        .await
        .expect("Failed to verify integrity");
    assert!(integrity, "Empty audit log should be valid");

    // Verify on startup should succeed
    let result = audit_service.verify_on_startup().await;
    assert!(
        result.is_ok(),
        "Verify on startup should succeed for empty log"
    );
}

#[tokio::test]
#[ignore] // Requires PostgreSQL
async fn test_concurrent_audit_entry_creation() {
    // Setup
    let (audit_service, _repository, pool) = setup_test_environment().await;
    let audit_service = Arc::new(audit_service);

    let mut handles = Vec::new();
    let num_concurrent = 10;

    // Create concurrent audit entries
    for i in 0..num_concurrent {
        let service = Arc::clone(&audit_service);

        let handle = tokio::spawn(async move {
            let actor = create_test_actor(&format!("concurrent-actor-{}", i));
            let resource = create_test_resource("Transaction", &Uuid::new_v4().to_string());

            service
                .create_entry(
                    AuditActionType::TransactionCreated,
                    actor,
                    resource,
                    None,
                )
                .await
        });

        handles.push(handle);
    }

    // Wait for all entries to be created
    let mut entry_ids = Vec::new();
    for handle in handles {
        let result = handle.await.expect("Task should complete");
        if let Ok(entry) = result {
            entry_ids.push(entry.id);
        }
    }

    assert_eq!(
        entry_ids.len(),
        num_concurrent,
        "All concurrent entries should be created"
    );

    // Verify the chain is still valid
    let integrity = audit_service
        .verify_integrity()
        .await
        .expect("Failed to verify integrity");
    assert!(
        integrity,
        "Chain should be valid after concurrent creation"
    );

    // Cleanup
    cleanup_test_data(&pool, &entry_ids).await;
}
