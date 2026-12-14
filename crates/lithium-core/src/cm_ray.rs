//! CPU reference traversal of exact centimetre geometry.
//!
//! A ray is a finite, half-open segment with a split integer/fractional
//! origin. Plane ordering uses exact arithmetic on its represented
//! binary64 inputs. Known uniform air is skipped hierarchically; unknown
//! regions and exhausted work are explicit outcomes. Hit distance alone
//! is approximate binary64. This is not the legacy renderer's ray type.

use crate::centimetres::WorldVoxel;
use crate::cm_scale::{CM_PER_METER, WORLD_LIMIT_CM};
use crate::cm_tree::{Query, TreeSnapshot};
use std::cmp::Ordering;
use std::fmt;

#[path = "cm_ray/numeric.rs"]
mod numeric;
use numeric::{Dyadic, Wide};

#[path = "cm_ray/material_path.rs"]
mod material_path;
pub use material_path::{MaterialPath, MaterialPathUnavailable};

#[cfg(test)]
#[path = "cm_ray/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "cm_ray/differential_tests.rs"]
mod differential_tests;

/// Invalid input to an exact geometry segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayError {
    /// Each origin fraction must be finite and in [0, 1) centimetres.
    Fraction,
    /// A displacement component is not finite.
    NonFinite,
    /// All displacement components are zero, so there is no interval.
    ZeroLength,
    /// A component exceeds the full valid world span in centimetres.
    TooLong,
}

impl fmt::Display for RayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for RayError {}

/// A point represented without adding a fraction to a large world float.
/// The cell is a valid integer address; fractions are centimetres in [0, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayOrigin {
    cell: WorldVoxel,
    fraction_cm: [f64; 3],
}

impl RayOrigin {
    /// Validate a split origin, preserving the represented fraction exactly.
    /// There is deliberately no implicit conversion from metre WorldPoint.
    pub fn new(cell: WorldVoxel, fraction_cm: [f64; 3]) -> Result<Self, RayError> {
        if fraction_cm
            .iter()
            .any(|&v| !v.is_finite() || !(0.0..1.0).contains(&v))
        {
            return Err(RayError::Fraction);
        }
        Ok(Self { cell, fraction_cm })
    }

    /// Integer cell containing the point under half-open point ownership.
    pub fn cell(self) -> WorldVoxel {
        self.cell
    }

    /// Subcell offsets, in centimetres, without a large floating addition.
    pub fn fraction_cm(self) -> [f64; 3] {
        self.fraction_cm
    }
}

/// A segment P(u) = origin + u * displacement_cm, with 0 <= u < 1.
/// Displacement components retain their exact represented binary64 values;
/// they are not normalized. Only positive-length cell intervals are visited.
#[derive(Clone, Debug)]
pub struct ExactRay {
    origin: RayOrigin,
    displacement_cm: [f64; 3],
    directions: [Dyadic; 3],
    fractions: [Dyadic; 3],
    length_m: f64,
}

impl ExactRay {
    /// Construct a half-open segment. Each component is bounded by the
    /// full world width (2*WORLD_LIMIT_CM+1); endpoints may lie outside the
    /// world. Traversal terminates at the world boundary. Signed zero is
    /// parallel. A segment with all-zero displacement is rejected.
    pub fn segment(origin: RayOrigin, displacement_cm: [f64; 3]) -> Result<Self, RayError> {
        if displacement_cm.iter().any(|v| !v.is_finite()) {
            return Err(RayError::NonFinite);
        }
        let maximum = displacement_cm.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        if maximum == 0.0 {
            return Err(RayError::ZeroLength);
        }
        if maximum > (2 * WORLD_LIMIT_CM + 1) as f64 {
            return Err(RayError::TooLong);
        }
        // Scaling before the norm avoids squaring subnormal components.
        // This approximation is used for the reported distance only.
        let sum: f64 = displacement_cm
            .iter()
            .map(|v| {
                let s = v / maximum;
                s * s
            })
            .sum();
        let length_m = maximum / CM_PER_METER as f64 * sum.sqrt();
        Ok(Self {
            origin,
            displacement_cm,
            directions: displacement_cm.map(Dyadic::new),
            fractions: origin.fraction_cm.map(Dyadic::new),
            length_m,
        })
    }

    /// Split origin of the segment.
    pub fn origin(&self) -> RayOrigin {
        self.origin
    }

    /// Exact represented displacement defining the half-open endpoint.
    pub fn displacement_cm(&self) -> [f64; 3] {
        self.displacement_cm
    }

    fn distance(&self, crossing: Crossing) -> Wide {
        let axis = crossing.axis;
        let anchor = self.origin.cell.cm()[axis];
        if self.displacement_cm[axis] > 0.0 {
            Wide::distance((crossing.plane - anchor) as u64, self.fractions[axis], true)
        } else {
            Wide::distance(
                (anchor - crossing.plane) as u64,
                self.fractions[axis],
                false,
            )
        }
    }

    fn compare(&self, a: Crossing, b: Crossing) -> Ordering {
        let ad = self.directions[a.axis];
        let bd = self.directions[b.axis];
        self.distance(a).times(bd.significand).compare(
            bd.exponent,
            self.distance(b).times(ad.significand),
            ad.exponent,
        )
    }

    fn before_endpoint(&self, crossing: Crossing) -> bool {
        let direction = self.directions[crossing.axis];
        self.distance(crossing).compare(
            -1074,
            Wide::shifted(direction.significand, 0),
            direction.exponent,
        ) == Ordering::Less
    }

    fn distance_m(&self, crossing: Crossing) -> f64 {
        (self.distance(crossing).centimetres() / self.displacement_cm[crossing.axis].abs())
            * self.length_m
    }
}

/// Axial outward face normals at entry. An edge or corner can have more
/// than one nonzero component; these describe several faces, not one
/// diagonal unit surface normal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryFaces([i8; 3]);

impl EntryFaces {
    /// -1 for a minimum face, +1 for a maximum face, zero if not crossed.
    pub fn normals(self) -> [i8; 3] {
        self.0
    }
}

/// First non-air cell intersected for a positive-length segment interval.
/// Non-air is not a collision-solidity or opacity predicate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// Exact centimetre cell address, never the containing subtree origin.
    pub cell: WorldVoxel,
    /// Nonzero material at this snapshot revision.
    pub material: u8,
    /// Approximate Euclidean entry distance in metres. Floating distance
    /// rounding never changes cell ownership or the hit/miss decision.
    pub t_m: f64,
    /// Entry faces; None for a hit in the first interval at distance zero.
    pub faces: Option<EntryFaces>,
    /// Revision of the immutable geometry snapshot queried.
    pub revision: u64,
}

#[derive(Clone, Copy)]
struct Crossing {
    axis: usize,
    plane: i64,
}

impl TreeSnapshot {
    /// Trace exact non-air geometry over a finite half-open segment.
    ///
    /// The first interval at an integer plane belongs to the negative-side
    /// cell when travelling negatively, otherwise to the point's cell.
    /// Tied axes advance together: tangent-only cells are never queried.
    /// Unknown regions return Pending before any farther hit. Work counts
    /// root/child probes, including implicit uniform children; exhaustion
    /// returns BudgetExceeded, never a miss. Read traversal allocates no
    /// heap storage and does not clone tree handles.
    pub fn raycast(&self, ray: &ExactRay, mut work: usize) -> Query<Option<RayHit>> {
        let mut cell = ray.origin.cell.cm();
        for (axis, coordinate) in cell.iter_mut().enumerate() {
            if ray.displacement_cm[axis] < 0.0 && ray.origin.fraction_cm[axis] == 0.0 {
                *coordinate -= 1;
            }
        }
        let mut entry = None;
        let mut faces = None;
        loop {
            // Each coordinate is monotone. Once an origin-valid segment
            // exits the bounded cell domain it cannot enter it again.
            let Ok(point) = WorldVoxel::new(cell) else {
                return Query::Ready(None);
            };
            let block = match self.ray_block(point, &mut work) {
                Query::Ready(block) => block,
                Query::Pending(key) => return Query::Pending(key),
                Query::BudgetExceeded => return Query::BudgetExceeded,
            };
            if block.material != 0 {
                return Query::Ready(Some(RayHit {
                    cell: point,
                    material: block.material,
                    t_m: entry.map_or(0.0, |event| ray.distance_m(event)),
                    faces,
                    revision: self.revision(),
                }));
            }
            let mut exit = None;
            for axis in 0..3 {
                let direction = ray.displacement_cm[axis];
                if direction == 0.0 {
                    continue;
                }
                let plane = block.origin[axis] + if direction > 0.0 { block.edge } else { 0 };
                let candidate = Crossing { axis, plane };
                if exit.is_none_or(|previous| ray.compare(candidate, previous) == Ordering::Less) {
                    exit = Some(candidate);
                }
            }
            let exit = exit.expect("validated nonzero segment has an exit axis");
            if !ray.before_endpoint(exit) {
                return Query::Ready(None);
            }
            // A skipped uniform block can cross many centimetre planes.
            // Find ownership on each axis by comparing symbolic plane
            // times, not by rounding origin+direction*t back to a cell.
            let mut normals = [0; 3];
            for axis in 0..3 {
                let direction = ray.displacement_cm[axis];
                if direction == 0.0 {
                    continue;
                }
                let positive = direction > 0.0;
                let step = if positive { 1 } else { -1 };
                let first = cell[axis] + i64::from(positive);
                let mut low = 0;
                let mut high = if positive {
                    block.origin[axis] + block.edge - cell[axis]
                } else {
                    cell[axis] - block.origin[axis] + 1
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
                    let crossed = Crossing {
                        axis,
                        plane: first + (low - 1) * step,
                    };
                    cell[axis] = crossed.plane - i64::from(!positive);
                    if ray.compare(crossed, exit) == Ordering::Equal {
                        normals[axis] = -step as i8;
                    }
                }
            }
            entry = Some(exit);
            faces = Some(EntryFaces(normals));
        }
    }
}
