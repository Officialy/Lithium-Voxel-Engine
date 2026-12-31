//! Atomic materialization of a region from a bounded sequence of dense leaves.

use super::{
    BranchBudget, DenseLeaf, LEAF_CELL_COUNT, LEAF_EDGE_CM, LeafStore, Node, REGION_DEPTH,
    REGION_EDGE_CM, RegionKey, TreeError, TreeWorld, child_origin, pack_branch,
};
use crate::cm_scale::TREE_CHILD_COUNT;
use std::sync::Arc;

/// Number of node visits required by [`TreeWorld::generate_region`].
/// This includes every leaf and all internal levels, even for uniform output.
pub const REGION_GENERATION_WORK: usize =
    (TREE_CHILD_COUNT.pow(REGION_DEPTH as u32 + 1) - 1) / (TREE_CHILD_COUNT - 1);

impl TreeWorld {
    /// Materialize or replace a complete region at the expected revision.
    /// The callback receives each region-local leaf minimum in centimetres
    /// (0, 8, …, 504 per axis) in depth-first child order, x fastest at
    /// each level. Return materials indexed by `x + 8*y + 64*z` within the leaf.
    ///
    /// Supply at least [`REGION_GENERATION_WORK`] node visits. The caller
    /// is responsible for bounding work inside the callback. Leaf and branch
    /// budgets include the previous root until publication. Failure drops
    /// the staged tree and leaves the revision and directory unchanged.
    /// An identical replacement reuses the existing revision.
    pub fn generate_region(
        &mut self,
        expected: u64,
        region: RegionKey,
        work: usize,
        mut leaf: impl FnMut([u32; 3]) -> DenseLeaf,
    ) -> Result<u64, TreeError> {
        self.check_revision(expected)?;
        let previous = self.roots.get(&region);
        if previous.is_none() && self.roots.len() >= self.limits.regions {
            return Err(TreeError::RegionBudget);
        }
        if work < REGION_GENERATION_WORK {
            return Err(TreeError::WorkBudget);
        }

        // Air is only a staging baseline. An all-air result still has to
        // publish a known region when the previous directory had no entry.
        let root = generate_node(
            previous.unwrap_or(&Node::Uniform(0)),
            [0; 3],
            REGION_EDGE_CM,
            &mut leaf,
            &mut self.store,
            &self.branches,
        )?;
        let replacement = match root {
            Some(node) => node,
            None if previous.is_some() => return Ok(self.revision),
            None => Node::Uniform(0),
        };
        let next = self
            .revision
            .checked_add(1)
            .ok_or(TreeError::RevisionOverflow)?;
        Arc::make_mut(&mut self.roots).insert(region, replacement);
        self.revision = next;
        Ok(next)
    }
}

// None preserves the existing subtree, including its branch budget slots.
fn generate_node(
    previous: &Node,
    origin: [i64; 3],
    edge: i64,
    leaf: &mut impl FnMut([u32; 3]) -> DenseLeaf,
    store: &mut LeafStore,
    budget: &Arc<BranchBudget>,
) -> Result<Option<Node>, TreeError> {
    if edge == i64::from(LEAF_EDGE_CM) {
        let cells = leaf(origin.map(|v| v as u32));
        let material = cells[0];
        if cells == [material; LEAF_CELL_COUNT] {
            return Ok(match previous {
                Node::Uniform(old) if *old == material => None,
                _ => Some(Node::Uniform(material)),
            });
        }
        let handle = store.intern_dense(&cells)?;
        return Ok(match previous {
            Node::Leaf(old) if old.shares_allocation(&handle) => None,
            _ => Some(Node::Leaf(handle)),
        });
    }

    let child_edge = edge / 4;
    let mut children = std::array::from_fn(|index| previous.child(index));
    let mut changed = false;
    for (index, child) in children.iter_mut().enumerate() {
        let position = child_origin(origin, index, child_edge);
        if let Some(node) = generate_node(child, position, child_edge, leaf, store, budget)? {
            *child = node;
            changed = true;
        }
    }
    if changed {
        Ok(Some(pack_branch(children, edge, budget)?))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::centimetres::{RegionLocal, WorldVoxel};
    use crate::cm_store::{RegistryKey, StoreError};
    use crate::cm_tree::{CellBox, Query, TreeLimits};

    const LIMITS: TreeLimits = TreeLimits {
        leaf_bytes: 32,
        leaf_entries: 1,
        branches: 5,
        regions: 1,
        edits: 0,
    };

    #[test]
    fn preflight_precedes_callbacks_and_generated_air_is_known() {
        let mut world = TreeWorld::new(RegistryKey([1; 32]), LIMITS);
        let key = RegionKey::new([0; 3]).unwrap();
        let before = world.snapshot();
        assert_eq!(REGION_GENERATION_WORK, 266_305);
        let unexpected = |_| -> DenseLeaf { panic!("preflight rejection must precede generation") };
        assert_eq!(
            world.generate_region(1, key, REGION_GENERATION_WORK, unexpected),
            Err(TreeError::Conflict)
        );
        assert_eq!(
            world.generate_region(0, key, REGION_GENERATION_WORK - 1, unexpected),
            Err(TreeError::WorkBudget)
        );
        assert_eq!(
            world.generate_region(0, key, REGION_GENERATION_WORK, |_| [0; LEAF_CELL_COUNT]),
            Ok(1)
        );
        assert_eq!(before.region_uniform(key), Query::Pending(key));
        assert_eq!(world.snapshot().region_uniform(key), Query::Ready(Some(0)));
        let other = RegionKey::new([1, 0, 0]).unwrap();
        assert_eq!(
            world.generate_region(1, other, REGION_GENERATION_WORK, unexpected),
            Err(TreeError::RegionBudget)
        );
        assert_eq!(
            world.snapshot().region_uniform(other),
            Query::Pending(other)
        );
    }

    fn fixture(origin: [u32; 3]) -> DenseLeaf {
        let mut cells = [0; LEAF_CELL_COUNT];
        if origin == [0; 3] || origin == [504; 3] {
            cells[3 + 8 * 4 + 64 * 5] = 9;
        } else if origin[0] < 128 && origin[1] >= 384 && origin[2] < 128 {
            cells.fill(7);
        }
        cells
    }

    #[test]
    fn ordered_local_leaves_share_collapse_and_reuse_full_budgets() {
        let mut world = TreeWorld::new(RegistryKey([2; 32]), LIMITS);
        let key = RegionKey::new([-1, 0, 1]).unwrap();
        let mut calls = 0;
        let revision = world.generate_region(0, key, REGION_GENERATION_WORK, |origin| {
            assert!(origin.iter().all(|v| v.is_multiple_of(8)));
            let local = RegionLocal::new(origin.map(|v| v as u16)).unwrap();
            let ordinal = (0..REGION_DEPTH).fold(0, |rank, depth| {
                rank * TREE_CHILD_COUNT + usize::from(local.child_index(depth).unwrap())
            });
            assert_eq!(ordinal, calls);
            calls += 1;
            fixture(origin)
        });
        assert_eq!(revision, Ok(1));
        assert_eq!(calls, 262_144);
        assert_eq!(world.live_branches(), LIMITS.branches);
        assert_eq!(world.leaf_stats().live_entries, 1);
        assert_eq!(world.leaf_stats().charged_payload, LIMITS.leaf_bytes);
        let mixed = world.snapshot();
        let bounds = CellBox::new([-512, 0, 512], [0, 512, 1024]).unwrap();
        assert_eq!(
            mixed.present_count(bounds, 1),
            Query::Ready(128_u128.pow(3) + 2)
        );
        for coords in [[-509, 4, 517], [-5, 508, 1021]] {
            assert_eq!(
                mixed.voxel(WorldVoxel::new(coords).unwrap()),
                Query::Ready(9)
            );
        }
        assert_eq!(
            world.generate_region(1, key, REGION_GENERATION_WORK, fixture),
            Ok(1)
        );
        assert_eq!(
            world.generate_region(1, key, REGION_GENERATION_WORK, |_| [7; LEAF_CELL_COUNT]),
            Ok(2)
        );
        assert_eq!(world.snapshot().region_uniform(key), Query::Ready(Some(7)));
        assert_eq!(mixed.region_uniform(key), Query::Ready(None));
        drop(mixed);
        assert_eq!(world.live_branches(), 0);
        assert_eq!(world.leaf_stats().charged_payload, 0);
    }

    #[test]
    fn refusal_drops_staged_branches_and_leaves_without_replacing_the_root() {
        let key = RegionKey::new([0; 3]).unwrap();
        for (entries, bytes, error) in [
            (1, 64, TreeError::Leaf(StoreError::IndexBudget)),
            (
                2,
                32,
                TreeError::Leaf(StoreError::PayloadBudget {
                    used: 32,
                    requested: 32,
                    limit: 32,
                }),
            ),
            (2, 64, TreeError::BranchBudget),
        ] {
            let mut world = TreeWorld::new(
                RegistryKey([3; 32]),
                TreeLimits {
                    leaf_entries: entries,
                    leaf_bytes: bytes,
                    branches: 1,
                    ..LIMITS
                },
            );
            world.fill_region(0, key, 4).unwrap();
            let mut calls = 0;
            let result = world.generate_region(1, key, REGION_GENERATION_WORK, |[x, _, _]| {
                calls += 1;
                let mut cells = [0; LEAF_CELL_COUNT];
                cells[0] = if x < 32 { 1 } else { 2 };
                cells
            });
            assert_eq!(result, Err(error));
            // The first 32 cm branch was staged before entering its sibling.
            assert_eq!(
                calls,
                if error == TreeError::BranchBudget {
                    128
                } else {
                    65
                }
            );
            assert_eq!(world.snapshot().revision(), 1);
            assert_eq!(world.snapshot().region_uniform(key), Query::Ready(Some(4)));
            assert_eq!(world.live_branches(), 0);
            assert_eq!(world.leaf_stats().live_entries, 0);
            assert_eq!(world.leaf_stats().charged_payload, 0);
        }
    }
}
