//! Fixed worker cache for complete, revision-bound direct paths.

use super::{
    CmAcousticBudget, CmAcousticError, CmAcousticIdentity, CmAcousticPath, CmAcousticPoint,
    CmAcousticQuery, CmAcousticUnavailable,
};

const MAX_ENTRIES: usize = 64;

/// Logical admission for an inline cache; it never owns snapshots or PCM.
#[derive(Clone, Copy, Debug)]
pub struct CmAcousticCacheLimits {
    /// Active entries, in `[1,64]`; full-cache eviction is deterministic round-robin.
    pub max_entries: usize,
    /// Budget for the complete inline owner, including inactive array slots.
    /// The fixed 64-slot allocation does not shrink when fewer entries are used.
    pub max_bytes: usize,
}

impl Default for CmAcousticCacheLimits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_bytes: 16 * 1024,
        }
    }
}

#[derive(Clone, Copy)]
struct Entry {
    listener: CmAcousticPoint,
    source: CmAcousticPoint,
    path: CmAcousticPath,
}

/// One requested direct path and whether this call reused complete geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CmCachedAcousticPath {
    /// The original complete path and its geometry/material identity.
    pub path: CmAcousticPath,
    /// A hit consumes a path slot but zero tree probes from the current budget.
    /// `path.tree_probes` retains the original trace's descriptive cost.
    pub cache_hit: bool,
}

/// Bounded worker cache of complete paths with no heap allocation.
///
/// Keys include the caller's scene/table identity, immutable snapshot revision,
/// registry, profile revision and both exact Q12 endpoints. Listener orientation
/// is deliberately absent: turning the head changes panning, not voxel geometry.
/// Unavailable paths are never cached. Revision changes miss automatically; old
/// entries remain bounded until replacement or explicit invalidation.
pub struct CmAcousticCache {
    entries: [Option<Entry>; MAX_ENTRIES],
    capacity: usize,
    next_replace: usize,
    hits: u64,
    misses: u64,
}

impl CmAcousticCache {
    /// Admit the complete fixed owner before any cache work is possible.
    pub fn new(limits: CmAcousticCacheLimits) -> Result<Self, CmAcousticError> {
        if limits.max_entries == 0
            || limits.max_entries > MAX_ENTRIES
            || limits.max_bytes < std::mem::size_of::<Self>()
            || limits.max_bytes > 128 * 1024
        {
            return Err(CmAcousticError::Budget);
        }
        Ok(Self {
            entries: [None; MAX_ENTRIES],
            capacity: limits.max_entries,
            next_replace: 0,
            hits: 0,
            misses: 0,
        })
    }

    /// Reuse an exact matching complete path or execute one bounded worker query.
    /// Every call consumes one path allowance, including cache hits. A miss still
    /// uses the caller's remaining tree-probe cap; failures are returned unchanged.
    pub fn trace(
        &mut self,
        query: &CmAcousticQuery<'_>,
        listener: CmAcousticPoint,
        source: CmAcousticPoint,
        budget: &mut CmAcousticBudget,
    ) -> Result<CmCachedAcousticPath, CmAcousticUnavailable> {
        let allowance = budget.reserve()?;
        if let Some(entry) = self.entries[..self.capacity]
            .iter()
            .flatten()
            .find(|entry| {
                entry.path.identity == query.identity
                    && entry.listener == listener
                    && entry.source == source
            })
        {
            self.hits = self.hits.saturating_add(1);
            return Ok(CmCachedAcousticPath {
                path: entry.path,
                cache_hit: true,
            });
        }
        self.misses = self.misses.saturating_add(1);
        let path = query.trace_reserved(listener, source, budget, allowance)?;
        let index = self.entries[..self.capacity]
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.next_replace);
        self.entries[index] = Some(Entry {
            listener,
            source,
            path,
        });
        self.next_replace = (index + 1) % self.capacity;
        Ok(CmCachedAcousticPath {
            path,
            cache_hit: false,
        })
    }

    /// Clear every retained key without allocating or dropping external owners.
    /// Counters remain cumulative; the replacement order restarts at slot zero.
    pub fn clear(&mut self) {
        self.entries.fill(None);
        self.next_replace = 0;
    }

    /// Explicitly evict a world/table instance when its owner replaces or closes it.
    pub fn invalidate_scene(&mut self, scene_id: u64) {
        for entry in &mut self.entries[..self.capacity] {
            if entry.is_some_and(|entry| entry.path.identity.scene_id == scene_id) {
                *entry = None;
            }
        }
    }

    /// Remove any entry for a scene whose immutable identities are no longer current.
    pub fn retain_identity(&mut self, identity: CmAcousticIdentity) {
        for entry in &mut self.entries[..self.capacity] {
            if entry.is_some_and(|entry| {
                entry.path.identity.scene_id == identity.scene_id && entry.path.identity != identity
            }) {
                *entry = None;
            }
        }
    }

    /// Occupied entries, never above the admitted capacity.
    pub fn retained_paths(&self) -> usize {
        self.entries[..self.capacity].iter().flatten().count()
    }

    /// Successful cache reuse count, saturating instead of wrapping.
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Lookup misses, including queries that subsequently returned unavailable.
    pub fn misses(&self) -> u64 {
        self.misses
    }

    /// Exact fixed inline payload; allocator headers and a caller's box are separate.
    pub fn allocated_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cm_acoustics::CmAcousticTable;
    use lithium_core::centimetres::{RegionKey, WorldVoxel};
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::{TreeLimits, TreeWorld};

    fn world() -> TreeWorld {
        let mut world = TreeWorld::new(
            RegistryKey([1; 32]),
            TreeLimits {
                leaf_bytes: 4096,
                leaf_entries: 16,
                branches: 64,
                regions: 4,
                edits: 64,
            },
        );
        world
            .fill_region(0, RegionKey::new([0; 3]).unwrap(), 0)
            .unwrap();
        world
    }

    fn point(x: i64) -> CmAcousticPoint {
        CmAcousticPoint::new(WorldVoxel::new([x, 1, 1]).unwrap(), [0; 3]).unwrap()
    }
    fn budget(probes: usize) -> CmAcousticBudget {
        CmAcousticBudget::new(1, probes, probes).unwrap()
    }

    #[test]
    fn exact_cache_hit_uses_no_tree_probes_and_capacity_evicts_deterministically() {
        let world = world();
        let snapshot = world.snapshot();
        let table = CmAcousticTable::new(snapshot.registry());
        let query = CmAcousticQuery::new(1, &snapshot, &table).unwrap();
        let mut cache = CmAcousticCache::new(CmAcousticCacheLimits {
            max_entries: 2,
            ..CmAcousticCacheLimits::default()
        })
        .unwrap();
        assert!(
            !cache
                .trace(&query, point(1), point(2), &mut budget(16))
                .unwrap()
                .cache_hit
        );
        let mut no_probes = budget(0);
        assert!(
            cache
                .trace(&query, point(1), point(2), &mut no_probes)
                .unwrap()
                .cache_hit
        );
        assert_eq!((no_probes.paths_used(), no_probes.probes_charged()), (1, 0));
        cache
            .trace(&query, point(1), point(3), &mut budget(16))
            .unwrap();
        cache
            .trace(&query, point(1), point(4), &mut budget(16))
            .unwrap();
        assert_eq!(cache.retained_paths(), 2);
        assert_eq!(
            cache.trace(&query, point(1), point(2), &mut budget(0)),
            Err(CmAcousticUnavailable::BudgetExceeded)
        );
        assert!(
            cache
                .trace(&query, point(1), point(3), &mut budget(0))
                .unwrap()
                .cache_hit
        );
        assert!(cache.allocated_bytes() <= 16 * 1024);
        assert_eq!(cache.hits(), 2);
    }

    #[test]
    fn revisions_and_scene_identity_miss_and_unavailable_never_populates() {
        let mut world = world();
        let first_snapshot = world.snapshot();
        let mut table = CmAcousticTable::new(first_snapshot.registry());
        table.set_material(5, [0.5; 3]).unwrap();
        let mut cache = CmAcousticCache::new(CmAcousticCacheLimits::default()).unwrap();
        let first = cache
            .trace(
                &CmAcousticQuery::new(1, &first_snapshot, &table).unwrap(),
                point(1),
                point(2),
                &mut budget(16),
            )
            .unwrap();
        table.set_material(5, [0.25; 3]).unwrap();
        assert!(
            !cache
                .trace(
                    &CmAcousticQuery::new(1, &first_snapshot, &table).unwrap(),
                    point(1),
                    point(2),
                    &mut budget(16)
                )
                .unwrap()
                .cache_hit
        );
        assert!(
            !cache
                .trace(
                    &CmAcousticQuery::new(2, &first_snapshot, &table).unwrap(),
                    point(1),
                    point(2),
                    &mut budget(16)
                )
                .unwrap()
                .cache_hit
        );
        world
            .fill_region(
                first_snapshot.revision(),
                RegionKey::new([0; 3]).unwrap(),
                5,
            )
            .unwrap();
        let next_snapshot = world.snapshot();
        let query = CmAcousticQuery::new(1, &next_snapshot, &table).unwrap();
        let next = cache
            .trace(&query, point(1), point(2), &mut budget(16))
            .unwrap();
        assert!(!next.cache_hit);
        assert_ne!(first.path.identity, next.path.identity);
        assert!(next.path.transfer.pressure_gain < 1.0);
        let count = cache.retained_paths();
        assert!(matches!(
            cache.trace(&query, point(1), point(600), &mut budget(16)),
            Err(CmAcousticUnavailable::Pending(_))
        ));
        assert_eq!(cache.retained_paths(), count);
        cache.retain_identity(next.path.identity);
        assert_eq!(cache.retained_paths(), 2);
        cache.invalidate_scene(2);
        assert_eq!(cache.retained_paths(), 1);
        cache.clear();
        assert_eq!(cache.retained_paths(), 0);
    }

    #[test]
    fn complete_inline_owner_is_admitted_before_use() {
        for limits in [
            CmAcousticCacheLimits {
                max_entries: 0,
                max_bytes: 16 * 1024,
            },
            CmAcousticCacheLimits {
                max_entries: 65,
                max_bytes: 16 * 1024,
            },
            CmAcousticCacheLimits {
                max_entries: 1,
                max_bytes: 1,
            },
        ] {
            assert!(matches!(
                CmAcousticCache::new(limits),
                Err(CmAcousticError::Budget)
            ));
        }
    }
}
