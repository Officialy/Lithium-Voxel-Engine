//! Bounded centimetre crops from analytic branches and approximate foliage.
//!
//! Wood conservatively covers closed cells touched by a linearly varying ball
//! sweep. The cell centre determines the inner-wood versus bark appearance.
//! Foliage uses one-centimetre minimum thickness/footprints; that is a sampling
//! convention, not physical leaf thickness. Redwood rib and selected feather
//! axes also cover closed cells. Classes are not registry IDs.

#[path = "bark.rs"]
mod bark;
#[path = "coverage.rs"]
mod coverage;
#[path = "foliage_coverage.rs"]
mod foliage_coverage;

use glam::Vec3;

use super::{Foliage, FoliageKind, TreeAsset, TreeError};
use coverage::Cell;

/// Version of the centimetre occupancy, bark and foliage sampling rules.
pub const VOXELIZER_VERSION: u32 = 3;

const DEFAULT_PRIMITIVE_LIMIT: usize = 1_000_000;
const HALF_CELL_M: f32 = 0.005;
const LEAF_SIZE: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}

impl Bounds {
    fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    fn touches(self, cell: Cell) -> bool {
        self.lo.as_dvec3().cmple(cell.hi).all() && self.hi.as_dvec3().cmpge(cell.lo).all()
    }
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    Wood {
        stem: bool,
        a: Vec3,
        b: Vec3,
        inverse_length_squared: f32,
        radius_a: f32,
        radius_b: f32,
    },
    Foliage {
        index: usize,
        axis: Vec3,
        side: Vec3,
        normal: Vec3,
    },
}

#[derive(Clone, Copy, Debug)]
struct Primitive {
    bounds: Bounds,
    ordinal: usize,
    shape: Shape,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: Bounds,
    first: usize,
    count: usize,
    // Nodes are in preorder. A rejected node jumps past its entire subtree.
    escape: usize,
}

/// Immutable spatial index borrowing a validated tree asset.
///
/// Samples return semantic classes: 0 air, 1 inner wood, 2 bark, 3 oak leaf,
/// and 4 redwood foliage. Lower nonzero classes win overlaps, so solid wood
/// remains solid through branch junctions and always takes priority over leaves.
/// This is an offline asset sampler, independent of a live engine world.
#[derive(Debug)]
pub struct VoxelSampler<'a> {
    asset: &'a TreeAsset,
    relief: bool,
    primitives: Vec<Primitive>,
    nodes: Vec<Node>,
}

impl<'a> VoxelSampler<'a> {
    /// Build an index admitting at most one million segments and foliage units.
    pub fn new(asset: &'a TreeAsset) -> Result<Self, TreeError> {
        Self::new_with_limit(asset, DEFAULT_PRIMITIVE_LIMIT)
    }

    /// Build an index with a caller-specified primitive admission limit.
    ///
    /// The limit is checked before index allocation. The already-owned graph
    /// and its validation scratch are not charged to this index limit.
    pub fn new_with_limit(asset: &'a TreeAsset, max_primitives: usize) -> Result<Self, TreeError> {
        let count = asset
            .branches
            .iter()
            .try_fold(asset.foliage.len(), |sum, branch| {
                sum.checked_add(branch.points.len().saturating_sub(1))
                    .ok_or(TreeError::Budget("voxel primitive count overflow"))
            })?;
        if count > max_primitives {
            return Err(TreeError::Budget("voxel primitive admission limit"));
        }
        let capacity = count
            .checked_mul(2)
            .ok_or(TreeError::Budget("voxel index size overflow"))?;
        asset.validate()?;
        let mut primitives = Vec::new();
        primitives
            .try_reserve_exact(count)
            .map_err(|_| TreeError::Budget("voxel primitive allocation"))?;
        for branch in &asset.branches {
            for pair in branch.points.windows(2) {
                let a = pair[0].position;
                let b = pair[1].position;
                let radius_a = pair[0].radius_m;
                let radius_b = pair[1].radius_m;
                let delta = b - a;
                let radius = f64::from(radius_a.max(radius_b))
                    + coverage::roundoff(a, b, radius_a.max(radius_b));
                primitives.push(Primitive {
                    bounds: Bounds {
                        lo: (a.min(b).as_dvec3() - radius)
                            .as_vec3()
                            .to_array()
                            .map(f32::next_down)
                            .into(),
                        hi: (a.max(b).as_dvec3() + radius)
                            .as_vec3()
                            .to_array()
                            .map(f32::next_up)
                            .into(),
                    },
                    ordinal: primitives.len(),
                    shape: Shape::Wood {
                        stem: branch.id == 0,
                        a,
                        b,
                        inverse_length_squared: 1.0 / delta.length_squared(),
                        radius_a,
                        radius_b,
                    },
                });
            }
        }
        for (index, leaf) in asset.foliage.iter().enumerate() {
            // The model accepts a small numerical frame tolerance. Normalize
            // once here so bounds and dot-product tests use the same frame.
            let axis = leaf.axis.normalize();
            let side = (leaf.side - axis * axis.dot(leaf.side)).normalize();
            let normal = axis.cross(side);
            let half = axis.as_dvec3().abs() * f64::from((0.5 * leaf.length_m).max(HALF_CELL_M))
                + side.as_dvec3().abs() * f64::from((0.5 * leaf.width_m).max(HALF_CELL_M))
                + normal.as_dvec3().abs() * f64::from(HALF_CELL_M);
            let centre = leaf.centre.as_dvec3();
            // Masks and feather endpoints use f32 arithmetic. Their different
            // sum order can exceed a pre-summed bound near cancellation; this
            // broad-phase-only margin keeps those candidates for exact tests.
            let padding = (centre.abs() + half + 1.0) * (8.0 * f64::from(f32::EPSILON));
            primitives.push(Primitive {
                bounds: Bounds {
                    lo: (centre - half - padding)
                        .as_vec3()
                        .to_array()
                        .map(f32::next_down)
                        .into(),
                    hi: (centre + half + padding)
                        .as_vec3()
                        .to_array()
                        .map(f32::next_up)
                        .into(),
                },
                ordinal: primitives.len(),
                shape: Shape::Foliage {
                    index,
                    axis,
                    side,
                    normal,
                },
            });
        }
        let mut nodes = Vec::new();
        nodes
            .try_reserve_exact(capacity)
            .map_err(|_| TreeError::Budget("voxel index allocation"))?;
        build(&mut primitives, 0, &mut nodes);
        Ok(Self {
            asset,
            relief: false,
            primitives,
            nodes,
        })
    }

    /// Number of indexed branch segments and foliage units.
    pub fn primitive_count(&self) -> usize {
        self.primitives.len()
    }

    /// Owned index capacities in bytes, excluding graph and allocator overhead.
    pub fn index_bytes(&self) -> usize {
        self.primitives.capacity() * size_of::<Primitive>()
            + self.nodes.capacity() * size_of::<Node>()
    }

    /// Bounds of sampled primitives, including foliage thickness and roundoff.
    ///
    /// This bounds the analytic shapes, not the full volume of occupied cells.
    /// Closed-touch coverage may include a cell just outside a boundary plane;
    /// whole-asset crop planning must retain a one-cell margin on every side.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let bounds = self.nodes[0].bounds;
        (bounds.lo, bounds.hi)
    }

    /// Sample one tree-local centimetre cell.
    ///
    /// Cell `[x,y,z]` covers `[x,x+1) × [y,y+1) × [z,z+1)` centimetres.
    /// Wood coverage includes touches on the closed cell boundary, including
    /// face, edge and corner ties; centre tests classify its bark/interior.
    /// Foliage uses its centre-sampled mask, supplemented by closed-cell cover
    /// of the redwood rib and selected feather axes. Negative coordinates use
    /// the same lattice. Cells outside the bounded asset return air before
    /// primitive tests. No allocation occurs during a sample.
    pub fn sample_cm(&self, local_cm: [i64; 3]) -> u8 {
        self.sample_cell(Cell::new(local_cm))
    }

    fn sample_cell(&self, cell: Cell) -> u8 {
        let mut cursor = 0;
        let mut material = 0;
        while let Some(node) = self.nodes.get(cursor) {
            if !node.bounds.touches(cell) {
                cursor = node.escape;
                continue;
            }
            for primitive in &self.primitives[node.first..node.first + node.count] {
                if primitive.bounds.touches(cell) {
                    material = combine(material, self.primitive_class(primitive, cell));
                    if material == 1 {
                        return material;
                    }
                }
            }
            cursor += 1;
        }
        material
    }

    fn primitive_class(&self, primitive: &Primitive, cell: Cell) -> u8 {
        let point = cell.centre;
        match primitive.shape {
            Shape::Wood {
                stem,
                a,
                b,
                inverse_length_squared,
                radius_a,
                radius_b,
            } => {
                if !coverage::swept_ball_touches(cell, a, b, radius_a, radius_b) {
                    return 0;
                }
                let delta = b - a;
                let t = ((point - a).dot(delta) * inverse_length_squared).clamp(0.0, 1.0);
                let radius = radius_a + t * (radius_b - radius_a);
                let d2 = (point - (a + delta * t)).length_squared();
                let shell = (radius * 0.12).clamp(0.005, 0.08);
                let core = (radius - shell).max(0.0);
                if self.relief && stem && radius > 0.10 {
                    return self.stem(point, point - (a + delta * t), radius, d2 <= core * core);
                }
                if core > 0.0 && d2 <= core * core {
                    1
                } else {
                    2
                }
            }
            Shape::Foliage {
                index,
                axis,
                side,
                normal,
            } => {
                let leaf = &self.asset.foliage[index];
                foliage_coverage::sample(leaf, axis, side, normal, cell)
            }
        }
    }

    /// Produce a bounded dense crop at exactly one centimetre per cell.
    ///
    /// Dimensions, coordinate endpoints and total cell count are checked before
    /// allocation. Index order is x-fastest: `x + width * (y + height * z)`.
    /// A crop is an offline artifact, not a materialized engine region.
    pub fn rasterize_crop(
        &self,
        min_cm: [i64; 3],
        dimensions: [u32; 3],
        max_cells: usize,
    ) -> Result<VoxelCrop, TreeError> {
        if dimensions.contains(&0) {
            return Err(TreeError::InvalidRecipe(
                "voxel crop dimensions must be nonzero",
            ));
        }
        let mut count = 1usize;
        for axis in 0..3 {
            min_cm[axis]
                .checked_add(i64::from(dimensions[axis]))
                .ok_or(TreeError::Budget("voxel crop coordinate overflow"))?;
            count = count
                .checked_mul(dimensions[axis] as usize)
                .ok_or(TreeError::Budget("voxel crop volume overflow"))?;
            if count > max_cells {
                return Err(TreeError::Budget("voxel crop cell admission limit"));
            }
        }
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(count)
            .map_err(|_| TreeError::Budget("voxel crop allocation"))?;
        for z in 0..dimensions[2] {
            for y in 0..dimensions[1] {
                for x in 0..dimensions[0] {
                    cells.push(self.sample_cm([
                        min_cm[0] + i64::from(x),
                        min_cm[1] + i64::from(y),
                        min_cm[2] + i64::from(z),
                    ]));
                }
            }
        }
        Ok(VoxelCrop {
            min_cm,
            dimensions,
            cells,
        })
    }
}

/// Dense, explicitly bounded native-centimetre sample with semantic classes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoxelCrop {
    /// Inclusive minimum cell address in tree-local centimetres.
    pub min_cm: [i64; 3],
    /// Positive sample count along each axis.
    pub dimensions: [u32; 3],
    /// X-fastest samples; classes 0/1/2/3/4 mean air/wood/bark/oak/redwood.
    pub cells: Vec<u8>,
}

impl VoxelCrop {
    /// A crop-local sample, or None for an out-of-range coordinate/data buffer.
    pub fn get(&self, local: [u32; 3]) -> Option<u8> {
        if local.iter().zip(self.dimensions).any(|(&v, n)| v >= n) {
            return None;
        }
        let [x, y, z] = local.map(|v| v as usize);
        let [width, height, _] = self.dimensions.map(|v| v as usize);
        let index = z
            .checked_mul(height)?
            .checked_add(y)?
            .checked_mul(width)?
            .checked_add(x)?;
        self.cells.get(index).copied()
    }

    /// Number of non-air cells; this does not imply collision solidity.
    pub fn non_air_count(&self) -> usize {
        self.cells.iter().filter(|&&value| value != 0).count()
    }

    /// Non-cryptographic digest including sampler version and exact crop lattice.
    pub fn stable_hash(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let bytes = VOXELIZER_VERSION
            .to_le_bytes()
            .into_iter()
            .chain(self.min_cm.into_iter().flat_map(i64::to_le_bytes))
            .chain(self.dimensions.into_iter().flat_map(u32::to_le_bytes))
            .chain(self.cells.iter().copied());
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

fn build(primitives: &mut [Primitive], first: usize, nodes: &mut Vec<Node>) {
    // A validated asset has at least one nonzero-length trunk segment.
    let mut bounds = primitives[0].bounds;
    for primitive in &primitives[1..] {
        bounds = bounds.union(primitive.bounds);
    }
    let index = nodes.len();
    let is_leaf = primitives.len() <= LEAF_SIZE;
    nodes.push(Node {
        bounds,
        first,
        count: if is_leaf { primitives.len() } else { 0 },
        escape: 0,
    });
    if !is_leaf {
        let extent = bounds.hi - bounds.lo;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        primitives.sort_unstable_by(|a, b| {
            let ca = a.bounds.lo[axis] + a.bounds.hi[axis];
            let cb = b.bounds.lo[axis] + b.bounds.hi[axis];
            ca.total_cmp(&cb).then_with(|| a.ordinal.cmp(&b.ordinal))
        });
        let half = primitives.len() / 2;
        let (left, right) = primitives.split_at_mut(half);
        build(left, first, nodes);
        build(right, first + half, nodes);
    }
    nodes[index].escape = nodes.len();
}

fn combine(previous: u8, candidate: u8) -> u8 {
    if previous == 0 {
        candidate
    } else if candidate == 0 {
        previous
    } else {
        previous.min(candidate)
    }
}

#[cfg(test)]
#[path = "voxel_tests.rs"]
mod tests;

#[path = "bake.rs"]
mod bake;
pub use bake::{BakeError, BakeLimits, BakedTree, RegionCache};
