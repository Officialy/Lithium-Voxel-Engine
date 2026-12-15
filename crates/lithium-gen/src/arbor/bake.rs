//! Bounded, isolated Tree64 construction from the existing centimetre sampler.

use super::{Cell, VoxelSampler, combine};
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_leaf::DenseLeaf;
use lithium_core::cm_scale::{LEAF_CELL_COUNT, REGION_EDGE_CM};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{
    ExportError, ExportLimits, ExportWindow, REGION_GENERATION_WORK, SnapshotExport, TreeError,
    TreeLimits, TreeSnapshot, TreeWorld,
};

/// Independent admission limits. Byte budgets cover leaf payloads, not process RSS.
#[derive(Clone, Copy, Debug)]
pub struct BakeLimits {
    /// Storage budgets for the private world, including the region count.
    pub storage: TreeLimits,
    /// Maximum total Tree64 node visits for the rectangular region window.
    pub region_work: usize,
    /// Maximum BVH node visits plus candidate primitive visits and cell tests.
    pub sample_work: usize,
}

/// A refused bake publishes no snapshot, including on a late failure.
#[derive(Debug, thiserror::Error)]
pub enum BakeError {
    /// Invalid placement or extent.
    #[error("tree exceeds the centimetre world")]
    Placement,
    /// The job would require more work or regions than admitted.
    #[error("arbor bake budget exhausted: {0}")]
    Budget(&'static str),
    /// A semantic class was mapped to air.
    #[error("all four arbor material IDs must be nonzero")]
    Material,
    /// The engine refused the requested window.
    #[error(transparent)]
    Window(#[from] ExportError),
    /// The engine refused region generation.
    #[error(transparent)]
    Storage(#[from] TreeError),
}

/// An isolated, fully materialized region window. Outside the window is unknown.
pub struct BakedTree {
    snapshot: TreeSnapshot,
    window: ExportWindow,
    /// Number of non-air cells, counted before material remapping.
    pub occupied: u64,
    /// Actual charged sampling work.
    pub sample_work: usize,
    /// Number of non-air 8³ blocks, including uniform interiors.
    pub blocks: usize,
}

impl BakedTree {
    /// The immutable CPU snapshot with placement in world centimetres.
    pub fn snapshot(&self) -> &TreeSnapshot {
        &self.snapshot
    }

    /// Complete window, including the known air around the tree.
    pub fn window(&self) -> ExportWindow {
        self.window
    }

    /// Copy the full tree using the engine's canonical shared mixed leaves.
    pub fn export(&self, limits: ExportLimits) -> Result<SnapshotExport, ExportError> {
        self.snapshot.export_shared(self.window, limits)
    }
}

impl VoxelSampler<'_> {
    /// Generate a complete standalone tree at an integer base. Material IDs are
    /// inner wood, bark, oak leaf and redwood spray, in that order. The caller
    /// supplies their registry identity and is responsible for its contents.
    /// The isolated world cannot overwrite terrain or an earlier successful job.
    pub fn bake_cm(
        &self,
        base: WorldVoxel,
        registry: RegistryKey,
        materials: [u8; 4],
        limits: BakeLimits,
    ) -> Result<BakedTree, BakeError> {
        if materials.contains(&0) {
            return Err(BakeError::Material);
        }
        let (lo, hi) = self.bounds();
        let first = base
            .checked_offset(
                lo.to_array()
                    .map(|m| (f64::from(m) * 100.0).floor() as i64 - 1),
            )
            .map_err(|_| BakeError::Placement)?
            .split()
            .0;
        let last = base
            .checked_offset(hi.to_array().map(|m| (f64::from(m) * 100.0).ceil() as i64))
            .map_err(|_| BakeError::Placement)?
            .split()
            .0;
        let start = first.components();
        let dims = std::array::from_fn(|i| (last.components()[i] - start[i] + 1) as u32);
        let window = ExportWindow::new(first, dims)?;
        let roots = dims
            .into_iter()
            .try_fold(1usize, |n, d| n.checked_mul(d as usize))
            .ok_or(BakeError::Budget("root count"))?;
        if roots > limits.storage.regions || roots > limits.region_work / REGION_GENERATION_WORK {
            return Err(BakeError::Budget("region work"));
        }
        let mut world = TreeWorld::new(registry, limits.storage);
        let mut revision = 0;
        let mut remaining = limits.sample_work;
        let mut occupied = 0;
        let mut blocks = 0;
        let [nx, ny, nz] = dims.map(i64::from);
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let key = RegionKey::new([start[0] + x, start[1] + y, start[2] + z])
                        .map_err(|_| BakeError::Placement)?;
                    let offset: [i64; 3] = std::array::from_fn(|i| {
                        key.components()[i] * REGION_EDGE_CM - base.cm()[i]
                    });
                    let mut exhausted = false;
                    let result =
                        world.generate_region(revision, key, REGION_GENERATION_WORK, |p| {
                            // The core callback is infallible. Drain only this private
                            // region after failure, then drop the entire staged world.
                            if exhausted {
                                return [0; LEAF_CELL_COUNT];
                            }
                            let min = std::array::from_fn(|i| offset[i] + i64::from(p[i]));
                            let Some(mut cells) = self.block(min, &mut remaining) else {
                                exhausted = true;
                                return [0; LEAF_CELL_COUNT];
                            };
                            if cells != [0; LEAF_CELL_COUNT] {
                                blocks += 1;
                                for c in &mut cells {
                                    if *c != 0 {
                                        occupied += 1;
                                        *c = materials[usize::from(*c) - 1];
                                    }
                                }
                            }
                            cells
                        });
                    if exhausted {
                        return Err(BakeError::Budget("sampling work"));
                    }
                    revision = result?;
                }
            }
        }
        Ok(BakedTree {
            snapshot: world.snapshot(),
            window,
            occupied,
            blocks,
            sample_work: limits.sample_work - remaining,
        })
    }

    // One traversal per engine block. Intersect the closed primitive bounds
    // with the block before running the same final predicate as sample_cm.
    fn block(&self, min: [i64; 3], work: &mut usize) -> Option<DenseLeaf> {
        let mut cells = [0; LEAF_CELL_COUNT];
        let mut volume = Cell::new(min);
        volume.hi = Cell::new(min.map(|v| v + 7)).hi;
        let mut cursor = 0;
        while let Some(node) = self.nodes.get(cursor) {
            *work = work.checked_sub(1)?;
            if !node.bounds.touches(volume) {
                cursor = node.escape;
                continue;
            }
            for p in &self.primitives[node.first..node.first + node.count] {
                *work = work.checked_sub(1)?;
                if !p.bounds.touches(volume) {
                    continue;
                }
                // A cell ending exactly on the lower plane is included.
                // Promoting f32 bounds before scaling avoids f32 cm rounding.
                let spans: [std::ops::Range<usize>; 3] = std::array::from_fn(|i| {
                    let a = (f64::from(p.bounds.lo[i]) * 100.0).ceil() as i64 - 1 - min[i];
                    let b = (f64::from(p.bounds.hi[i]) * 100.0).floor() as i64 + 1 - min[i];
                    a.clamp(0, 8) as usize..b.clamp(0, 8) as usize
                });
                let [xs, ys, zs] = spans;
                for z in zs {
                    for y in ys.clone() {
                        *work = work.checked_sub(xs.len())?;
                        for x in xs.clone() {
                            let c = &mut cells[x + 8 * y + 64 * z];
                            if *c != 1 {
                                let cell = Cell::new([
                                    min[0] + x as i64,
                                    min[1] + y as i64,
                                    min[2] + z as i64,
                                ]);
                                *c = combine(*c, self.primitive_class(p, cell));
                            }
                        }
                    }
                }
            }
            cursor += 1;
        }
        Some(cells)
    }
}
