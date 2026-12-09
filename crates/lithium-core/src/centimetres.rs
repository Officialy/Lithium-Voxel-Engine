//! Exact centimetre coordinate primitives for the new world backend.
//!
//! These types are deliberately independent of the legacy 16-voxel/m
//! clipmap. They do not change its coordinates, save format or shader ABI.

use std::fmt;

/// Number of centimetre cells per physical metre.
pub const CM_PER_METER: i64 = 100;
/// Physical edge length of a centimetre cell.
pub const CELL_SIZE_M: f64 = 0.01;
/// Inclusive bound on integer cell minima, in centimetres.
pub const WORLD_LIMIT_CM: i64 = 13_400_000_000;
/// Inclusive bound on continuous world points, in metres.
pub const WORLD_LIMIT_M: f64 = WORLD_LIMIT_CM as f64 / CM_PER_METER as f64;
/// Logical Tree64 root edge, in centimetres.
pub const REGION_EDGE_CM: i64 = 512;
/// Width of a dense leaf, in centimetres.
pub const LEAF_EDGE_CM: u16 = 8;
/// All integer offsets through this magnitude are representable in f32.
/// Fractional ray positions need a substantially smaller local domain.
pub const MAX_EXACT_F32_OFFSET_CM: i32 = 1 << 24;

const MIN_REGION: i64 = (-WORLD_LIMIT_CM).div_euclid(REGION_EDGE_CM);
const MAX_REGION: i64 = WORLD_LIMIT_CM.div_euclid(REGION_EDGE_CM);

/// Failure of a checked coordinate conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoordError {
    /// A continuous position contained NaN or infinity.
    NonFinite,
    /// A position or region lies outside the supported world domain.
    OutsideWorld,
    /// Checked integer arithmetic would overflow.
    Overflow,
    /// A region-local coordinate exceeds the root extent.
    InvalidLocal,
    /// A relative integer offset does not fit a signed 32-bit value.
    RebaseTooFar,
    /// A relative integer offset is outside the guaranteed exact f32 range.
    InexactGpuOffset,
}

impl fmt::Display for CoordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonFinite => "non-finite world point",
            Self::OutsideWorld => "coordinate outside centimetre world",
            Self::Overflow => "coordinate arithmetic overflow",
            Self::InvalidLocal => "coordinate outside region",
            Self::RebaseTooFar => "relative voxel offset exceeds i32",
            Self::InexactGpuOffset => "offset outside exact f32 integer range",
        })
    }
}

impl std::error::Error for CoordError {}

/// A validated, absolute physical point in f64 metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldPoint([f64; 3]);

impl WorldPoint {
    /// Reject non-finite components and points outside the supported world.
    pub fn new(metres: [f64; 3]) -> Result<Self, CoordError> {
        if metres.iter().any(|v| !v.is_finite()) {
            return Err(CoordError::NonFinite);
        }
        if metres.iter().any(|v| v.abs() > WORLD_LIMIT_M) {
            return Err(CoordError::OutsideWorld);
        }
        Ok(Self(metres))
    }

    /// Return the absolute metre components.
    pub const fn metres(self) -> [f64; 3] {
        self.0
    }

    /// Select the half-open centimetre cell containing this represented
    /// binary64 point. This is not a UI grid-snapping operation.
    pub fn voxel(self) -> WorldVoxel {
        WorldVoxel(self.0.map(floor_scaled))
    }
}

// Evaluate floor(x * 100) on the exact rational value represented by x,
// rather than rounding the intermediate multiplication to f64. WorldPoint
// guarantees finite, bounded input. In this domain the exponent implies a
// positive denominator shift, and significand * 100 fits in u64.
fn floor_scaled(x: f64) -> i64 {
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as u32;
    let fraction = bits & ((1_u64 << 52) - 1);
    let significand = if exponent == 0 {
        fraction
    } else {
        fraction | (1_u64 << 52)
    };
    let shift = if exponent == 0 { 1074 } else { 1075 - exponent };
    let scaled = significand * CM_PER_METER as u64;
    let (whole, remainder) = if shift >= 64 {
        (0, scaled != 0)
    } else {
        (scaled >> shift, scaled & ((1_u64 << shift) - 1) != 0)
    };
    if bits >> 63 != 0 {
        -(whole as i64 + i64::from(remainder))
    } else {
        whole as i64
    }
}

/// Absolute centimetre cell minimum. Each cell occupies [i, i + 1) on
/// every axis in integer centimetre space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorldVoxel([i64; 3]);

impl WorldVoxel {
    /// Origin cell.
    pub const ZERO: Self = Self([0; 3]);

    /// Validate integer cell minima without any floating-point conversion.
    pub fn new(cm: [i64; 3]) -> Result<Self, CoordError> {
        if cm.iter().any(|v| !(-WORLD_LIMIT_CM..=WORLD_LIMIT_CM).contains(v)) {
            return Err(CoordError::OutsideWorld);
        }
        Ok(Self(cm))
    }

    /// Return integer centimetre coordinates.
    pub const fn cm(self) -> [i64; 3] {
        self.0
    }

    /// Checked translation, with overflow and world bounds enforced.
    pub fn checked_offset(self, delta: [i64; 3]) -> Result<Self, CoordError> {
        let mut result = [0; 3];
        for (i, value) in result.iter_mut().enumerate() {
            *value = self.0[i].checked_add(delta[i]).ok_or(CoordError::Overflow)?;
        }
        Self::new(result)
    }

    /// Euclidean split into a Tree64 root key and local cell coordinate.
    pub fn split(self) -> (RegionKey, RegionLocal) {
        (
            RegionKey(self.0.map(|v| v.div_euclid(REGION_EDGE_CM))),
            RegionLocal(self.0.map(|v| v.rem_euclid(REGION_EDGE_CM) as u16)),
        )
    }

    /// Join a root key and local cell, rejecting cells outside the
    /// supported world even in partially valid edge regions.
    pub fn from_region(key: RegionKey, local: RegionLocal) -> Result<Self, CoordError> {
        let mut result = [0; 3];
        for (i, value) in result.iter_mut().enumerate() {
            *value = key.0[i]
                .checked_mul(REGION_EDGE_CM)
                .and_then(|base| base.checked_add(i64::from(local.0[i])))
                .ok_or(CoordError::Overflow)?;
        }
        Self::new(result)
    }

    /// Rebase in integer space before narrowing to a GPU-compatible i32.
    pub fn relative_to(self, anchor: Self) -> Result<RebasedVoxel, CoordError> {
        let mut result = [0; 3];
        for (i, value) in result.iter_mut().enumerate() {
            let delta = self.0[i].checked_sub(anchor.0[i]).ok_or(CoordError::Overflow)?;
            *value = i32::try_from(delta).map_err(|_| CoordError::RebaseTooFar)?;
        }
        Ok(RebasedVoxel(result))
    }

    /// Reconstruct a world cell from a local integer offset.
    pub fn from_relative(anchor: Self, offset: RebasedVoxel) -> Result<Self, CoordError> {
        anchor.checked_offset(offset.0.map(i64::from))
    }
}

/// Sparse logical region address, independent of the legacy clipmap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RegionKey([i64; 3]);

impl RegionKey {
    /// Validate a key against the range of regions intersecting the world.
    pub fn new(key: [i64; 3]) -> Result<Self, CoordError> {
        if key.iter().any(|v| !(MIN_REGION..=MAX_REGION).contains(v)) {
            return Err(CoordError::OutsideWorld);
        }
        Ok(Self(key))
    }

    /// Return the integer root coordinates.
    pub const fn components(self) -> [i64; 3] {
        self.0
    }
}

/// Cell coordinate inside a 512^3 region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegionLocal([u16; 3]);

impl RegionLocal {
    /// Reject local coordinates outside [0, 512).
    pub fn new(local: [u16; 3]) -> Result<Self, CoordError> {
        if local.iter().any(|&v| i64::from(v) >= REGION_EDGE_CM) {
            return Err(CoordError::InvalidLocal);
        }
        Ok(Self(local))
    }

    /// Return the local cell components.
    pub const fn components(self) -> [u16; 3] {
        self.0
    }

    /// Child index x + 4y + 16z at depth 0, 1 or 2; other depths
    /// are not internal nodes of this 512 -> 128 -> 32 -> 8 tree.
    pub fn child_index(self, depth: u8) -> Option<u8> {
        let shift = match depth {
            0 => 7,
            1 => 5,
            2 => 3,
            _ => return None,
        };
        let [x, y, z] = self.0.map(|v| ((v >> shift) & 3) as u8);
        Some(x + 4 * y + 16 * z)
    }

    /// X-fastest index of the cell inside its 8^3 leaf.
    pub fn leaf_index(self) -> usize {
        let [x, y, z] = self.0.map(|v| usize::from(v % LEAF_EDGE_CM));
        x + 8 * y + 64 * z
    }
}

/// Integer centimetre offset from an explicitly chosen world anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RebasedVoxel([i32; 3]);

impl RebasedVoxel {
    /// Construct an already-local offset; world bounds are checked when
    /// it is applied to an anchor.
    pub const fn new(cm: [i32; 3]) -> Self {
        Self(cm)
    }

    /// Return exact local i32 components.
    pub const fn cm(self) -> [i32; 3] {
        self.0
    }

    /// Convert to f32 cell units only within the guaranteed exact integer
    /// range. This is not a bound on fractional traversal error.
    pub fn exact_f32(self) -> Result<[f32; 3], CoordError> {
        if self.0.iter().any(|v| {
            !(-MAX_EXACT_F32_OFFSET_CM..=MAX_EXACT_F32_OFFSET_CM).contains(v)
        }) {
            return Err(CoordError::InexactGpuOffset);
        }
        Ok(self.0.map(|v| v as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn represented_float_floor_and_signed_zero() {
        for (value, expected) in [
            (0.0, 0),
            (-0.0, 0),
            (0.001, 0),
            (-0.001, -1),
            (0.01, 1),
            (-0.01, -2),
            (0.03, 2),
            (-0.03, -3),
            (0.1, 10),
            (-0.1, -11),
            (0.25, 25),
            (-0.25, -25),
            (f64::from_bits(1), 0),
            (-f64::from_bits(1), -1),
            (WORLD_LIMIT_M, WORLD_LIMIT_CM),
            (-WORLD_LIMIT_M, -WORLD_LIMIT_CM),
        ] {
            assert_eq!(WorldPoint::new([value; 3]).unwrap().voxel().cm(), [expected; 3]);
        }
    }

    #[test]
    fn adjacent_floats_at_exact_cell_planes() {
        let p = 0.25_f64.to_bits();
        let n = (-0.25_f64).to_bits();
        for (bits, expected) in [(p - 1, 24), (p, 25), (p + 1, 25),
            (n - 1, -25), (n, -25), (n + 1, -26)] {
            assert_eq!(
                WorldPoint::new([f64::from_bits(bits); 3]).unwrap().voxel().cm(),
                [expected; 3]
            );
        }
    }

    #[test]
    fn invalid_inputs_and_overflow() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(WorldPoint::new([value, 0.0, 0.0]), Err(CoordError::NonFinite));
        }
        for value in [WORLD_LIMIT_M + 1.0, -WORLD_LIMIT_M - 1.0] {
            assert_eq!(WorldPoint::new([value; 3]), Err(CoordError::OutsideWorld));
        }
        assert_eq!(WorldVoxel::new([i64::MIN; 3]), Err(CoordError::OutsideWorld));
        let edge = WorldVoxel::new([WORLD_LIMIT_CM; 3]).unwrap();
        assert_eq!(edge.checked_offset([1, 0, 0]), Err(CoordError::OutsideWorld));
        assert_eq!(edge.checked_offset([i64::MAX, 0, 0]), Err(CoordError::Overflow));
        assert_eq!(RegionLocal::new([512, 0, 0]), Err(CoordError::InvalidLocal));
        assert_eq!(RegionKey::new([i64::MAX; 3]), Err(CoordError::OutsideWorld));
    }

    #[test]
    fn negative_region_seams_and_partial_edge() {
        for (value, root, local) in [
            (-513, -2, 511),
            (-512, -1, 0),
            (-1, -1, 511),
            (0, 0, 0),
            (511, 0, 511),
            (512, 1, 0),
        ] {
            let v = WorldVoxel::new([value; 3]).unwrap();
            let (r, l) = v.split();
            assert_eq!(r.components(), [root; 3]);
            assert_eq!(l.components(), [local; 3]);
            assert_eq!(WorldVoxel::from_region(r, l), Ok(v));
        }
        let edge = WorldVoxel::new([WORLD_LIMIT_CM; 3]).unwrap();
        let (r, _) = edge.split();
        assert_eq!(
            WorldVoxel::from_region(r, RegionLocal::new([511; 3]).unwrap()),
            Err(CoordError::OutsideWorld)
        );
    }

    #[test]
    fn region_and_leaf_path_round_trip() {
        for x in -4096_i64..4096 {
            let v = WorldVoxel::new([x, -3 * x, 7 * x + 5]).unwrap();
            let (r, l) = v.split();
            assert_eq!(WorldVoxel::from_region(r, l), Ok(v));
            let mut reconstructed = [0_u16; 3];
            for depth in 0..3 {
                let child = u16::from(l.child_index(depth).unwrap());
                let shift = 7 - 2 * depth;
                reconstructed[0] |= (child & 3) << shift;
                reconstructed[1] |= ((child >> 2) & 3) << shift;
                reconstructed[2] |= (child >> 4) << shift;
            }
            let leaf = l.leaf_index() as u16;
            reconstructed[0] |= leaf & 7;
            reconstructed[1] |= (leaf >> 3) & 7;
            reconstructed[2] |= leaf >> 6;
            assert_eq!(reconstructed, l.components());
            assert_eq!(l.child_index(3), None);
        }
    }

    #[test]
    fn large_world_rebase_and_narrowing() {
        for origin in [-WORLD_LIMIT_CM + 512, WORLD_LIMIT_CM - 512] {
            let anchor = WorldVoxel::new([origin; 3]).unwrap();
            let v = anchor.checked_offset([-1, 17, 511]).unwrap();
            let local = v.relative_to(anchor).unwrap();
            assert_eq!(local.cm(), [-1, 17, 511]);
            assert_eq!(local.exact_f32(), Ok([-1.0, 17.0, 511.0]));
            assert_eq!(WorldVoxel::from_relative(anchor, local), Ok(v));
            let adjacent = anchor.checked_offset([512, 0, 0]).unwrap();
            assert_eq!(
                WorldVoxel::from_relative(adjacent, v.relative_to(adjacent).unwrap()),
                Ok(v)
            );
        }
        let near = WorldVoxel::new([-WORLD_LIMIT_CM; 3]).unwrap();
        let far = WorldVoxel::new([WORLD_LIMIT_CM; 3]).unwrap();
        assert_eq!(far.relative_to(near), Err(CoordError::RebaseTooFar));
        let limit = MAX_EXACT_F32_OFFSET_CM;
        assert_eq!(RebasedVoxel::new([-limit, limit, 0]).exact_f32(),
            Ok([-limit as f32, limit as f32, 0.0]));
        assert_eq!(RebasedVoxel::new([limit + 1, 0, 0]).exact_f32(),
            Err(CoordError::InexactGpuOffset));
        assert_eq!(RebasedVoxel::new([i32::MIN, 0, 0]).exact_f32(),
            Err(CoordError::InexactGpuOffset));
    }
}
