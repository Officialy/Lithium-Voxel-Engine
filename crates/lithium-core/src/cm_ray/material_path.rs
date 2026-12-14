//! Bounded integration of every known material on an exact segment.

use super::{Crossing, ExactRay};
use crate::centimetres::{RegionKey, WorldVoxel};
use crate::cm_scale::WORLD_LIMIT_CM;
use crate::cm_store::RegistryKey;
use crate::cm_tree::{Query, TreeSnapshot};
use std::cmp::Ordering;

/// Complete material lengths on a half-open segment, at one immutable revision.
///
/// Cell ownership and crossing order are exact for the represented ray. Lengths
/// are approximate binary64 metres, as with [`super::RayHit::t_m`]. This is a
/// geometry report; nonzero material does not imply acoustic opacity or solidity.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialPath {
    lengths_m: [f64; 256],
    /// Approximate Euclidean length of the complete segment in metres.
    pub distance_m: f64,
    /// Snapshot revision that supplied every interval.
    pub revision: u64,
    /// Material semantics pinned by the queried snapshot.
    pub registry: RegistryKey,
    /// Charged root and child probes, including implicit uniform children.
    pub tree_probes: usize,
    /// Number of positive-length uniform-block or mixed-leaf-cell intervals.
    pub intervals: usize,
}

impl MaterialPath {
    /// Length through each material, including known air at index zero.
    pub fn lengths_m(&self) -> &[f64; 256] {
        &self.lengths_m
    }
}

/// A reason that no complete material path is available.
/// Partial material sums are deliberately not returned as a complete path.
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialPathUnavailable {
    /// First required region not materialized in this snapshot.
    Pending(RegionKey),
    /// A root/child probe could not be charged to the caller's allowance.
    BudgetExceeded,
    /// The segment contains an interval outside the supported world domain.
    OutsideWorld,
}

impl TreeSnapshot {
    /// Integrate the whole segment through known air and non-air materials.
    ///
    /// Uses the same exact plane comparisons and half-open ownership as
    /// [`Self::raycast`]. Uniform cubes are skipped for every material; mixed
    /// leaves visit centimetre cells. Work charges root/child probes, not physical
    /// centimetres, and the method allocates no heap storage or tree handles.
    /// Its fixed accumulator holds 256 binary64 lengths. Call on a worker/control
    /// thread with a finite allowance, never on an audio callback.
    pub fn material_path(
        &self,
        ray: &ExactRay,
        work: usize,
    ) -> Result<MaterialPath, MaterialPathUnavailable> {
        let mut remaining = work;
        let mut report = MaterialPath {
            lengths_m: [0.0; 256],
            distance_m: ray.length_m,
            revision: self.revision(),
            registry: self.registry(),
            tree_probes: 0,
            intervals: 0,
        };
        let mut cell = ray.origin.cell.cm();
        for (axis, coordinate) in cell.iter_mut().enumerate() {
            if ray.displacement_cm[axis] < 0.0 && ray.origin.fraction_cm[axis] == 0.0 {
                *coordinate -= 1;
            }
        }
        let mut entry_m = 0.0;
        loop {
            let Ok(point) = WorldVoxel::new(cell) else {
                return Err(MaterialPathUnavailable::OutsideWorld);
            };
            let block = match self.ray_block(point, &mut remaining) {
                Query::Ready(block) => block,
                Query::Pending(key) => return Err(MaterialPathUnavailable::Pending(key)),
                Query::BudgetExceeded => return Err(MaterialPathUnavailable::BudgetExceeded),
            };
            let mut exit = None;
            for axis in 0..3 {
                let direction = ray.displacement_cm[axis];
                if direction == 0.0 {
                    continue;
                }
                let candidate = Crossing {
                    axis,
                    plane: if direction > 0.0 {
                        (block.origin[axis] + block.edge).min(WORLD_LIMIT_CM + 1)
                    } else {
                        block.origin[axis].max(-WORLD_LIMIT_CM)
                    },
                };
                if exit.is_none_or(|previous| ray.compare(candidate, previous) == Ordering::Less) {
                    exit = Some(candidate);
                }
            }
            let exit = exit.expect("validated nonzero segment has an exit axis");
            let at_endpoint = !ray.before_endpoint(exit);
            let end_m = if at_endpoint {
                ray.length_m
            } else {
                ray.distance_m(exit)
            };
            // Rounded distance is descriptive only; exact comparisons above
            // decide that every visited interval has positive length.
            report.lengths_m[usize::from(block.material)] += (end_m - entry_m).max(0.0);
            report.intervals += 1;
            if at_endpoint {
                report.tree_probes = work - remaining;
                return Ok(report);
            }
            for (axis, coordinate) in cell.iter_mut().enumerate() {
                let direction = ray.displacement_cm[axis];
                if direction == 0.0 {
                    continue;
                }
                let positive = direction > 0.0;
                let step = if positive { 1 } else { -1 };
                let first = *coordinate + i64::from(positive);
                let mut low = 0;
                let mut high = if positive {
                    block.origin[axis] + block.edge - *coordinate
                } else {
                    *coordinate - block.origin[axis] + 1
                };
                while low < high {
                    let middle = (low + high + 1) / 2;
                    let candidate = Crossing {
                        axis,
                        plane: first + (middle - 1) * step,
                    };
                    if ray.compare(candidate, exit) != Ordering::Greater {
                        low = middle;
                    } else {
                        high = middle - 1;
                    }
                }
                if low != 0 {
                    *coordinate = first + (low - 1) * step - i64::from(!positive);
                }
            }
            entry_m = end_m;
        }
    }
}

#[cfg(test)]
#[path = "material_path_tests.rs"]
mod tests;
