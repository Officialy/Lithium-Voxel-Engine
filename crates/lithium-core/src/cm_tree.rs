//! Experimental exact centimetre world, backed by immutable Tree64 roots.
//!
//! Missing regions are unknown. In a materialized region every cell is
//! known; omitted branch children inherit an explicit uniform material.
//! This CPU layout is neither a disk format nor the GPU node ABI.

#[cfg(test)]
#[path = "cm_tree/fill_tests.rs"]
mod fill_tests;

#[path = "cm_tree/export.rs"]
mod export;
pub use export::{
    ExportBranch, ExportError, ExportLimits, ExportRef, ExportWindow, SnapshotExport,
};
#[path = "cm_tree/generate.rs"]
mod generate;
pub use generate::REGION_GENERATION_WORK;

use crate::centimetres::{RegionKey, RegionLocal, WorldVoxel};
use crate::cm_leaf::{CompressedLeaf, DenseLeaf};
use crate::cm_scale::{
    LEAF_CELL_COUNT, LEAF_EDGE_CM, REGION_DEPTH, REGION_EDGE_CM, WORLD_LIMIT_CM,
};
use crate::cm_store::{LeafHandle, LeafStore, RegistryKey, StoreError, StoreStats};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Exact query outcome. Missing materialization is never equivalent to air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query<T> {
    /// Exact result at the snapshot revision.
    Ready(T),
    /// A required region has not been materialized.
    Pending(RegionKey),
    /// The caller's bounded work allowance was exhausted.
    BudgetExceeded,
}

/// A checked half-open integer cell box. The upper world edge plus one
/// is allowed as an exclusive endpoint, not as a cell address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellBox {
    min: [i64; 3],
    max: [i64; 3],
}

impl CellBox {
    /// Reject reversed/empty boxes and endpoints outside the address domain.
    pub fn new(min: [i64; 3], max: [i64; 3]) -> Result<Self, TreeError> {
        if (0..3)
            .any(|i| min[i] >= max[i] || min[i] < -WORLD_LIMIT_CM || max[i] > WORLD_LIMIT_CM + 1)
        {
            return Err(TreeError::Bounds);
        }
        Ok(Self { min, max })
    }

    /// Exact number of addressed cells (u128 avoids whole-world overflow).
    pub fn volume(self) -> u128 {
        (0..3)
            .map(|i| (self.max[i] - self.min[i]) as u128)
            .product()
    }

    fn intersection(self, other: Self) -> Option<Self> {
        let min = std::array::from_fn(|i| self.min[i].max(other.min[i]));
        let max = std::array::from_fn(|i| self.max[i].min(other.max[i]));
        (0..3).all(|i| min[i] < max[i]).then_some(Self { min, max })
    }

    fn cube(origin: [i64; 3], edge: i64) -> Self {
        Self {
            min: origin,
            max: origin.map(|v| v + edge),
        }
    }
}

/// Failure before publication of a geometry edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeError {
    /// Invalid or out-of-domain query bounds.
    Bounds,
    /// Expected revision does not match the current revision.
    Conflict,
    /// An edit requires a region that has not been materialized.
    UnknownRegion(RegionKey),
    /// Limit on live immutable branch allocations reached.
    BranchBudget,
    /// Limit on materialized regions in the current directory reached.
    RegionBudget,
    /// Input edit count exceeds the configured transaction limit.
    EditBudget,
    /// Caller-supplied fill or generation work allowance was exhausted.
    WorkBudget,
    /// Leaf payload/index admission failure.
    Leaf(StoreError),
    /// Revision counter cannot advance.
    RevisionOverflow,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for TreeError {}
impl From<StoreError> for TreeError {
    fn from(value: StoreError) -> Self {
        Self::Leaf(value)
    }
}

/// Separate logical admission limits; not a total process memory cap.
#[derive(Clone, Copy, Debug)]
pub struct TreeLimits {
    /// Rounded live unique leaf payload budget.
    pub leaf_bytes: usize,
    /// Weak interner index entry cap.
    pub leaf_entries: usize,
    /// Live immutable branch allocation cap, including old snapshots.
    pub branches: usize,
    /// Current directory's materialized-region cap.
    pub regions: usize,
    /// Maximum input cells in one atomic edit transaction.
    pub edits: usize,
}

struct BranchBudget {
    limit: usize,
    live: AtomicUsize,
}

impl BranchBudget {
    fn reserve(&self) -> Result<(), TreeError> {
        let mut live = self.live.load(Ordering::Relaxed);
        loop {
            if live >= self.limit {
                return Err(TreeError::BranchBudget);
            }
            match self.live.compare_exchange_weak(
                live,
                live + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Ok(()),
                Err(current) => live = current,
            }
        }
    }
}

#[derive(Clone)]
enum Node {
    Uniform(u8),
    Leaf(LeafHandle),
    Branch(Arc<Branch>),
}

struct Branch {
    default: u8,
    mask: u64,
    children: Box<[Node]>,
    present: u32,
    budget: Arc<BranchBudget>,
}

impl Drop for Branch {
    fn drop(&mut self) {
        self.budget.live.fetch_sub(1, Ordering::Relaxed);
    }
}

fn child_rank(mask: u64, index: usize) -> usize {
    (mask & ((1_u64 << index) - 1)).count_ones() as usize
}

impl Branch {
    fn child(&self, index: usize) -> Node {
        if self.mask & (1_u64 << index) == 0 {
            Node::Uniform(self.default)
        } else {
            self.children[child_rank(self.mask, index)].clone()
        }
    }
}

fn cube_cells(edge: i64) -> u32 {
    (edge * edge * edge) as u32
}

impl Node {
    fn present(&self, edge: i64) -> u32 {
        match self {
            Self::Uniform(0) => 0,
            Self::Uniform(_) => cube_cells(edge),
            Self::Leaf(h) => h.leaf().present_count(),
            Self::Branch(b) => b.present,
        }
    }

    fn get(&self, local: RegionLocal, depth: u8) -> u8 {
        match self {
            Self::Uniform(m) => *m,
            Self::Leaf(h) => h
                .leaf()
                .get(local.leaf_index())
                .expect("valid region local"),
            Self::Branch(b) => {
                let index = usize::from(local.child_index(depth).expect("internal depth"));
                // Avoid cloning Arc handles on read paths.
                if b.mask & (1_u64 << index) == 0 {
                    b.default
                } else {
                    b.children[child_rank(b.mask, index)].get(local, depth + 1)
                }
            }
        }
    }

    fn child(&self, index: usize) -> Self {
        match self {
            Self::Uniform(m) => Self::Uniform(*m),
            Self::Branch(b) => b.child(index),
            Self::Leaf(_) => unreachable!("leaf at internal depth"),
        }
    }
}

// Canonical local representation: most frequent uniform child is the
// default (lowest material ID on ties). Mixed children are exceptions.
// If all children are mixed the default is zero and every bit is present.
fn pack_branch(
    children: [Node; 64],
    edge: i64,
    budget: &Arc<BranchBudget>,
) -> Result<Node, TreeError> {
    let mut frequencies = [0_u8; 256];
    for child in &children {
        if let Node::Uniform(m) = child {
            frequencies[usize::from(*m)] += 1;
        }
    }
    let mut default = 0;
    let mut best = 0;
    for (m, &frequency) in frequencies.iter().enumerate() {
        if frequency > best {
            best = frequency;
            default = m as u8;
        }
    }
    if best == 64 {
        return Ok(Node::Uniform(default));
    }
    let present = children.iter().map(|n| n.present(edge / 4)).sum();
    let mut mask = 0;
    let mut compact = Vec::with_capacity(64 - usize::from(best));
    for (index, child) in children.into_iter().enumerate() {
        if !matches!(&child, Node::Uniform(m) if *m == default) {
            mask |= 1_u64 << index;
            compact.push(child);
        }
    }
    budget.reserve()?;
    Ok(Node::Branch(Arc::new(Branch {
        default,
        mask,
        children: compact.into_boxed_slice(),
        present,
        budget: Arc::clone(budget),
    })))
}

fn rewrite(
    node: &Node,
    depth: u8,
    edge: i64,
    edits: &[(RegionLocal, u8)],
    store: &mut LeafStore,
    budget: &Arc<BranchBudget>,
) -> Result<Node, TreeError> {
    if depth == REGION_DEPTH {
        let mut dense: DenseLeaf = match node {
            Node::Uniform(m) => [*m; LEAF_CELL_COUNT],
            Node::Leaf(h) => h.leaf().decode(),
            Node::Branch(_) => unreachable!("branch at leaf depth"),
        };
        for &(local, material) in edits {
            dense[local.leaf_index()] = material;
        }
        let encoded = CompressedLeaf::encode(&dense);
        return match encoded.uniform_material() {
            Some(m) => Ok(Node::Uniform(m)),
            None => Ok(Node::Leaf(store.intern(encoded)?)),
        };
    }
    let mut groups: [Vec<(RegionLocal, u8)>; 64] = std::array::from_fn(|_| Vec::new());
    for &(local, material) in edits {
        let index = usize::from(local.child_index(depth).expect("internal depth"));
        groups[index].push((local, material));
    }
    let mut children = std::array::from_fn(|index| node.child(index));
    for (index, group) in groups.iter().enumerate() {
        if !group.is_empty() {
            children[index] = rewrite(&children[index], depth + 1, edge / 4, group, store, budget)?;
        }
    }
    pack_branch(children, edge, budget)
}

fn child_origin(origin: [i64; 3], index: usize, edge: i64) -> [i64; 3] {
    [
        origin[0] + (index & 3) as i64 * edge,
        origin[1] + ((index >> 2) & 3) as i64 * edge,
        origin[2] + (index >> 4) as i64 * edge,
    ]
}

fn count_node(
    node: &Node,
    origin: [i64; 3],
    edge: i64,
    query: CellBox,
    work: &mut usize,
) -> Option<u128> {
    let cube = CellBox::cube(origin, edge);
    let Some(overlap) = cube.intersection(query) else {
        return Some(0);
    };
    *work = work.checked_sub(1)?;
    if overlap == cube {
        return Some(u128::from(node.present(edge)));
    }
    match node {
        Node::Uniform(m) => Some(if *m == 0 { 0 } else { overlap.volume() }),
        Node::Leaf(h) => {
            // One leaf visit charges at most 512 bounded cell checks.
            let mask = h.leaf().presence_mask();
            let mut total = 0;
            for z in overlap.min[2]..overlap.max[2] {
                for y in overlap.min[1]..overlap.max[1] {
                    for x in overlap.min[0]..overlap.max[0] {
                        let bit = (x - origin[0]) + i64::from(LEAF_EDGE_CM) * (y - origin[1]);
                        total += u128::from((mask[(z - origin[2]) as usize] >> bit) & 1);
                    }
                }
            }
            Some(total)
        }
        Node::Branch(b) => {
            let child_edge = edge / 4;
            let mut total = 0;
            for index in 0..64 {
                let p = child_origin(origin, index, child_edge);
                let Some(part) = CellBox::cube(p, child_edge).intersection(overlap) else {
                    continue;
                };
                if b.mask & (1_u64 << index) == 0 {
                    *work = work.checked_sub(1)?;
                    if b.default != 0 {
                        total += part.volume();
                    }
                } else {
                    total += count_node(
                        &b.children[child_rank(b.mask, index)],
                        p,
                        child_edge,
                        part,
                        work,
                    )?;
                }
            }
            Some(total)
        }
    }
}

// Return None if the requested fill changes no cells. Whole-subtree
// replacement is constant work; only boundary leaves are decoded.
struct FillContext<'a> {
    material: u8,
    work: usize,
    store: &'a mut LeafStore,
    budget: &'a Arc<BranchBudget>,
}

fn fill_node(
    node: &Node,
    origin: [i64; 3],
    edge: i64,
    query: CellBox,
    ctx: &mut FillContext<'_>,
) -> Result<Option<Node>, TreeError> {
    let cube = CellBox::cube(origin, edge);
    let Some(overlap) = cube.intersection(query) else {
        return Ok(None);
    };
    ctx.work = ctx.work.checked_sub(1).ok_or(TreeError::WorkBudget)?;
    let material = ctx.material;
    if matches!(node, Node::Uniform(m) if *m == material) {
        return Ok(None);
    }
    if overlap == cube {
        return Ok(Some(Node::Uniform(material)));
    }
    if edge == i64::from(LEAF_EDGE_CM) {
        let previous = match node {
            Node::Uniform(m) => [*m; LEAF_CELL_COUNT],
            Node::Leaf(h) => h.leaf().decode(),
            Node::Branch(_) => unreachable!("branch at leaf depth"),
        };
        let mut dense = previous;
        for z in overlap.min[2]..overlap.max[2] {
            for y in overlap.min[1]..overlap.max[1] {
                for x in overlap.min[0]..overlap.max[0] {
                    let local = [x - origin[0], y - origin[1], z - origin[2]];
                    let index = (local[0] + 8 * local[1] + 64 * local[2]) as usize;
                    dense[index] = material;
                }
            }
        }
        if dense == previous {
            return Ok(None);
        }
        let encoded = CompressedLeaf::encode(&dense);
        return match encoded.uniform_material() {
            Some(m) => Ok(Some(Node::Uniform(m))),
            None => Ok(Some(Node::Leaf(ctx.store.intern(encoded)?))),
        };
    }
    let child_edge = edge / 4;
    let mut children = std::array::from_fn(|index| node.child(index));
    let mut changed = false;
    for (index, child) in children.iter_mut().enumerate() {
        let p = child_origin(origin, index, child_edge);
        if let Some(replacement) = fill_node(child, p, child_edge, overlap, ctx)? {
            *child = replacement;
            changed = true;
        }
    }
    if changed {
        Ok(Some(pack_branch(children, edge, ctx.budget)?))
    } else {
        Ok(None)
    }
}

type Directory = BTreeMap<RegionKey, Node>;

/// Immutable, revision-consistent world view. Clone is O(1); edits share
/// unaffected branches but copy the directory on publication.
#[derive(Clone)]
pub struct TreeSnapshot {
    revision: u64,
    registry: RegistryKey,
    roots: Arc<Directory>,
}

/// A known uniform subtree, or one sampled cell of a mixed leaf.
pub(crate) struct RayBlock {
    pub(crate) origin: [i64; 3],
    pub(crate) edge: i64,
    pub(crate) material: u8,
}

impl TreeSnapshot {
    pub(crate) fn ray_block(&self, point: WorldVoxel, work: &mut usize) -> Query<RayBlock> {
        let (key, local) = point.split();
        if *work == 0 {
            return Query::BudgetExceeded;
        }
        let Some(mut node) = self.roots.get(&key) else {
            *work -= 1;
            return Query::Pending(key);
        };
        let mut origin = key.components().map(|v| v * REGION_EDGE_CM);
        let mut edge = REGION_EDGE_CM;
        let mut depth = 0;
        loop {
            let Some(remaining) = work.checked_sub(1) else {
                return Query::BudgetExceeded;
            };
            *work = remaining;
            match node {
                Node::Uniform(material) => {
                    return Query::Ready(RayBlock {
                        origin,
                        edge,
                        material: *material,
                    });
                }
                Node::Leaf(handle) => {
                    return Query::Ready(RayBlock {
                        origin: point.cm(),
                        edge: 1,
                        material: handle
                            .leaf()
                            .get(local.leaf_index())
                            .expect("valid region local"),
                    });
                }
                Node::Branch(branch) => {
                    let index = usize::from(local.child_index(depth).expect("internal tree depth"));
                    edge /= 4;
                    origin = child_origin(origin, index, edge);
                    depth += 1;
                    if branch.mask & (1_u64 << index) == 0 {
                        let Some(remaining) = work.checked_sub(1) else {
                            return Query::BudgetExceeded;
                        };
                        *work = remaining;
                        return Query::Ready(RayBlock {
                            origin,
                            edge,
                            material: branch.default,
                        });
                    }
                    node = &branch.children[child_rank(branch.mask, index)];
                }
            }
        }
    }

    /// Revision of this view.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Material semantics pinned by this snapshot, including after its
    /// originating world is dropped. This is not a unique world identity.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Exact material query (zero means known air).
    pub fn voxel(&self, point: WorldVoxel) -> Query<u8> {
        let (key, local) = point.split();
        match self.roots.get(&key) {
            Some(node) => Query::Ready(node.get(local, 0)),
            None => Query::Pending(key),
        }
    }

    /// Count non-air cells in an exact integer box. This is not a
    /// physical-solid predicate. Work counts intersected nodes/regions;
    /// each leaf visit can inspect up to 512 cells. No partial result.
    pub fn present_count(&self, bounds: CellBox, mut work: usize) -> Query<u128> {
        let start = bounds.min.map(|v| v.div_euclid(REGION_EDGE_CM));
        let end = bounds.max.map(|v| (v - 1).div_euclid(REGION_EDGE_CM));
        let mut count = 0;
        for z in start[2]..=end[2] {
            for y in start[1]..=end[1] {
                for x in start[0]..=end[0] {
                    if work == 0 {
                        return Query::BudgetExceeded;
                    }
                    let key = RegionKey::new([x, y, z]).expect("validated query domain");
                    let Some(node) = self.roots.get(&key) else {
                        return Query::Pending(key);
                    };
                    let origin = [x, y, z].map(|v| v * REGION_EDGE_CM);
                    let Some(part) = count_node(node, origin, REGION_EDGE_CM, bounds, &mut work)
                    else {
                        return Query::BudgetExceeded;
                    };
                    count += part;
                }
            }
        }
        Query::Ready(count)
    }

    /// Uniform material of a materialized root, None if mixed.
    pub fn region_uniform(&self, key: RegionKey) -> Query<Option<u8>> {
        match self.roots.get(&key) {
            None => Query::Pending(key),
            Some(Node::Uniform(m)) => Query::Ready(Some(*m)),
            Some(_) => Query::Ready(None),
        }
    }

    /// Can a region's immutable geometry be reused between two snapshots?
    ///
    /// Both snapshots must have the same registry and either the same
    /// uniform material or a shared root allocation. A rebuilt mixed root
    /// conservatively returns false even if all cells match. A missing
    /// root on either side returns [`Query::Pending`].
    pub fn shares_region(&self, other: &Self, key: RegionKey) -> Query<bool> {
        let (Some(a), Some(b)) = (self.roots.get(&key), other.roots.get(&key)) else {
            return Query::Pending(key);
        };
        Query::Ready(
            self.registry == other.registry
                && match (a, b) {
                    (Node::Uniform(a), Node::Uniform(b)) => a == b,
                    (Node::Branch(a), Node::Branch(b)) => Arc::ptr_eq(a, b),
                    (Node::Leaf(a), Node::Leaf(b)) => a.shares_allocation(b),
                    _ => false,
                },
        )
    }
}

/// Single-writer experimental world. Immutable snapshots can be read on
/// other threads. A transaction either publishes all affected roots or none.
pub struct TreeWorld {
    roots: Arc<Directory>,
    revision: u64,
    store: LeafStore,
    branches: Arc<BranchBudget>,
    limits: TreeLimits,
}

impl TreeWorld {
    /// Start with no materialized regions (unknown, not air).
    pub fn new(registry: RegistryKey, limits: TreeLimits) -> Self {
        Self {
            roots: Arc::new(BTreeMap::new()),
            revision: 0,
            store: LeafStore::new(registry, limits.leaf_bytes, limits.leaf_entries),
            branches: Arc::new(BranchBudget {
                limit: limits.branches,
                live: AtomicUsize::new(0),
            }),
            limits,
        }
    }

    /// Capture an immutable view.
    pub fn snapshot(&self) -> TreeSnapshot {
        TreeSnapshot {
            revision: self.revision,
            registry: self.store.registry(),
            roots: Arc::clone(&self.roots),
        }
    }

    /// Number of currently live branch allocations including snapshots.
    pub fn live_branches(&self) -> usize {
        self.branches.live.load(Ordering::Relaxed)
    }

    /// Leaf interner accounting including old snapshot references.
    pub fn leaf_stats(&self) -> StoreStats {
        self.store.stats()
    }

    /// Explicitly materialize or replace a region with a uniform material.
    /// This is a destructive region fill, not eviction or procedural loading.
    pub fn fill_region(
        &mut self,
        expected: u64,
        key: RegionKey,
        material: u8,
    ) -> Result<u64, TreeError> {
        self.check_revision(expected)?;
        if matches!(self.roots.get(&key), Some(Node::Uniform(m)) if *m == material) {
            return Ok(self.revision);
        }
        if !self.roots.contains_key(&key) && self.roots.len() >= self.limits.regions {
            return Err(TreeError::RegionBudget);
        }
        let next = self
            .revision
            .checked_add(1)
            .ok_or(TreeError::RevisionOverflow)?;
        Arc::make_mut(&mut self.roots).insert(key, Node::Uniform(material));
        self.revision = next;
        Ok(next)
    }

    /// Atomically fill a half-open box within materialized regions.
    /// Whole covered subtrees are replaced by uniform nodes without
    /// enumerating cells. Work counts intersected nodes, with at most
    /// 512 cell writes per partial leaf. Failure publishes no roots.
    pub fn fill_box(
        &mut self,
        expected: u64,
        bounds: CellBox,
        material: u8,
        work: usize,
    ) -> Result<u64, TreeError> {
        self.check_revision(expected)?;
        let start = bounds.min.map(|v| v.div_euclid(REGION_EDGE_CM));
        let end = bounds.max.map(|v| (v - 1).div_euclid(REGION_EDGE_CM));
        let mut staged = Vec::new();
        let mut ctx = FillContext {
            material,
            work,
            store: &mut self.store,
            budget: &self.branches,
        };
        for z in start[2]..=end[2] {
            for y in start[1]..=end[1] {
                for x in start[0]..=end[0] {
                    if ctx.work == 0 {
                        return Err(TreeError::WorkBudget);
                    }
                    let key = RegionKey::new([x, y, z]).expect("validated fill domain");
                    let root = self.roots.get(&key).ok_or(TreeError::UnknownRegion(key))?;
                    let origin = [x, y, z].map(|v| v * REGION_EDGE_CM);
                    if let Some(node) = fill_node(root, origin, REGION_EDGE_CM, bounds, &mut ctx)? {
                        staged.push((key, node));
                    }
                }
            }
        }
        if staged.is_empty() {
            return Ok(self.revision);
        }
        let next = self
            .revision
            .checked_add(1)
            .ok_or(TreeError::RevisionOverflow)?;
        let roots = Arc::make_mut(&mut self.roots);
        for (key, replacement) in staged {
            roots.insert(key, replacement);
        }
        self.revision = next;
        Ok(next)
    }

    fn check_revision(&self, expected: u64) -> Result<(), TreeError> {
        if expected == self.revision {
            Ok(())
        } else {
            Err(TreeError::Conflict)
        }
    }

    /// Atomically apply a bounded set of cell edits across known regions.
    /// Duplicate cells are last-write-wins; no-op batches do not advance
    /// the revision. Unknown input, conflict or admission failure publishes
    /// nothing. Weak cache metadata may be reclaimed/retained on failure.
    pub fn edit(&mut self, expected: u64, edits: &[(WorldVoxel, u8)]) -> Result<u64, TreeError> {
        self.check_revision(expected)?;
        if edits.len() > self.limits.edits {
            return Err(TreeError::EditBudget);
        }
        let mut final_edits = BTreeMap::new();
        for &(point, material) in edits {
            final_edits.insert(point, material);
        }
        let mut groups: BTreeMap<RegionKey, Vec<(RegionLocal, u8)>> = BTreeMap::new();
        for (point, material) in final_edits {
            let (key, local) = point.split();
            let root = self.roots.get(&key).ok_or(TreeError::UnknownRegion(key))?;
            if root.get(local, 0) != material {
                groups.entry(key).or_default().push((local, material));
            }
        }
        if groups.is_empty() {
            return Ok(self.revision);
        }
        let next = self
            .revision
            .checked_add(1)
            .ok_or(TreeError::RevisionOverflow)?;
        // Old roots remain held until every replacement has been admitted.
        // Any error drops staged nodes and their charges before returning.
        let mut staged = Vec::with_capacity(groups.len());
        for (key, group) in groups {
            let root = self.roots.get(&key).expect("prevalidated region");
            let replacement = rewrite(
                root,
                0,
                REGION_EDGE_CM,
                &group,
                &mut self.store,
                &self.branches,
            )?;
            staged.push((key, replacement));
        }
        let roots = Arc::make_mut(&mut self.roots);
        for (key, replacement) in staged {
            roots.insert(key, replacement);
        }
        self.revision = next;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> TreeWorld {
        TreeWorld::new(
            RegistryKey([1; 32]),
            TreeLimits {
                leaf_bytes: 4 << 20,
                leaf_entries: 8192,
                branches: 16384,
                regions: 64,
                edits: 20000,
            },
        )
    }

    fn point(x: i64, y: i64, z: i64) -> WorldVoxel {
        WorldVoxel::new([x, y, z]).unwrap()
    }

    fn key(x: i64, y: i64, z: i64) -> RegionKey {
        RegionKey::new([x, y, z]).unwrap()
    }

    fn fill(w: &mut TreeWorld, k: RegionKey, m: u8) {
        w.fill_region(w.snapshot().revision(), k, m).unwrap();
    }

    #[test]
    fn region_reuse_checks_materialization_registry_and_root_identity() {
        let left = key(-1, 0, 0);
        let right = key(0, 0, 0);
        let mut w = world();
        let missing = w.snapshot();
        fill(&mut w, left, 1);
        let filled = w.snapshot();
        assert_eq!(missing.shares_region(&filled, left), Query::Pending(left));
        assert_eq!(filled.shares_region(&missing, left), Query::Pending(left));
        assert_eq!(filled.shares_region(&filled, right), Query::Pending(right));

        let mut other = TreeWorld::new(RegistryKey([2; 32]), w.limits);
        fill(&mut other, left, 1);
        assert_eq!(filled.revision(), other.snapshot().revision());
        assert_eq!(
            filled.shares_region(&other.snapshot(), left),
            Query::Ready(false)
        );

        let p = point(-1, 0, 0);
        w.edit(filled.revision(), &[(p, 2)]).unwrap();
        let mixed = w.snapshot();
        assert_eq!(mixed.shares_region(&filled, left), Query::Ready(false));
        fill(&mut w, right, 1);
        fill(&mut w, right, 2);
        assert_eq!(w.snapshot().shares_region(&mixed, left), Query::Ready(true));
        fill(&mut w, left, 1);
        assert_eq!(
            w.snapshot().shares_region(&filled, left),
            Query::Ready(true)
        );
        w.edit(w.snapshot().revision(), &[(p, 2)]).unwrap();
        assert_eq!(
            w.snapshot().shares_region(&mixed, left),
            Query::Ready(false)
        );
    }

    #[test]
    fn unknown_air_and_uniform_root() {
        let mut w = world();
        let k = key(0, 0, 0);
        let bounds = CellBox::new([0; 3], [512; 3]).unwrap();
        assert_eq!(w.snapshot().voxel(WorldVoxel::ZERO), Query::Pending(k));
        assert_eq!(w.snapshot().present_count(bounds, 1), Query::Pending(k));
        fill(&mut w, k, 7);
        assert_eq!(
            w.snapshot().present_count(bounds, 1),
            Query::Ready(134217728)
        );
        assert_eq!(w.live_branches(), 0);
        assert_eq!(w.leaf_stats().charged_payload, 0);
        fill(&mut w, k, 0);
        assert_eq!(w.snapshot().voxel(WorldVoxel::ZERO), Query::Ready(0));
        assert_eq!(w.snapshot().present_count(bounds, 1), Query::Ready(0));
    }

    #[test]
    fn isolated_corner_and_collapse() {
        let mut w = world();
        let k = key(0, 0, 0);
        fill(&mut w, k, 7);
        let p = point(511, 511, 511);
        let rev = w.edit(1, &[(p, 0)]).unwrap();
        assert_eq!(w.live_branches(), 3);
        assert_eq!(w.leaf_stats().live_entries, 1);
        assert_eq!(w.snapshot().voxel(p), Query::Ready(0));
        assert_eq!(w.snapshot().voxel(point(510, 511, 511)), Query::Ready(7));
        assert_eq!(
            w.snapshot()
                .present_count(CellBox::new([0; 3], [512; 3]).unwrap(), 1),
            Query::Ready(134217727)
        );
        w.edit(rev, &[(p, 7)]).unwrap();
        assert_eq!(w.snapshot().region_uniform(k), Query::Ready(Some(7)));
        assert_eq!(w.live_branches(), 0);
        assert_eq!(w.leaf_stats().charged_payload, 0);
    }

    #[test]
    fn seams_and_snapshot_isolation() {
        let mut w = world();
        for x in -1..=1 {
            fill(&mut w, key(x, 0, 0), 0);
        }
        let old = w.snapshot();
        let edits = [-1, 0, 511, 512].map(|x| (point(x, 0, 0), 8));
        let next = w.edit(old.revision(), &edits).unwrap();
        assert_eq!(next, old.revision() + 1);
        for (p, _) in edits {
            assert_eq!(old.voxel(p), Query::Ready(0));
            assert_eq!(w.snapshot().voxel(p), Query::Ready(8));
        }
        assert_eq!(
            w.snapshot()
                .present_count(CellBox::new([-1, 0, 0], [513, 1, 1]).unwrap(), 100),
            Query::Ready(4)
        );
        let held = w.snapshot();
        for x in -1..=1 {
            fill(&mut w, key(x, 0, 0), 0);
        }
        assert!(w.live_branches() > 0);
        assert_eq!(held.voxel(point(-1, 0, 0)), Query::Ready(8));
        drop(held);
        assert_eq!(w.live_branches(), 0);
        assert_eq!(w.leaf_stats().charged_payload, 0);
    }

    #[test]
    fn atomic_failure_and_conflict() {
        let mut w = world();
        fill(&mut w, key(0, 0, 0), 0);
        let p = point(1, 0, 0);
        let missing = point(512, 0, 0);
        assert_eq!(
            w.edit(1, &[(p, 7), (missing, 9)]),
            Err(TreeError::UnknownRegion(key(1, 0, 0)))
        );
        assert_eq!(w.snapshot().voxel(p), Query::Ready(0));
        assert_eq!(w.edit(0, &[(p, 1)]), Err(TreeError::Conflict));
        assert_eq!(w.edit(1, &[(p, 9), (p, 0)]), Ok(1));
        fill(&mut w, key(1, 0, 0), 0);
        let mut limited = TreeWorld::new(
            RegistryKey([1; 32]),
            TreeLimits {
                branches: 3,
                ..w.limits
            },
        );
        fill(&mut limited, key(0, 0, 0), 0);
        fill(&mut limited, key(1, 0, 0), 0);
        assert_eq!(
            limited.edit(2, &[(p, 7), (missing, 9)]),
            Err(TreeError::BranchBudget)
        );
        assert_eq!(limited.snapshot().revision(), 2);
        assert_eq!(limited.snapshot().voxel(p), Query::Ready(0));
        assert_eq!(limited.snapshot().voxel(missing), Query::Ready(0));
        assert_eq!(limited.live_branches(), 0);
        assert_eq!(limited.leaf_stats().charged_payload, 0);
    }

    #[test]
    fn leaf_budget_rollback_and_region_cap() {
        let mut w = TreeWorld::new(
            RegistryKey([1; 32]),
            TreeLimits {
                leaf_bytes: 32,
                leaf_entries: 4,
                branches: 16,
                regions: 2,
                edits: 4,
            },
        );
        fill(&mut w, key(0, 0, 0), 0);
        fill(&mut w, key(1, 0, 0), 0);
        assert_eq!(
            w.fill_region(2, key(2, 0, 0), 0),
            Err(TreeError::RegionBudget)
        );
        assert!(matches!(
            w.edit(2, &[(point(0, 0, 0), 7), (point(512, 0, 0), 8)]),
            Err(TreeError::Leaf(StoreError::PayloadBudget { .. }))
        ));
        assert_eq!(w.snapshot().revision(), 2);
        assert_eq!(w.snapshot().voxel(point(0, 0, 0)), Query::Ready(0));
        assert_eq!(w.live_branches(), 0);
        assert_eq!(w.leaf_stats().charged_payload, 0);
        assert_eq!(
            w.edit(2, &[(WorldVoxel::ZERO, 1); 5]),
            Err(TreeError::EditBudget)
        );
    }

    #[test]
    fn exact_bounds_and_work_limit() {
        let mut w = world();
        fill(&mut w, key(0, 0, 0), 4);
        assert_eq!(
            w.snapshot()
                .present_count(CellBox::new([1; 3], [9; 3]).unwrap(), 1),
            Query::Ready(512)
        );
        assert_eq!(
            w.snapshot()
                .present_count(CellBox::new([0; 3], [513, 1, 1]).unwrap(), 1),
            Query::BudgetExceeded
        );
        assert_eq!(
            w.snapshot()
                .present_count(CellBox::new([0; 3], [513, 1, 1]).unwrap(), 2),
            Query::Pending(key(1, 0, 0))
        );
        assert_eq!(CellBox::new([0; 3], [0; 3]), Err(TreeError::Bounds));
        let p = point(WORLD_LIMIT_CM, WORLD_LIMIT_CM, WORLD_LIMIT_CM);
        fill(&mut w, p.split().0, 2);
        assert_eq!(
            w.snapshot().present_count(
                CellBox::new([WORLD_LIMIT_CM; 3], [WORLD_LIMIT_CM + 1; 3]).unwrap(),
                1
            ),
            Query::Ready(1)
        );
    }

    #[test]
    fn rank_all_indices_and_masks() {
        let mut mask = 0x1234_5678_9abc_def0_u64;
        for _ in 0..1024 {
            for i in 0..64 {
                let oracle = (0..i).filter(|&j| mask & (1_u64 << j) != 0).count();
                assert_eq!(child_rank(mask, i), oracle);
            }
            mask ^= mask << 13;
            mask ^= mask >> 7;
            mask ^= mask << 17;
        }
    }

    #[test]
    fn ten_thousand_edits_and_box_counts_against_dense() {
        let mut w = world();
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    fill(&mut w, key(x, y, z), 0);
                }
            }
        }
        let mut dense = [0_u8; 4096];
        let mut seed = 0x9876_5432_u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for _ in 0..100 {
            let mut edits = Vec::new();
            for _ in 0..100 {
                let i = random() as usize % 4096;
                let m = (random() % 8) as u8;
                dense[i] = m;
                edits.push((
                    point(
                        (i % 16) as i64 - 8,
                        ((i / 16) % 16) as i64 - 8,
                        (i / 256) as i64 - 8,
                    ),
                    m,
                ));
            }
            w.edit(w.snapshot().revision(), &edits).unwrap();
            let snap = w.snapshot();
            for (i, &m) in dense.iter().enumerate() {
                assert_eq!(
                    snap.voxel(point(
                        (i % 16) as i64 - 8,
                        ((i / 16) % 16) as i64 - 8,
                        (i / 256) as i64 - 8
                    )),
                    Query::Ready(m)
                );
            }
            let a = std::array::from_fn(|_| (random() % 16) as i64 - 8);
            let b = std::array::from_fn(|i| a[i] + 1 + (random() % (8 - a[i]) as u32) as i64);
            let mut expected = 0;
            for z in a[2]..b[2] {
                for y in a[1]..b[1] {
                    for x in a[0]..b[0] {
                        expected += u128::from(
                            dense[((x + 8) + 16 * (y + 8) + 256 * (z + 8)) as usize] != 0,
                        );
                    }
                }
            }
            assert_eq!(
                snap.present_count(CellBox::new(a, b).unwrap(), 4096),
                Query::Ready(expected)
            );
        }
    }

    #[test]
    fn hierarchical_fill_and_thin_wall() {
        let mut w = world();
        fill(&mut w, key(0, 0, 0), 0);
        let cube = CellBox::new([0; 3], [100; 3]).unwrap();
        let rev = w.fill_box(1, cube, 4, 100_000).unwrap();
        assert_eq!(
            w.snapshot().present_count(cube, 100_000),
            Query::Ready(1_000_000)
        );
        let wall = CellBox::new([50, 0, 0], [51, 100, 100]).unwrap();
        let old = w.snapshot();
        let rev = w.fill_box(rev, wall, 0, 100_000).unwrap();
        assert_eq!(old.present_count(cube, 100_000), Query::Ready(1_000_000));
        assert_eq!(
            w.snapshot().present_count(cube, 100_000),
            Query::Ready(990_000)
        );
        assert_eq!(w.snapshot().present_count(wall, 100_000), Query::Ready(0));
        assert_eq!(w.snapshot().voxel(point(49, 99, 99)), Query::Ready(4));
        assert_eq!(w.snapshot().voxel(point(51, 99, 99)), Query::Ready(4));
        assert_eq!(w.fill_box(rev, wall, 0, 100_000), Ok(rev));
        drop(old);
        w.fill_box(rev, CellBox::new([0; 3], [512; 3]).unwrap(), 0, 1)
            .unwrap();
        assert_eq!(w.live_branches(), 0);
        assert_eq!(w.leaf_stats().charged_payload, 0);
    }

    #[test]
    fn hierarchical_fill_across_seams_and_rollback() {
        let mut w = world();
        fill(&mut w, key(-1, 0, 0), 0);
        fill(&mut w, key(0, 0, 0), 0);
        let bounds = CellBox::new([-512, 0, 0], [512, 512, 512]).unwrap();
        assert_eq!(w.fill_box(2, bounds, 9, 1), Err(TreeError::WorkBudget));
        assert_eq!(w.snapshot().revision(), 2);
        assert_eq!(w.snapshot().voxel(point(-1, 0, 0)), Query::Ready(0));
        let unknown = CellBox::new([-512, 0, 0], [513, 512, 512]).unwrap();
        assert_eq!(
            w.fill_box(2, unknown, 9, 4),
            Err(TreeError::UnknownRegion(key(1, 0, 0)))
        );
        assert_eq!(w.snapshot().revision(), 2);
        assert_eq!(w.fill_box(2, bounds, 9, 2), Ok(3));
        assert_eq!(
            w.snapshot().present_count(bounds, 2),
            Query::Ready(268435456)
        );
        assert_eq!(w.live_branches(), 0);
        assert_eq!(w.leaf_stats().charged_payload, 0);
    }
}
