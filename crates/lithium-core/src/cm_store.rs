//! CPU-side canonical leaf interning and bounded logical payload accounting.
//!
//! Handles own immutable leaves. The index holds only weak references and
//! is independently entry-bounded. This is not a GPU allocator or an RSS
//! limit: allocator headers, hash table capacity and temporary scratch are
//! outside the charged payload budget.

use crate::cm_leaf::{CompressedLeaf, DenseLeaf};
use crate::cm_scale::LEAF_CELL_COUNT;
use std::collections::{HashMap, hash_map::RandomState};
use std::fmt;
use std::hash::BuildHasher;
use std::sync::{
    Arc, Weak,
    atomic::{AtomicUsize, Ordering},
};

/// Immutable material-registry identity supplied by the world owner.
/// Do not reuse a key for a registry with different material semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegistryKey(pub [u8; 32]);

/// Logical charged size classes for canonical leaf records.
/// These are accounting classes, not physical allocator bin guarantees.
pub const PAYLOAD_CLASSES: [usize; 6] = [32, 64, 128, 256, 512, 1024];

/// Failure to admit a leaf or apply an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The additional charged payload would exceed the configured budget.
    PayloadBudget {
        /// Bytes currently charged.
        used: usize,
        /// Requested additional bytes.
        requested: usize,
        /// Configured logical payload ceiling.
        limit: usize,
    },
    /// The bounded weak index has no available entry after reclamation.
    IndexBudget,
    /// The input handle belongs to a different store.
    ForeignHandle,
    /// A cell index was outside the leaf; no edit was published.
    InvalidIndex,
    /// An internal accounting operation could not be represented.
    Overflow,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadBudget {
                used,
                requested,
                limit,
            } => write!(
                f,
                "leaf payload budget: {used} + {requested} exceeds {limit}"
            ),
            Self::IndexBudget => f.write_str("leaf index budget exhausted"),
            Self::ForeignHandle => f.write_str("leaf belongs to another store"),
            Self::InvalidIndex => f.write_str("leaf edit index out of bounds"),
            Self::Overflow => f.write_str("leaf accounting overflow"),
        }
    }
}

impl std::error::Error for StoreError {}

struct Budget {
    limit: usize,
    used: AtomicUsize,
}

impl Budget {
    fn reserve(&self, charge: usize) -> Result<(), StoreError> {
        // Admissions require &mut LeafStore. Releases can occur on another
        // thread, so use atomic read/modify/write rather than a load/store.
        let mut used = self.used.load(Ordering::Relaxed);
        loop {
            let next = used.checked_add(charge).ok_or(StoreError::Overflow)?;
            if next > self.limit {
                return Err(StoreError::PayloadBudget {
                    used,
                    requested: charge,
                    limit: self.limit,
                });
            }
            match self
                .used
                .compare_exchange_weak(used, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return Ok(()),
                Err(current) => used = current,
            }
        }
    }
}

// Release the logical charge when the last strong handle disappears,
// including handles that outlive the store. Weak entries retain only the
// Arc control allocation until pruning, not the boxed leaf payload.
struct Entry {
    leaf: CompressedLeaf,
    budget: Arc<Budget>,
    charge: usize,
}

impl Drop for Entry {
    fn drop(&mut self) {
        let previous = self.budget.used.fetch_sub(self.charge, Ordering::Relaxed);
        debug_assert!(previous >= self.charge);
    }
}

/// Shared immutable reference to canonical leaf content.
///
/// Cloning retains the same allocation. No numeric slot is reused and
/// pointer identity must never be serialized or sent to a GPU.
#[derive(Clone)]
pub struct LeafHandle(Arc<Entry>);

impl fmt::Debug for LeafHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LeafHandle")
            .field("codec", &self.leaf().codec())
            .field("bytes", &self.leaf().encoded_len())
            .field("charge", &self.charged_bytes())
            .finish()
    }
}

impl LeafHandle {
    /// Borrow validated canonical leaf data.
    pub fn leaf(&self) -> &CompressedLeaf {
        &self.0.leaf
    }

    /// Whether both handles refer to the same live allocation.
    pub fn shares_allocation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Logical rounded payload charge for this unique allocation.
    pub fn charged_bytes(&self) -> usize {
        self.0.charge
    }
}

/// Observed accounting snapshot. Live counts may change concurrently
/// when external handles are dropped; use admission errors as authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreStats {
    /// Configured logical payload ceiling.
    pub payload_limit: usize,
    /// Current unique rounded payload charges.
    pub charged_payload: usize,
    /// Count of live unique allocations in the index.
    pub live_entries: usize,
    /// Sum of live unique serialized payload lengths.
    pub serialized_payload: usize,
    /// Indexed weak references, including unreclaimed dead entries.
    pub indexed_entries: usize,
    /// Maximum number of weak index entries.
    pub index_limit: usize,
}

/// Registry-scoped, single-writer CPU interner. Handles may be shared
/// across reader threads. Hashes are process-local acceleration only;
/// exact bytes are compared even when hashes collide. No hash is a
/// persistent identifier. Attribute planes must be owned separately.
pub struct LeafStore {
    registry: RegistryKey,
    budget: Arc<Budget>,
    index_limit: usize,
    indexed_entries: usize,
    index: HashMap<u64, Vec<Weak<Entry>>>,
    hasher: RandomState,
}

impl LeafStore {
    /// Create an empty store with independent byte and index-entry caps.
    /// Zero limits are valid and prevent new allocations.
    pub fn new(registry: RegistryKey, payload_limit: usize, index_limit: usize) -> Self {
        Self {
            registry,
            budget: Arc::new(Budget {
                limit: payload_limit,
                used: AtomicUsize::new(0),
            }),
            index_limit,
            indexed_entries: 0,
            index: HashMap::new(),
            hasher: RandomState::new(),
        }
    }

    /// Material-registry identity for this store.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Intern a dense leaf; equal canonical content shares one allocation.
    pub fn intern_dense(&mut self, cells: &DenseLeaf) -> Result<LeafHandle, StoreError> {
        self.intern(CompressedLeaf::encode(cells))
    }

    /// Admit validated canonical content, or reuse an existing allocation.
    /// Deduplication works even when the byte/entry budgets are full.
    pub fn intern(&mut self, leaf: CompressedLeaf) -> Result<LeafHandle, StoreError> {
        let hash = self.hasher.hash_one(leaf.as_bytes());
        self.intern_hashed(leaf, hash)
    }

    fn intern_hashed(&mut self, leaf: CompressedLeaf, hash: u64) -> Result<LeafHandle, StoreError> {
        let mut hit = None;
        if let Some(bucket) = self.index.get_mut(&hash) {
            let before = bucket.len();
            bucket.retain(|weak| {
                if let Some(entry) = weak.upgrade() {
                    if hit.is_none() && entry.leaf == leaf {
                        hit = Some(LeafHandle(entry));
                    }
                    true
                } else {
                    false
                }
            });
            self.indexed_entries -= before - bucket.len();
            if bucket.is_empty() {
                self.index.remove(&hash);
            }
        }
        if let Some(handle) = hit {
            return Ok(handle);
        }
        if self.indexed_entries >= self.index_limit {
            self.prune();
        }
        if self.indexed_entries >= self.index_limit {
            return Err(StoreError::IndexBudget);
        }
        let charge = PAYLOAD_CLASSES
            .into_iter()
            .find(|&size| size >= leaf.encoded_len())
            .ok_or(StoreError::Overflow)?;
        self.budget.reserve(charge)?;
        // No recoverable errors after admission. As with std collections,
        // process allocator exhaustion is not a recoverable budget error.
        let entry = Arc::new(Entry {
            leaf,
            budget: Arc::clone(&self.budget),
            charge,
        });
        self.index
            .entry(hash)
            .or_default()
            .push(Arc::downgrade(&entry));
        self.indexed_entries += 1;
        Ok(LeafHandle(entry))
    }

    /// Drop dead weak index entries and return the number reclaimed.
    /// HashMap capacity may remain allocated for reuse.
    pub fn prune(&mut self) -> usize {
        let before = self.indexed_entries;
        self.index.retain(|_, bucket| {
            bucket.retain(|entry| entry.strong_count() != 0);
            !bucket.is_empty()
        });
        self.indexed_entries = self.index.values().map(Vec::len).sum();
        before - self.indexed_entries
    }

    /// Shrink the index's retained allocation after reclaiming dead entries.
    /// No guarantee about the system allocator returning memory to the OS.
    pub fn compact_index(&mut self) {
        self.prune();
        for bucket in self.index.values_mut() {
            bucket.shrink_to_fit();
        }
        self.index.shrink_to_fit();
    }

    /// Snapshot accounting and live unique serialized byte counts.
    pub fn stats(&self) -> StoreStats {
        let mut live_entries = 0;
        let mut serialized_payload = 0;
        for entry in self.index.values().flatten().filter_map(Weak::upgrade) {
            live_entries += 1;
            serialized_payload += entry.leaf.encoded_len();
        }
        StoreStats {
            payload_limit: self.budget.limit,
            charged_payload: self.budget.used.load(Ordering::Relaxed),
            live_entries,
            serialized_payload,
            indexed_entries: self.indexed_entries,
            index_limit: self.index_limit,
        }
    }

    /// Copy-on-write batch edit with bounded stack scratch. All indices
    /// are validated before encoding, duplicates use last-write-wins,
    /// and the original handle remains valid even on admission failure.
    /// No-op edits retain the original allocation.
    pub fn edit_batch(
        &mut self,
        original: &LeafHandle,
        edits: &[(usize, u8)],
    ) -> Result<LeafHandle, StoreError> {
        if !Arc::ptr_eq(&self.budget, &original.0.budget) {
            return Err(StoreError::ForeignHandle);
        }
        if edits.iter().any(|&(index, _)| index >= LEAF_CELL_COUNT) {
            return Err(StoreError::InvalidIndex);
        }
        if edits.is_empty() {
            return Ok(original.clone());
        }
        let previous = original.leaf().decode();
        let mut dense = previous;
        for &(index, material) in edits {
            dense[index] = material;
        }
        if dense == previous {
            return Ok(original.clone());
        }
        self.intern_dense(&dense)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn store(bytes: usize, entries: usize) -> LeafStore {
        LeafStore::new(RegistryKey([3; 32]), bytes, entries)
    }

    fn uniform(material: u8) -> DenseLeaf {
        [material; LEAF_CELL_COUNT]
    }

    #[test]
    fn sharing_and_release_account_unique_payload() {
        let mut pool = store(32, 1);
        let a = pool.intern_dense(&uniform(7)).unwrap();
        let b = pool.intern_dense(&uniform(7)).unwrap();
        let c = b.clone();
        assert!(a.shares_allocation(&b));
        assert!(b.shares_allocation(&c));
        assert_eq!(pool.stats().charged_payload, 32);
        assert_eq!(pool.stats().serialized_payload, 4);
        assert_eq!(pool.stats().live_entries, 1);
        assert_eq!(pool.stats().indexed_entries, 1);
        drop(a);
        drop(b);
        assert_eq!(pool.stats().charged_payload, 32);
        drop(c);
        assert_eq!(pool.stats().charged_payload, 0);
        assert_eq!(pool.stats().live_entries, 0);
        assert_eq!(pool.prune(), 1);
        assert_eq!(pool.stats().indexed_entries, 0);
    }

    #[test]
    fn payload_admission_is_atomic_and_recovers() {
        let mut pool = store(64, 8);
        let a = pool.intern_dense(&uniform(1)).unwrap();
        let b = pool.intern_dense(&uniform(2)).unwrap();
        let before = pool.stats();
        assert!(matches!(
            pool.intern_dense(&uniform(3)),
            Err(StoreError::PayloadBudget {
                used: 64,
                requested: 32,
                limit: 64
            })
        ));
        assert_eq!(pool.stats(), before);
        assert!(
            pool.intern_dense(&uniform(1))
                .unwrap()
                .shares_allocation(&a)
        );
        drop(b);
        let c = pool.intern_dense(&uniform(3)).unwrap();
        assert_eq!(c.leaf().uniform_material(), Some(3));
        assert_eq!(pool.stats().charged_payload, 64);
    }

    #[test]
    fn index_cap_and_dead_entry_reclamation() {
        let mut pool = store(1024, 2);
        let a = pool.intern_dense(&uniform(1)).unwrap();
        let b = pool.intern_dense(&uniform(2)).unwrap();
        assert!(matches!(
            pool.intern_dense(&uniform(3)),
            Err(StoreError::IndexBudget)
        ));
        drop(b);
        let c = pool.intern_dense(&uniform(3)).unwrap();
        assert_eq!(pool.stats().indexed_entries, 2);
        assert_eq!(c.leaf().uniform_material(), Some(3));
        drop(a);
        drop(c);
        for i in 0..4096 {
            let h = pool.intern_dense(&uniform((i % 251) as u8)).unwrap();
            assert!(pool.stats().indexed_entries <= 2);
            drop(h);
        }
        pool.compact_index();
        assert_eq!(pool.stats().indexed_entries, 0);
        assert_eq!(pool.stats().charged_payload, 0);
    }

    #[test]
    fn forced_hash_collision_never_aliases_distinct_bytes() {
        let mut pool = store(128, 4);
        let a = pool
            .intern_hashed(CompressedLeaf::encode(&uniform(1)), 0)
            .unwrap();
        let b = pool
            .intern_hashed(CompressedLeaf::encode(&uniform(2)), 0)
            .unwrap();
        let c = pool
            .intern_hashed(CompressedLeaf::encode(&uniform(1)), 0)
            .unwrap();
        assert!(!a.shares_allocation(&b));
        assert!(a.shares_allocation(&c));
        assert_eq!(pool.stats().live_entries, 2);
        assert_eq!(pool.stats().charged_payload, 64);
    }

    #[test]
    fn edit_batch_preserves_snapshot_and_last_write_wins() {
        let mut pool = store(1024, 8);
        let original = pool.intern_dense(&uniform(7)).unwrap();
        let reader = original.clone();
        let edits = [(1, 0), (511, 255), (1, 3)];
        let changed = pool.edit_batch(&original, &edits).unwrap();
        assert!(!changed.shares_allocation(&original));
        assert_eq!(reader.leaf().decode(), uniform(7));
        assert_eq!(changed.leaf().get(1), Some(3));
        assert_eq!(changed.leaf().get(511), Some(255));
        assert!(
            pool.edit_batch(&changed, &[])
                .unwrap()
                .shares_allocation(&changed)
        );
        assert!(
            pool.edit_batch(&changed, &[(1, 4), (1, 3)])
                .unwrap()
                .shares_allocation(&changed)
        );
        let restored = pool.edit_batch(&changed, &[(1, 7), (511, 7)]).unwrap();
        assert!(restored.shares_allocation(&original));
    }

    #[test]
    fn edits_reject_before_publication() {
        let mut pool = store(32, 8);
        let original = pool.intern_dense(&uniform(7)).unwrap();
        let before = pool.stats();
        assert!(matches!(
            pool.edit_batch(&original, &[(0, 0), (LEAF_CELL_COUNT, 5)]),
            Err(StoreError::InvalidIndex)
        ));
        assert!(matches!(
            pool.edit_batch(&original, &[(0, 0)]),
            Err(StoreError::PayloadBudget { .. })
        ));
        assert_eq!(pool.stats(), before);
        assert_eq!(original.leaf().decode(), uniform(7));
        let mut other = store(1024, 8);
        assert!(matches!(
            other.edit_batch(&original, &[]),
            Err(StoreError::ForeignHandle)
        ));
        assert_eq!(other.stats().charged_payload, 0);
    }

    #[test]
    fn rounded_classes_and_zero_budgets() {
        let mut pool = store(1024, 8);
        let noise = std::array::from_fn(|i| (i % 256) as u8);
        let raw = pool.intern_dense(&noise).unwrap();
        assert_eq!(raw.leaf().encoded_len(), 516);
        assert_eq!(raw.charged_bytes(), 1024);
        assert!(matches!(
            pool.intern_dense(&uniform(1)),
            Err(StoreError::PayloadBudget { .. })
        ));
        let mut zero = store(0, 1);
        assert!(matches!(
            zero.intern_dense(&uniform(0)),
            Err(StoreError::PayloadBudget { .. })
        ));
        let mut no_index = store(1024, 0);
        assert!(matches!(
            no_index.intern_dense(&uniform(0)),
            Err(StoreError::IndexBudget)
        ));
    }

    #[test]
    fn handles_can_cross_threads_and_outlive_store() {
        let mut pool = store(64, 2);
        let original = pool.intern_dense(&uniform(17)).unwrap();
        let worker = original.clone();
        drop(original);
        thread::spawn(move || {
            assert_eq!(worker.leaf().get(511), Some(17));
            drop(worker);
        })
        .join()
        .unwrap();
        assert_eq!(pool.stats().charged_payload, 0);
        let later = pool.intern_dense(&uniform(5)).unwrap();
        drop(pool);
        assert_eq!(later.leaf().uniform_material(), Some(5));
    }

    #[test]
    fn seeded_batch_differential_against_dense() {
        let mut pool = store(8192, 16);
        let mut dense = uniform(0);
        let mut handle = pool.intern_dense(&dense).unwrap();
        let mut seed = 0x1234_abcd_u32;
        for round in 0..512 {
            let mut edits = [(0, 0); 32];
            for edit in &mut edits {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                *edit = (seed as usize % LEAF_CELL_COUNT, (seed >> 16) as u8);
                dense[edit.0] = edit.1;
            }
            let snapshot = handle.clone();
            let previous = snapshot.leaf().decode();
            handle = pool.edit_batch(&handle, &edits).unwrap();
            assert_eq!(handle.leaf().decode(), dense);
            assert_eq!(snapshot.leaf().decode(), previous);
            assert!(pool.stats().charged_payload <= 8192);
            assert!(pool.stats().indexed_entries <= 16);
            if round % 8 == 0 {
                pool.prune();
            }
        }
    }
}
