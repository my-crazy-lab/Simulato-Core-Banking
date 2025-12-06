//! Lock domain types for distributed locking and concurrency control.
//!
//! This module provides types for managing distributed locks across services,
//! supporting both exclusive and shared lock modes with deadlock prevention.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;
use uuid::Uuid;

/// Represents a distributed lock on a resource.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DistributedLock {
    /// The identifier of the resource being locked
    pub resource_id: String,
    /// Unique token for this lock acquisition
    pub lock_token: Uuid,
    /// Identifier of the lock holder (service/process)
    pub holder_id: String,
    /// When the lock was acquired
    pub acquired_at: DateTime<Utc>,
    /// When the lock expires (auto-release)
    pub expires_at: DateTime<Utc>,
    /// Type of lock (exclusive or shared)
    pub lock_type: LockType,
}

/// Type of lock to acquire.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum LockType {
    /// Exclusive lock - only one holder allowed
    Exclusive,
    /// Shared lock - multiple readers allowed
    Shared,
}

/// Request to acquire a lock on a resource.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LockRequest {
    /// The resource to lock
    pub resource_id: String,
    /// Identifier of the requester
    pub holder_id: String,
    /// Type of lock requested
    pub lock_type: LockType,
    /// Maximum time to wait for lock acquisition
    pub timeout: Duration,
    /// How long the lock should be held before auto-expiry
    pub ttl: Duration,
}

impl LockRequest {
    /// Creates a new exclusive lock request with default timeout and TTL.
    pub fn exclusive(resource_id: impl Into<String>, holder_id: impl Into<String>) -> Self {
        Self {
            resource_id: resource_id.into(),
            holder_id: holder_id.into(),
            lock_type: LockType::Exclusive,
            timeout: Duration::from_secs(30),
            ttl: Duration::from_secs(60),
        }
    }

    /// Creates a new shared lock request with default timeout and TTL.
    pub fn shared(resource_id: impl Into<String>, holder_id: impl Into<String>) -> Self {
        Self {
            resource_id: resource_id.into(),
            holder_id: holder_id.into(),
            lock_type: LockType::Shared,
            timeout: Duration::from_secs(30),
            ttl: Duration::from_secs(60),
        }
    }

    /// Sets the timeout for lock acquisition.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sets the TTL for the lock.
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.ttl = ttl;
        self
    }
}

/// Result of a lock acquisition attempt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum LockResult {
    /// Lock was successfully acquired
    Acquired(DistributedLock),
    /// Lock acquisition timed out
    Timeout {
        resource_id: String,
        current_holder: Option<String>,
        queue_depth: usize,
    },
    /// Lock is already held by the requester
    AlreadyHeld(DistributedLock),
}

impl LockResult {
    /// Returns true if the lock was acquired.
    pub fn is_acquired(&self) -> bool {
        matches!(self, LockResult::Acquired(_) | LockResult::AlreadyHeld(_))
    }

    /// Returns the lock if acquired, None otherwise.
    pub fn lock(&self) -> Option<&DistributedLock> {
        match self {
            LockResult::Acquired(lock) | LockResult::AlreadyHeld(lock) => Some(lock),
            LockResult::Timeout { .. } => None,
        }
    }
}

/// Status information about a lock.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LockStatus {
    /// The resource being queried
    pub resource_id: String,
    /// Whether the resource is currently locked
    pub is_locked: bool,
    /// Current holder ID if locked
    pub current_holder: Option<String>,
    /// Number of requests waiting for this lock
    pub queue_depth: usize,
    /// Remaining TTL if locked
    pub remaining_ttl: Option<Duration>,
    /// Lock type if locked
    pub lock_type: Option<LockType>,
    /// Additional metadata
    pub metadata: Option<serde_json::Value>,
}

/// Errors that can occur during lock operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LockError {
    #[error("Lock timeout for resource '{resource_id}'")]
    Timeout { resource_id: String },

    #[error("Invalid lock token for resource '{resource_id}'")]
    InvalidToken { resource_id: String },

    #[error("Deadlock detected involving resources: {resources:?}")]
    DeadlockDetected { resources: Vec<String> },

    #[error("Lock not found for resource '{resource_id}'")]
    NotFound { resource_id: String },

    #[error("Lock already released for resource '{resource_id}'")]
    AlreadyReleased { resource_id: String },

    #[error("Lock service unavailable: {reason}")]
    ServiceUnavailable { reason: String },

    #[error("Invalid lock request: {reason}")]
    InvalidRequest { reason: String },
}

/// Orders resources for lock acquisition to prevent deadlocks.
///
/// This function takes a slice of resource IDs and returns them in a
/// consistent, deterministic order. All callers acquiring multiple locks
/// should use this function to determine acquisition order.
///
/// The ordering is lexicographic (alphabetical), ensuring that all processes
/// attempting to acquire the same set of locks will do so in the same order,
/// preventing circular wait conditions that cause deadlocks.
///
/// # Example
///
/// ```
/// use domain::lock::order_resources_for_locking;
///
/// let resources = vec![
///     "account:789".to_string(),
///     "account:123".to_string(),
///     "account:456".to_string(),
/// ];
/// let ordered = order_resources_for_locking(&resources);
/// assert_eq!(ordered, vec!["account:123", "account:456", "account:789"]);
/// ```
pub fn order_resources_for_locking(resources: &[String]) -> Vec<String> {
    let mut sorted = resources.to_vec();
    sorted.sort();
    sorted
}

/// Orders resource references for lock acquisition to prevent deadlocks.
///
/// Same as `order_resources_for_locking` but works with string slices.
///
/// # Example
///
/// ```
/// use domain::lock::order_resource_refs_for_locking;
///
/// let ordered = order_resource_refs_for_locking(&["z-res", "a-res", "m-res"]);
/// assert_eq!(ordered, vec!["a-res", "m-res", "z-res"]);
/// ```
pub fn order_resource_refs_for_locking(resources: &[&str]) -> Vec<String> {
    let mut sorted: Vec<String> = resources.iter().map(|s| s.to_string()).collect();
    sorted.sort();
    sorted
}

/// A batch of lock requests that will be acquired in deadlock-safe order.
///
/// This struct ensures that when acquiring multiple locks, they are always
/// acquired in a consistent lexicographic order to prevent deadlocks.
#[derive(Debug, Clone)]
pub struct MultiLockRequest {
    /// The holder requesting the locks
    pub holder_id: String,
    /// Lock requests in acquisition order (sorted by resource_id)
    requests: Vec<LockRequest>,
}

impl MultiLockRequest {
    /// Creates a new multi-lock request for the given resources.
    ///
    /// Resources are automatically sorted to ensure consistent acquisition order.
    /// All locks will be exclusive by default.
    pub fn exclusive(
        resources: impl IntoIterator<Item = impl Into<String>>,
        holder_id: impl Into<String>,
    ) -> Self {
        let holder = holder_id.into();
        let mut resource_ids: Vec<String> = resources.into_iter().map(Into::into).collect();
        resource_ids.sort();

        let requests = resource_ids
            .into_iter()
            .map(|r| LockRequest::exclusive(r, holder.clone()))
            .collect();

        Self {
            holder_id: holder,
            requests,
        }
    }

    /// Creates a new multi-lock request for shared locks.
    ///
    /// Resources are automatically sorted to ensure consistent acquisition order.
    pub fn shared(
        resources: impl IntoIterator<Item = impl Into<String>>,
        holder_id: impl Into<String>,
    ) -> Self {
        let holder = holder_id.into();
        let mut resource_ids: Vec<String> = resources.into_iter().map(Into::into).collect();
        resource_ids.sort();

        let requests = resource_ids
            .into_iter()
            .map(|r| LockRequest::shared(r, holder.clone()))
            .collect();

        Self {
            holder_id: holder,
            requests,
        }
    }

    /// Returns the lock requests in acquisition order.
    pub fn requests(&self) -> &[LockRequest] {
        &self.requests
    }

    /// Returns the resource IDs in acquisition order.
    pub fn resource_ids(&self) -> Vec<&str> {
        self.requests.iter().map(|r| r.resource_id.as_str()).collect()
    }

    /// Returns the number of locks to acquire.
    pub fn len(&self) -> usize {
        self.requests.len()
    }

    /// Returns true if there are no locks to acquire.
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// Sets the timeout for all lock requests.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        for req in &mut self.requests {
            req.timeout = timeout;
        }
        self
    }

    /// Sets the TTL for all lock requests.
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        for req in &mut self.requests {
            req.ttl = ttl;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lock_request_exclusive() {
        let req = LockRequest::exclusive("account:123", "service-1");
        assert_eq!(req.resource_id, "account:123");
        assert_eq!(req.holder_id, "service-1");
        assert_eq!(req.lock_type, LockType::Exclusive);
    }

    #[test]
    fn test_lock_request_shared() {
        let req = LockRequest::shared("account:123", "service-1");
        assert_eq!(req.lock_type, LockType::Shared);
    }

    #[test]
    fn test_lock_request_with_timeout() {
        let req = LockRequest::exclusive("res", "holder")
            .with_timeout(Duration::from_secs(10));
        assert_eq!(req.timeout, Duration::from_secs(10));
    }

    #[test]
    fn test_lock_result_is_acquired() {
        let lock = DistributedLock {
            resource_id: "res".to_string(),
            lock_token: Uuid::new_v4(),
            holder_id: "holder".to_string(),
            acquired_at: Utc::now(),
            expires_at: Utc::now(),
            lock_type: LockType::Exclusive,
        };

        assert!(LockResult::Acquired(lock.clone()).is_acquired());
        assert!(LockResult::AlreadyHeld(lock).is_acquired());
        assert!(!LockResult::Timeout {
            resource_id: "res".to_string(),
            current_holder: None,
            queue_depth: 0,
        }.is_acquired());
    }

    #[test]
    fn test_order_resources_for_locking() {
        let resources = vec![
            "account:789".to_string(),
            "account:123".to_string(),
            "account:456".to_string(),
        ];
        let ordered = order_resources_for_locking(&resources);
        assert_eq!(ordered, vec!["account:123", "account:456", "account:789"]);
    }

    #[test]
    fn test_order_resources_empty() {
        let resources: Vec<String> = vec![];
        let ordered = order_resources_for_locking(&resources);
        assert!(ordered.is_empty());
    }

    #[test]
    fn test_order_resources_single() {
        let resources = vec!["single".to_string()];
        let ordered = order_resources_for_locking(&resources);
        assert_eq!(ordered, vec!["single"]);
    }

    #[test]
    fn test_order_resource_refs() {
        let resources = &["z-resource", "a-resource", "m-resource"];
        let ordered = order_resource_refs_for_locking(resources);
        assert_eq!(ordered, vec!["a-resource", "m-resource", "z-resource"]);
    }

    #[test]
    fn test_multi_lock_request_exclusive() {
        let resources = vec!["account:789", "account:123", "account:456"];
        let multi = MultiLockRequest::exclusive(resources, "service-1");

        assert_eq!(multi.holder_id, "service-1");
        assert_eq!(multi.len(), 3);

        // Verify resources are sorted
        let ids = multi.resource_ids();
        assert_eq!(ids, vec!["account:123", "account:456", "account:789"]);

        // Verify all are exclusive
        for req in multi.requests() {
            assert_eq!(req.lock_type, LockType::Exclusive);
        }
    }

    #[test]
    fn test_multi_lock_request_shared() {
        let resources = vec!["res-b", "res-a"];
        let multi = MultiLockRequest::shared(resources, "holder");

        let ids = multi.resource_ids();
        assert_eq!(ids, vec!["res-a", "res-b"]);

        for req in multi.requests() {
            assert_eq!(req.lock_type, LockType::Shared);
        }
    }

    #[test]
    fn test_multi_lock_request_empty() {
        let resources: Vec<String> = vec![];
        let multi = MultiLockRequest::exclusive(resources, "holder");

        assert!(multi.is_empty());
        assert_eq!(multi.len(), 0);
    }

    #[test]
    fn test_multi_lock_request_with_timeout_and_ttl() {
        let resources = vec!["res"];
        let multi = MultiLockRequest::exclusive(resources, "holder")
            .with_timeout(Duration::from_secs(5))
            .with_ttl(Duration::from_secs(120));

        let req = &multi.requests()[0];
        assert_eq!(req.timeout, Duration::from_secs(5));
        assert_eq!(req.ttl, Duration::from_secs(120));
    }

    #[test]
    fn test_multi_lock_ordering_consistency() {
        // Different input orders should produce same acquisition order
        let order1 = MultiLockRequest::exclusive(
            vec!["c", "a", "b"],
            "holder",
        );
        let order2 = MultiLockRequest::exclusive(
            vec!["b", "c", "a"],
            "holder",
        );
        let order3 = MultiLockRequest::exclusive(
            vec!["a", "b", "c"],
            "holder",
        );

        assert_eq!(order1.resource_ids(), order2.resource_ids());
        assert_eq!(order2.resource_ids(), order3.resource_ids());
        assert_eq!(order1.resource_ids(), vec!["a", "b", "c"]);
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    /// Strategy to generate arbitrary resource IDs
    fn arbitrary_resource_id() -> impl Strategy<Value = String> {
        "[a-z]{1,5}:[a-z0-9]{1,10}".prop_map(|s| s)
    }

    /// Strategy to generate a vector of unique resource IDs
    fn arbitrary_resource_ids() -> impl Strategy<Value = Vec<String>> {
        prop::collection::hash_set(arbitrary_resource_id(), 1..20)
            .prop_map(|set| set.into_iter().collect())
    }

    /// **Feature: core-banking-ledger, Property 12: Lock Ordering Consistency**
    /// **Validates: Requirements 8.5**
    ///
    /// For any set of resources requiring locks, the lock acquisition order is
    /// deterministic and consistent across all callers to prevent deadlocks.
    #[test]
    fn prop_lock_ordering_consistency() {
        proptest!(ProptestConfig::with_cases(100), |(resources in arbitrary_resource_ids())| {
            // Create multiple orderings from the same set of resources
            let mut shuffled1 = resources.clone();
            let mut shuffled2 = resources.clone();
            
            // Reverse one
            shuffled1.reverse();
            
            // Rotate the other
            if !shuffled2.is_empty() {
                let mid = shuffled2.len() / 2;
                shuffled2.rotate_left(mid);
            }

            // All orderings should produce the same result
            let ordered_original = order_resources_for_locking(&resources);
            let ordered_shuffled1 = order_resources_for_locking(&shuffled1);
            let ordered_shuffled2 = order_resources_for_locking(&shuffled2);

            prop_assert_eq!(
                &ordered_original, &ordered_shuffled1,
                "Reversed input should produce same ordering"
            );
            prop_assert_eq!(
                &ordered_original, &ordered_shuffled2,
                "Rotated input should produce same ordering"
            );

            // Verify the result is actually sorted
            let mut expected = resources.clone();
            expected.sort();
            prop_assert_eq!(
                ordered_original, expected,
                "Result should be lexicographically sorted"
            );
        });
    }

    /// **Feature: core-banking-ledger, Property 12: Lock Ordering Consistency**
    /// **Validates: Requirements 8.5**
    ///
    /// For any set of resources, MultiLockRequest produces the same acquisition
    /// order regardless of input order.
    #[test]
    fn prop_multi_lock_request_ordering_consistency() {
        proptest!(ProptestConfig::with_cases(100), |(resources in arbitrary_resource_ids())| {
            // Create multiple MultiLockRequests from different orderings
            let mut shuffled = resources.clone();
            shuffled.reverse();

            let multi1 = MultiLockRequest::exclusive(resources.clone(), "holder");
            let multi2 = MultiLockRequest::exclusive(shuffled, "holder");

            // Both should produce the same acquisition order
            prop_assert_eq!(
                multi1.resource_ids(),
                multi2.resource_ids(),
                "MultiLockRequest should produce consistent ordering"
            );

            // Verify the order is sorted
            let ids = multi1.resource_ids();
            let mut sorted_ids = ids.clone();
            sorted_ids.sort();
            prop_assert_eq!(
                ids, sorted_ids,
                "Resource IDs should be in sorted order"
            );
        });
    }

    /// **Feature: core-banking-ledger, Property 12: Lock Ordering Consistency**
    /// **Validates: Requirements 8.5**
    ///
    /// The ordering function is idempotent - applying it multiple times
    /// produces the same result.
    #[test]
    fn prop_lock_ordering_idempotent() {
        proptest!(ProptestConfig::with_cases(100), |(resources in arbitrary_resource_ids())| {
            let once = order_resources_for_locking(&resources);
            let twice = order_resources_for_locking(&once);
            let thrice = order_resources_for_locking(&twice);

            prop_assert_eq!(&once, &twice, "Ordering should be idempotent (once == twice)");
            prop_assert_eq!(&twice, &thrice, "Ordering should be idempotent (twice == thrice)");
        });
    }

    /// **Feature: core-banking-ledger, Property 12: Lock Ordering Consistency**
    /// **Validates: Requirements 8.5**
    ///
    /// The ordering preserves all elements - no resources are lost or duplicated.
    #[test]
    fn prop_lock_ordering_preserves_elements() {
        proptest!(ProptestConfig::with_cases(100), |(resources in arbitrary_resource_ids())| {
            let ordered = order_resources_for_locking(&resources);

            // Same length
            prop_assert_eq!(
                resources.len(),
                ordered.len(),
                "Ordering should preserve element count"
            );

            // Same elements (as sets)
            let mut original_sorted = resources.clone();
            original_sorted.sort();
            prop_assert_eq!(
                original_sorted,
                ordered,
                "Ordering should contain exactly the same elements"
            );
        });
    }

    /// **Feature: core-banking-ledger, Property 12: Lock Ordering Consistency**
    /// **Validates: Requirements 8.5**
    ///
    /// For any two processes acquiring the same set of locks, they will
    /// attempt acquisition in the same order (preventing circular wait).
    #[test]
    fn prop_no_circular_wait_possible() {
        proptest!(ProptestConfig::with_cases(100), |(
            resources in arbitrary_resource_ids(),
            holder1 in "[a-z]{1,10}",
            holder2 in "[a-z]{1,10}"
        )| {
            // Two different holders requesting the same locks
            let multi1 = MultiLockRequest::exclusive(resources.clone(), &holder1);
            let multi2 = MultiLockRequest::exclusive(resources.clone(), &holder2);

            // They should acquire in the same order
            prop_assert_eq!(
                multi1.resource_ids(),
                multi2.resource_ids(),
                "Different holders should acquire locks in same order"
            );

            // Verify strict ordering - for any two resources, the one that comes
            // first lexicographically should be acquired first
            let ids = multi1.resource_ids();
            for i in 0..ids.len() {
                for j in (i + 1)..ids.len() {
                    prop_assert!(
                        ids[i] < ids[j],
                        "Resources should be in strict lexicographic order: {} should come before {}",
                        ids[i],
                        ids[j]
                    );
                }
            }
        });
    }
}
