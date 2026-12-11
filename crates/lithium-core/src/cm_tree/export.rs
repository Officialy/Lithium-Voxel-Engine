//! Bounded copies of immutable geometry for downstream serialization.
//!
//! These records are a neutral CPU representation, not a GPU or disk ABI.
//! Shared nodes/leaves are copied once per occurrence; this initial export
//! does not deduplicate. Count and byte limits are checked in a read-only
//! pass before reserving output arrays or cloning canonical leaf bytes.

use super::{Node, RegionKey, TreeSnapshot};
use crate::cm_leaf::CompressedLeaf;
use crate::cm_scale::{REGION_EDGE_CM, WORLD_LIMIT_CM};
use crate::cm_store::RegistryKey;
use std::fmt;

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;

/// Failure to construct a window or obtain a complete bounded export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportError {
    /// An extent is zero or a region is not wholly inside the cell domain.
    Bounds,
    /// A size, extent or u32-addressed index range cannot be represented.
    Overflow,
    /// The requested root window exceeds its count allowance.
    RootBudget,
    /// The output would contain too many branch records.
    BranchBudget,
    /// The output would contain too many packed child references.
    ChildRefBudget,
    /// The output would contain too many copied leaf records.
    LeafBudget,
    /// Canonical copied leaf bytes would exceed their allowance.
    LeafByteBudget,
    /// A fallible output-vector reservation failed. Individual immutable
    /// leaf clones retain the standard allocator's OOM behavior.
    Allocation,
}

impl fmt::Display for ExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Bounds => "export window is empty or outside fully valid regions",
            Self::Overflow => "export extent or index range overflow",
            Self::RootBudget => "export root budget exhausted",
            Self::BranchBudget => "export branch budget exhausted",
            Self::ChildRefBudget => "export child-reference budget exhausted",
            Self::LeafBudget => "export leaf budget exhausted",
            Self::LeafByteBudget => "export leaf-byte budget exhausted",
            Self::Allocation => "export vector reservation failed",
        })
    }
}

impl std::error::Error for ExportError {}

/// Region-aligned window whose entire cell volume is inside the supported
/// world. Partially valid edge regions are deliberately rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportWindow {
    min: RegionKey,
    regions: [u32; 3],
    anchor_cm: [i64; 3],
    extent_cm: [u32; 3],
}

impl ExportWindow {
    /// Check nonzero extents, u32 local centimetre widths and whole-region
    /// world bounds. Array-product and output budgets are checked on export.
    pub fn new(min: RegionKey, regions: [u32; 3]) -> Result<Self, ExportError> {
        if regions.contains(&0) {
            return Err(ExportError::Bounds);
        }
        let coordinates = min.components();
        let mut anchor_cm = [0; 3];
        let mut extent_cm = [0; 3];
        for axis in 0..3 {
            anchor_cm[axis] = coordinates[axis]
                .checked_mul(REGION_EDGE_CM)
                .ok_or(ExportError::Overflow)?;
            extent_cm[axis] = regions[axis]
                .checked_mul(REGION_EDGE_CM as u32)
                .ok_or(ExportError::Overflow)?;
            let end = anchor_cm[axis]
                .checked_add(i64::from(extent_cm[axis]))
                .ok_or(ExportError::Overflow)?;
            if anchor_cm[axis] < -WORLD_LIMIT_CM || end > WORLD_LIMIT_CM + 1 {
                return Err(ExportError::Bounds);
            }
        }
        Ok(Self {
            min,
            regions,
            anchor_cm,
            extent_cm,
        })
    }

    /// Integer world minimum of the window, in centimetres.
    pub fn anchor_cm(self) -> [i64; 3] {
        self.anchor_cm
    }

    /// Number of 512 cm roots along each axis.
    pub fn regions(self) -> [u32; 3] {
        self.regions
    }

    /// Checked local centimetre widths; each axis fits u32.
    pub fn extent_cm(self) -> [u32; 3] {
        self.extent_cm
    }

    fn root_count(self) -> Result<usize, ExportError> {
        self.regions.into_iter().try_fold(1_usize, |count, extent| {
            let extent = usize::try_from(extent).map_err(|_| ExportError::Overflow)?;
            count.checked_mul(extent).ok_or(ExportError::Overflow)
        })
    }

    fn root_key(self, index: usize) -> RegionKey {
        let [nx, ny, _] = self.regions.map(|value| value as usize);
        let offset = [index % nx, (index / nx) % ny, index / (nx * ny)];
        let min = self.min.components();
        RegionKey::new(std::array::from_fn(|axis| min[axis] + offset[axis] as i64))
            .expect("validated whole-region export window and root product")
    }
}

/// Independent logical output limits. Leaf bytes are serialized record
/// lengths, not allocator metadata, vector capacity or total process RSS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportLimits {
    /// All roots in the window, including unknown and uniform roots.
    pub roots: usize,
    /// Copied branch occurrences.
    pub branches: usize,
    /// Packed exception references across every copied branch.
    pub child_refs: usize,
    /// Copied mixed-leaf occurrences, including repeated shared content.
    pub leaves: usize,
    /// Total canonical bytes of those copied mixed leaves.
    pub leaf_bytes: usize,
}

/// A neutral reference into one immutable export. No storage pointers,
/// process-global IDs or GPU tag layout are exposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportRef {
    /// The root has not been materialized. This is distinct from air.
    Unknown,
    /// A known uniform material; zero is known air.
    Uniform(u8),
    /// Index into this export's branch array.
    Branch(u32),
    /// Index into this export's canonical mixed-leaf array.
    Leaf(u32),
}

/// A branch's exception mask and contiguous, rank-packed child span.
/// Missing bits inherit `default_material`, which need not be air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportBranch {
    /// Material inherited by every absent mask bit.
    pub default_material: u8,
    /// Exception children, bit order x + 4*y + 16*z.
    pub mask: u64,
    /// Start of `mask.count_ones()` references in `SnapshotExport::children`.
    pub first_child: u32,
}

/// Complete owned copy of a bounded snapshot window. Root order is x-fast;
/// branch and leaf arrays use deterministic depth-first traversal. This
/// object is not a persistent or GPU layout. Registry plus revision is not
/// a globally unique snapshot/cache identity across independent worlds.
#[derive(Debug, PartialEq, Eq)]
pub struct SnapshotExport {
    window: ExportWindow,
    revision: u64,
    registry: RegistryKey,
    roots: Vec<ExportRef>,
    branches: Vec<ExportBranch>,
    children: Vec<ExportRef>,
    leaves: Vec<CompressedLeaf>,
}

impl SnapshotExport {
    /// Window and integer anchor used by these arrays.
    pub fn window(&self) -> ExportWindow {
        self.window
    }

    /// Full revision of the source snapshot.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Pinned material-registry identity of the source snapshot.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// All root states in x + nx*(y + ny*z) order, including unknown roots.
    pub fn roots(&self) -> &[ExportRef] {
        &self.roots
    }

    /// Neutral branch records with checked local array indices.
    pub fn branches(&self) -> &[ExportBranch] {
        &self.branches
    }

    /// Each branch owns one contiguous span in increasing child-index order.
    pub fn children(&self) -> &[ExportRef] {
        &self.children
    }

    /// Canonical immutable bytes, copied per leaf occurrence without dedup.
    pub fn leaves(&self) -> &[CompressedLeaf] {
        &self.leaves
    }

    fn copy_node(&mut self, node: &Node) -> ExportRef {
        match node {
            Node::Uniform(material) => ExportRef::Uniform(*material),
            Node::Leaf(handle) => {
                let index = u32::try_from(self.leaves.len())
                    .expect("export preflight bounded all leaf indices");
                self.leaves.push(handle.leaf().clone());
                ExportRef::Leaf(index)
            }
            Node::Branch(branch) => {
                let index = u32::try_from(self.branches.len())
                    .expect("export preflight bounded all branch indices");
                let start = self.children.len();
                let first_child =
                    u32::try_from(start).expect("export preflight bounded all child spans");
                self.branches.push(ExportBranch {
                    default_material: branch.default,
                    mask: branch.mask,
                    first_child,
                });
                // Reserve this complete span before descending, so a
                // child's own descendants cannot split its parent's list.
                self.children
                    .resize(start + branch.children.len(), ExportRef::Unknown);
                for (offset, child) in branch.children.iter().enumerate() {
                    let reference = self.copy_node(child);
                    self.children[start + offset] = reference;
                }
                ExportRef::Branch(index)
            }
        }
    }
}

#[derive(Default)]
struct Counts {
    branches: usize,
    children: usize,
    leaves: usize,
    leaf_bytes: usize,
}

fn admit(
    current: usize,
    extra: usize,
    limit: usize,
    error: ExportError,
) -> Result<usize, ExportError> {
    let total = current.checked_add(extra).ok_or(ExportError::Overflow)?;
    if total > limit {
        return Err(error);
    }
    Ok(total)
}

fn admit_indexed(
    current: usize,
    extra: usize,
    limit: usize,
    error: ExportError,
) -> Result<usize, ExportError> {
    let total = admit(current, extra, limit, error)?;
    u32::try_from(total).map_err(|_| ExportError::Overflow)?;
    Ok(total)
}

impl Counts {
    fn measure(&mut self, node: &Node, limits: ExportLimits) -> Result<(), ExportError> {
        match node {
            Node::Uniform(_) => {}
            Node::Leaf(handle) => {
                self.leaves =
                    admit_indexed(self.leaves, 1, limits.leaves, ExportError::LeafBudget)?;
                self.leaf_bytes = admit(
                    self.leaf_bytes,
                    handle.leaf().encoded_len(),
                    limits.leaf_bytes,
                    ExportError::LeafByteBudget,
                )?;
            }
            Node::Branch(branch) => {
                self.branches =
                    admit_indexed(self.branches, 1, limits.branches, ExportError::BranchBudget)?;
                self.children = admit_indexed(
                    self.children,
                    branch.children.len(),
                    limits.child_refs,
                    ExportError::ChildRefBudget,
                )?;
                for child in &branch.children {
                    self.measure(child, limits)?;
                }
            }
        }
        Ok(())
    }
}

impl TreeSnapshot {
    /// Copy a complete window after a bounded read-only admission pass.
    /// Unknown roots are preserved explicitly; no partial result is returned
    /// on failure. Snapshot metadata and geometry remain unchanged. Output
    /// vectors use fallible exact reservations; canonical leaf cloning keeps
    /// standard allocator OOM behavior. No source handles are retained.
    pub fn export(
        &self,
        window: ExportWindow,
        limits: ExportLimits,
    ) -> Result<SnapshotExport, ExportError> {
        let roots = window.root_count()?;
        if roots > limits.roots {
            return Err(ExportError::RootBudget);
        }
        let mut counts = Counts::default();
        for index in 0..roots {
            if let Some(node) = self.roots.get(&window.root_key(index)) {
                counts.measure(node, limits)?;
            }
        }
        let mut output = SnapshotExport {
            window,
            revision: self.revision(),
            registry: self.registry(),
            roots: Vec::new(),
            branches: Vec::new(),
            children: Vec::new(),
            leaves: Vec::new(),
        };
        output
            .roots
            .try_reserve_exact(roots)
            .map_err(|_| ExportError::Allocation)?;
        output
            .branches
            .try_reserve_exact(counts.branches)
            .map_err(|_| ExportError::Allocation)?;
        output
            .children
            .try_reserve_exact(counts.children)
            .map_err(|_| ExportError::Allocation)?;
        output
            .leaves
            .try_reserve_exact(counts.leaves)
            .map_err(|_| ExportError::Allocation)?;
        for index in 0..roots {
            let reference = match self.roots.get(&window.root_key(index)) {
                Some(node) => output.copy_node(node),
                None => ExportRef::Unknown,
            };
            output.roots.push(reference);
        }
        debug_assert_eq!(output.branches.len(), counts.branches);
        debug_assert_eq!(output.children.len(), counts.children);
        debug_assert_eq!(output.leaves.len(), counts.leaves);
        Ok(output)
    }
}
