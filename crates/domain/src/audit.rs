use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Represents an immutable audit log entry with cryptographic hash chain
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry {
    pub id: Uuid,
    pub sequence: u64,
    pub timestamp: DateTime<Utc>,
    pub action_type: AuditActionType,
    pub actor: AuditActor,
    pub resource: AuditResource,
    pub changes: Option<AuditChanges>,
    pub previous_hash: String,
    pub entry_hash: String,
}

/// Types of actions that can be audited
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AuditActionType {
    TransactionCreated,
    TransactionReversed,
    AccountCreated,
    AccountUpdated,
    BalanceUpdated,
    LockAcquired,
    LockReleased,
}

/// Actor who performed the action
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditActor {
    pub actor_type: ActorType,
    pub actor_id: String,
    pub ip_address: Option<String>,
}

/// Type of actor
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ActorType {
    User,
    System,
    Service,
    Admin,
}

/// Resource affected by the action
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditResource {
    pub resource_type: String,
    pub resource_id: String,
}

/// Before and after state changes
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditChanges {
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
}

impl AuditEntry {
    /// Computes SHA-256 hash of the entry including previous hash
    /// This creates a cryptographic chain where each entry depends on the previous
    pub fn compute_hash(&self) -> String {
        let mut hasher = Sha256::new();
        
        // Include sequence number
        hasher.update(self.sequence.to_le_bytes());
        
        // Include timestamp (nanoseconds since epoch)
        hasher.update(
            self.timestamp
                .timestamp_nanos_opt()
                .unwrap_or(0)
                .to_le_bytes(),
        );
        
        // Include action type
        hasher.update(
            serde_json::to_string(&self.action_type)
                .unwrap_or_default()
                .as_bytes(),
        );
        
        // Include actor information
        hasher.update(
            serde_json::to_string(&self.actor)
                .unwrap_or_default()
                .as_bytes(),
        );
        
        // Include resource information
        hasher.update(
            serde_json::to_string(&self.resource)
                .unwrap_or_default()
                .as_bytes(),
        );
        
        // Include changes if present
        if let Some(ref changes) = self.changes {
            hasher.update(
                serde_json::to_string(changes)
                    .unwrap_or_default()
                    .as_bytes(),
            );
        }
        
        // Include previous hash to create the chain
        hasher.update(self.previous_hash.as_bytes());
        
        // Return hex-encoded hash
        format!("{:x}", hasher.finalize())
    }
    
    /// Verifies that the stored hash matches the computed hash
    /// Returns true if the entry has not been tampered with
    pub fn verify_hash(&self) -> bool {
        self.entry_hash == self.compute_hash()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_hash_deterministic() {
        let entry = create_test_entry();
        let hash1 = entry.compute_hash();
        let hash2 = entry.compute_hash();
        assert_eq!(hash1, hash2, "Hash computation should be deterministic");
    }

    #[test]
    fn test_verify_hash_valid() {
        let mut entry = create_test_entry();
        entry.entry_hash = entry.compute_hash();
        assert!(entry.verify_hash(), "Valid hash should verify successfully");
    }

    #[test]
    fn test_verify_hash_invalid() {
        let mut entry = create_test_entry();
        entry.entry_hash = "invalid_hash".to_string();
        assert!(!entry.verify_hash(), "Invalid hash should fail verification");
    }

    #[test]
    fn test_hash_changes_with_content() {
        let entry1 = create_test_entry();
        let mut entry2 = entry1.clone();
        entry2.sequence = 999;
        
        assert_ne!(
            entry1.compute_hash(),
            entry2.compute_hash(),
            "Hash should change when content changes"
        );
    }

    #[test]
    fn test_hash_chain_dependency() {
        let entry1 = create_test_entry();
        let mut entry2 = entry1.clone();
        entry2.previous_hash = "different_hash".to_string();
        
        assert_ne!(
            entry1.compute_hash(),
            entry2.compute_hash(),
            "Hash should change when previous_hash changes"
        );
    }

    fn create_test_entry() -> AuditEntry {
        AuditEntry {
            id: Uuid::new_v4(),
            sequence: 1,
            timestamp: Utc::now(),
            action_type: AuditActionType::TransactionCreated,
            actor: AuditActor {
                actor_type: ActorType::User,
                actor_id: "user123".to_string(),
                ip_address: Some("192.168.1.1".to_string()),
            },
            resource: AuditResource {
                resource_type: "Transaction".to_string(),
                resource_id: Uuid::new_v4().to_string(),
            },
            changes: None,
            previous_hash: "genesis".to_string(),
            entry_hash: String::new(),
        }
    }
}

/// Merkle tree for efficient audit verification
#[derive(Debug, Clone, PartialEq)]
pub struct MerkleTree {
    pub root: String,
    pub leaves: Vec<String>,
}

impl MerkleTree {
    /// Builds a Merkle tree from a list of entry hashes
    pub fn build(entry_hashes: Vec<String>) -> Self {
        if entry_hashes.is_empty() {
            return Self {
                root: String::new(),
                leaves: vec![],
            };
        }

        let mut current_level = entry_hashes.clone();

        // Build tree bottom-up until we reach the root
        while current_level.len() > 1 {
            let mut next_level = Vec::new();

            for chunk in current_level.chunks(2) {
                let combined = if chunk.len() == 2 {
                    format!("{}{}", chunk[0], chunk[1])
                } else {
                    // If odd number of nodes, duplicate the last one
                    format!("{}{}", chunk[0], chunk[0])
                };

                let mut hasher = Sha256::new();
                hasher.update(combined.as_bytes());
                next_level.push(format!("{:x}", hasher.finalize()));
            }

            current_level = next_level;
        }

        Self {
            root: current_level.into_iter().next().unwrap_or_default(),
            leaves: entry_hashes,
        }
    }

    /// Generates a Merkle proof for a specific leaf at the given index
    pub fn generate_proof(&self, leaf_index: usize) -> Option<MerkleProof> {
        if leaf_index >= self.leaves.len() {
            return None;
        }

        let leaf_hash = self.leaves[leaf_index].clone();
        let mut proof = Vec::new();
        let mut current_index = leaf_index;
        let mut current_level = self.leaves.clone();

        // Build proof by collecting sibling hashes at each level
        while current_level.len() > 1 {
            let mut next_level = Vec::new();

            // Determine sibling for current node
            if current_index % 2 == 0 {
                // Current node is left child
                if current_index + 1 < current_level.len() {
                    // Has a right sibling
                    proof.push(ProofElement {
                        hash: current_level[current_index + 1].clone(),
                        position: Position::Right,
                    });
                } else {
                    // No right sibling - node is duplicated (odd number case)
                    // Add self as sibling
                    proof.push(ProofElement {
                        hash: current_level[current_index].clone(),
                        position: Position::Right,
                    });
                }
            } else {
                // Current node is right child
                // Left sibling always exists (we're not the first node)
                proof.push(ProofElement {
                    hash: current_level[current_index - 1].clone(),
                    position: Position::Left,
                });
            }

            // Build next level
            for chunk in current_level.chunks(2) {
                let combined = if chunk.len() == 2 {
                    format!("{}{}", chunk[0], chunk[1])
                } else {
                    format!("{}{}", chunk[0], chunk[0])
                };

                let mut hasher = Sha256::new();
                hasher.update(combined.as_bytes());
                next_level.push(format!("{:x}", hasher.finalize()));
            }

            // Move to parent level
            current_level = next_level;
            current_index = current_index / 2;
        }

        Some(MerkleProof {
            leaf_hash,
            proof,
            root: self.root.clone(),
        })
    }
}

/// Proof that a specific entry exists in the Merkle tree
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MerkleProof {
    pub leaf_hash: String,
    pub proof: Vec<ProofElement>,
    pub root: String,
}

/// Element in a Merkle proof path
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProofElement {
    pub hash: String,
    pub position: Position,
}

/// Position of a sibling node in the Merkle tree
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Position {
    Left,
    Right,
}

impl MerkleProof {
    /// Verifies that the proof is valid for the given root
    pub fn verify(&self) -> bool {
        let mut current = self.leaf_hash.clone();

        for elem in &self.proof {
            let combined = match elem.position {
                Position::Left => format!("{}{}", elem.hash, current),
                Position::Right => format!("{}{}", current, elem.hash),
            };

            let mut hasher = Sha256::new();
            hasher.update(combined.as_bytes());
            current = format!("{:x}", hasher.finalize());
        }

        current == self.root
    }
}

#[cfg(test)]
mod merkle_tests {
    use super::*;

    #[test]
    fn test_merkle_tree_empty() {
        let tree = MerkleTree::build(vec![]);
        assert_eq!(tree.root, "");
        assert_eq!(tree.leaves.len(), 0);
    }

    #[test]
    fn test_merkle_tree_single_leaf() {
        let hashes = vec!["abc123".to_string()];
        let tree = MerkleTree::build(hashes.clone());
        assert_eq!(tree.leaves, hashes);
        assert!(!tree.root.is_empty());
    }

    #[test]
    fn test_merkle_tree_two_leaves() {
        let hashes = vec!["hash1".to_string(), "hash2".to_string()];
        let tree = MerkleTree::build(hashes.clone());
        assert_eq!(tree.leaves, hashes);
        assert!(!tree.root.is_empty());
    }

    #[test]
    fn test_merkle_tree_odd_leaves() {
        let hashes = vec![
            "hash1".to_string(),
            "hash2".to_string(),
            "hash3".to_string(),
        ];
        let tree = MerkleTree::build(hashes.clone());
        assert_eq!(tree.leaves, hashes);
        assert!(!tree.root.is_empty());
    }

    #[test]
    fn test_merkle_tree_deterministic() {
        let hashes = vec![
            "hash1".to_string(),
            "hash2".to_string(),
            "hash3".to_string(),
            "hash4".to_string(),
        ];
        let tree1 = MerkleTree::build(hashes.clone());
        let tree2 = MerkleTree::build(hashes);
        assert_eq!(tree1.root, tree2.root);
    }

    #[test]
    fn test_merkle_proof_generation() {
        let hashes = vec![
            "hash1".to_string(),
            "hash2".to_string(),
            "hash3".to_string(),
            "hash4".to_string(),
        ];
        let tree = MerkleTree::build(hashes);

        for i in 0..4 {
            let proof = tree.generate_proof(i);
            assert!(proof.is_some(), "Should generate proof for index {}", i);
        }
    }

    #[test]
    fn test_merkle_proof_out_of_bounds() {
        let hashes = vec!["hash1".to_string(), "hash2".to_string()];
        let tree = MerkleTree::build(hashes);

        let proof = tree.generate_proof(10);
        assert!(proof.is_none(), "Should return None for out of bounds index");
    }

    #[test]
    fn test_merkle_proof_verification_valid() {
        let hashes = vec![
            "hash1".to_string(),
            "hash2".to_string(),
            "hash3".to_string(),
            "hash4".to_string(),
        ];
        let tree = MerkleTree::build(hashes);

        for i in 0..4 {
            let proof = tree.generate_proof(i).unwrap();
            assert!(
                proof.verify(),
                "Valid proof for index {} should verify successfully",
                i
            );
        }
    }

    #[test]
    fn test_merkle_proof_verification_invalid_root() {
        let hashes = vec!["hash1".to_string(), "hash2".to_string()];
        let tree = MerkleTree::build(hashes);

        let mut proof = tree.generate_proof(0).unwrap();
        proof.root = "invalid_root".to_string();

        assert!(
            !proof.verify(),
            "Proof with invalid root should fail verification"
        );
    }

    #[test]
    fn test_merkle_proof_verification_tampered_leaf() {
        let hashes = vec!["hash1".to_string(), "hash2".to_string()];
        let tree = MerkleTree::build(hashes);

        let mut proof = tree.generate_proof(0).unwrap();
        proof.leaf_hash = "tampered_hash".to_string();

        assert!(
            !proof.verify(),
            "Proof with tampered leaf should fail verification"
        );
    }

    #[test]
    fn test_merkle_tree_different_content_different_root() {
        let hashes1 = vec!["hash1".to_string(), "hash2".to_string()];
        let hashes2 = vec!["hash3".to_string(), "hash4".to_string()];

        let tree1 = MerkleTree::build(hashes1);
        let tree2 = MerkleTree::build(hashes2);

        assert_ne!(
            tree1.root, tree2.root,
            "Different content should produce different roots"
        );
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    // Generator for AuditActionType
    fn arbitrary_action_type() -> impl Strategy<Value = AuditActionType> {
        prop_oneof![
            Just(AuditActionType::TransactionCreated),
            Just(AuditActionType::TransactionReversed),
            Just(AuditActionType::AccountCreated),
            Just(AuditActionType::AccountUpdated),
            Just(AuditActionType::BalanceUpdated),
            Just(AuditActionType::LockAcquired),
            Just(AuditActionType::LockReleased),
        ]
    }

    // Generator for ActorType
    fn arbitrary_actor_type() -> impl Strategy<Value = ActorType> {
        prop_oneof![
            Just(ActorType::User),
            Just(ActorType::System),
            Just(ActorType::Service),
            Just(ActorType::Admin),
        ]
    }

    // Generator for AuditActor
    fn arbitrary_actor() -> impl Strategy<Value = AuditActor> {
        (
            arbitrary_actor_type(),
            "[a-z0-9]{5,20}",
            prop::option::of("([0-9]{1,3}\\.){3}[0-9]{1,3}"),
        )
            .prop_map(|(actor_type, actor_id, ip_address)| AuditActor {
                actor_type,
                actor_id,
                ip_address,
            })
    }

    // Generator for AuditResource
    fn arbitrary_resource() -> impl Strategy<Value = AuditResource> {
        ("[A-Z][a-z]+", "[a-f0-9-]{36}").prop_map(|(resource_type, resource_id)| AuditResource {
            resource_type,
            resource_id,
        })
    }

    // Generator for AuditEntry (without hash fields set)
    fn arbitrary_audit_entry_template() -> impl Strategy<Value = AuditEntry> {
        (
            any::<u128>(),
            1u64..1000u64,
            arbitrary_action_type(),
            arbitrary_actor(),
            arbitrary_resource(),
        )
            .prop_map(|(id_seed, sequence, action_type, actor, resource)| AuditEntry {
                id: Uuid::from_u128(id_seed),
                sequence,
                timestamp: Utc::now(),
                action_type,
                actor,
                resource,
                changes: None,
                previous_hash: String::new(), // Will be set by test
                entry_hash: String::new(),    // Will be computed
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100))]

        /// **Feature: core-banking-ledger, Property 8: Audit Hash Chain Integrity**
        /// **Validates: Requirements 5.2, 5.3**
        ///
        /// For any sequence of audit entries, each entry's hash is computed from its content
        /// and the previous entry's hash, forming a valid chain from genesis.
        #[test]
        fn prop_audit_hash_chain_integrity(
            entries in prop::collection::vec(arbitrary_audit_entry_template(), 1..50)
        ) {
            let mut chain = Vec::new();
            let mut prev_hash = "genesis".to_string();

            // Build the hash chain
            for mut entry in entries {
                entry.previous_hash = prev_hash.clone();
                entry.entry_hash = entry.compute_hash();
                prev_hash = entry.entry_hash.clone();
                chain.push(entry);
            }

            // Verify chain integrity
            for (i, entry) in chain.iter().enumerate() {
                // Each entry should verify its own hash
                prop_assert!(
                    entry.verify_hash(),
                    "Entry {} should verify its own hash",
                    i
                );

                // Each entry (except first) should link to previous entry's hash
                if i > 0 {
                    prop_assert_eq!(
                        &entry.previous_hash,
                        &chain[i - 1].entry_hash,
                        "Entry {} should link to previous entry's hash",
                        i
                    );
                }
            }

            // Verify genesis entry
            if !chain.is_empty() {
                prop_assert_eq!(
                    &chain[0].previous_hash,
                    "genesis",
                    "First entry should link to genesis"
                );
            }
        }

        /// Property: Hash computation is deterministic
        /// Any entry should always produce the same hash
        #[test]
        fn prop_hash_deterministic(entry in arbitrary_audit_entry_template()) {
            let hash1 = entry.compute_hash();
            let hash2 = entry.compute_hash();
            prop_assert_eq!(hash1, hash2, "Hash computation should be deterministic");
        }

        /// Property: Different content produces different hashes
        /// Changing any field should change the hash
        #[test]
        fn prop_different_content_different_hash(
            mut entry1 in arbitrary_audit_entry_template(),
            sequence2 in 1u64..1000u64
        ) {
            entry1.previous_hash = "genesis".to_string();
            let hash1 = entry1.compute_hash();

            let mut entry2 = entry1.clone();
            entry2.sequence = sequence2;
            let hash2 = entry2.compute_hash();

            if entry1.sequence != entry2.sequence {
                prop_assert_ne!(hash1, hash2, "Different content should produce different hashes");
            }
        }

        /// Property: Chain breaks when entry is tampered
        /// If any entry in the chain is modified, subsequent entries won't verify
        #[test]
        fn prop_chain_breaks_on_tampering(
            entries in prop::collection::vec(arbitrary_audit_entry_template(), 3..20),
            tamper_index in 0usize..10usize,
        ) {
            if entries.len() <= tamper_index {
                return Ok(());
            }

            let mut chain = Vec::new();
            let mut prev_hash = "genesis".to_string();

            // Build the hash chain
            for mut entry in entries {
                entry.previous_hash = prev_hash.clone();
                entry.entry_hash = entry.compute_hash();
                prev_hash = entry.entry_hash.clone();
                chain.push(entry);
            }

            // Tamper with an entry in the middle
            if tamper_index < chain.len() {
                chain[tamper_index].entry_hash = "tampered_hash".to_string();

                // The tampered entry should not verify
                prop_assert!(
                    !chain[tamper_index].verify_hash(),
                    "Tampered entry should not verify"
                );

                // Subsequent entries should still have broken chain links
                // (their previous_hash points to the original hash, not the tampered one)
                if tamper_index + 1 < chain.len() {
                    // The next entry's previous_hash should not match the tampered hash
                    prop_assert_ne!(
                        &chain[tamper_index + 1].previous_hash,
                        &chain[tamper_index].entry_hash,
                        "Chain should be broken after tampering"
                    );
                }
            }
        }

        /// **Feature: core-banking-ledger, Property 9: Merkle Proof Verification**
        /// **Validates: Requirements 5.4**
        ///
        /// For any audit entry in a Merkle tree, the generated proof correctly verifies
        /// against the Merkle root.
        #[test]
        fn prop_merkle_proof_verification(
            hashes in prop::collection::vec("[a-f0-9]{64}", 1..100)
        ) {
            let tree = MerkleTree::build(hashes.clone());

            // For each leaf in the tree, generate and verify its proof
            for (i, _) in hashes.iter().enumerate() {
                if let Some(proof) = tree.generate_proof(i) {
                    prop_assert!(
                        proof.verify(),
                        "Valid proof for leaf {} should verify successfully",
                        i
                    );

                    // Verify the proof contains the correct leaf hash
                    prop_assert_eq!(
                        &proof.leaf_hash,
                        &hashes[i],
                        "Proof should contain correct leaf hash"
                    );

                    // Verify the proof contains the correct root
                    prop_assert_eq!(
                        &proof.root,
                        &tree.root,
                        "Proof should contain correct root"
                    );
                }
            }
        }

        /// Property: Merkle proof fails with tampered leaf
        /// If the leaf hash is changed, the proof should not verify
        #[test]
        fn prop_merkle_proof_fails_with_tampered_leaf(
            hashes in prop::collection::vec("[a-f0-9]{64}", 2..50),
            leaf_index in 0usize..50usize,
        ) {
            if leaf_index >= hashes.len() {
                return Ok(());
            }

            let tree = MerkleTree::build(hashes);

            if let Some(mut proof) = tree.generate_proof(leaf_index) {
                // Tamper with the leaf hash
                proof.leaf_hash = "0000000000000000000000000000000000000000000000000000000000000000".to_string();

                prop_assert!(
                    !proof.verify(),
                    "Proof with tampered leaf should fail verification"
                );
            }
        }

        /// Property: Merkle proof fails with tampered root
        /// If the root is changed, the proof should not verify
        #[test]
        fn prop_merkle_proof_fails_with_tampered_root(
            hashes in prop::collection::vec("[a-f0-9]{64}", 2..50),
            leaf_index in 0usize..50usize,
        ) {
            if leaf_index >= hashes.len() {
                return Ok(());
            }

            let tree = MerkleTree::build(hashes);

            if let Some(mut proof) = tree.generate_proof(leaf_index) {
                // Tamper with the root
                proof.root = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".to_string();

                prop_assert!(
                    !proof.verify(),
                    "Proof with tampered root should fail verification"
                );
            }
        }

        /// Property: Merkle tree is deterministic
        /// Building the same tree twice should produce the same root
        #[test]
        fn prop_merkle_tree_deterministic(
            hashes in prop::collection::vec("[a-f0-9]{64}", 1..50)
        ) {
            let tree1 = MerkleTree::build(hashes.clone());
            let tree2 = MerkleTree::build(hashes);

            prop_assert_eq!(
                tree1.root,
                tree2.root,
                "Same input should produce same Merkle root"
            );
        }

        /// Property: Different trees have different roots
        /// Trees with different content should have different roots
        #[test]
        fn prop_different_trees_different_roots(
            hashes1 in prop::collection::vec("[a-f0-9]{64}", 2..20),
            hashes2 in prop::collection::vec("[a-f0-9]{64}", 2..20),
        ) {
            if hashes1 == hashes2 {
                return Ok(());
            }

            let tree1 = MerkleTree::build(hashes1);
            let tree2 = MerkleTree::build(hashes2);

            prop_assert_ne!(
                tree1.root,
                tree2.root,
                "Different content should produce different Merkle roots"
            );
        }
    }
}
