//! Explicit physical quantities and exact finest-grid counts.
//!
//! Nonnegative physical magnitudes reject NaN, infinity and negatives.
//! Signed velocities are separate. Integer counts never silently round
//! or saturate; metre-valued results are floating-point approximations.

use std::fmt;

use crate::cm_scale::CM_PER_METER;

/// Failure to represent a physical or discrete quantity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitError {
    /// NaN or infinity supplied as a physical quantity.
    NonFinite,
    /// A nonnegative quantity was given a negative value.
    Negative,
    /// Arithmetic result is too large for its representation.
    Overflow,
    /// A physical extent does not align to the centimetre lattice.
    NotCellAligned,
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonFinite => "non-finite physical quantity",
            Self::Negative => "negative physical magnitude",
            Self::Overflow => "physical quantity overflow",
            Self::NotCellAligned => "extent is not aligned to centimetre cells",
        })
    }
}

impl std::error::Error for UnitError {}

macro_rules! magnitude {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            /// Construct a finite nonnegative magnitude in the named SI unit.
            pub fn new(value: f64) -> Result<Self, UnitError> {
                if !value.is_finite() {
                    return Err(UnitError::NonFinite);
                }
                if value < 0.0 {
                    return Err(UnitError::Negative);
                }
                Ok(Self(if value == 0.0 { 0.0 } else { value }))
            }

            /// Read the magnitude in its named SI unit.
            pub const fn get(self) -> f64 {
                self.0
            }
        }
    };
}

magnitude!(
    /// Length in metres.
    LengthM
);
magnitude!(
    /// Area in square metres.
    AreaM2
);
magnitude!(
    /// Volume in cubic metres.
    VolumeM3
);
magnitude!(
    /// Duration in seconds.
    Seconds
);
magnitude!(
    /// Mass in kilograms.
    MassKg
);
magnitude!(
    /// Mass density in kilograms per cubic metre.
    DensityKgM3
);

/// Signed scalar velocity component in metres per second.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct VelocityMps(f64);

impl VelocityMps {
    /// Construct a finite signed velocity.
    pub fn new(value: f64) -> Result<Self, UnitError> {
        if !value.is_finite() {
            return Err(UnitError::NonFinite);
        }
        Ok(Self(if value == 0.0 { 0.0 } else { value }))
    }

    /// Return velocity in metres per second.
    pub const fn get(self) -> f64 {
        self.0
    }
}

// A product of validated finite nonnegative inputs can overflow but
// cannot be negative or NaN. Zero/subnormal rounding follows binary64.
fn product(a: f64, b: f64) -> Result<f64, UnitError> {
    let result = a * b;
    if result.is_finite() {
        Ok(result)
    } else {
        Err(UnitError::Overflow)
    }
}

impl LengthM {
    /// Compute rectangular area without mixing dimensions.
    pub fn checked_area(self, width: Self) -> Result<AreaM2, UnitError> {
        Ok(AreaM2(product(self.0, width.0)?))
    }
}

impl AreaM2 {
    /// Extrude a physical area through a physical length.
    pub fn checked_volume(self, depth: LengthM) -> Result<VolumeM3, UnitError> {
        Ok(VolumeM3(product(self.0, depth.0)?))
    }
}

impl VolumeM3 {
    /// Compute mass using physical density (not voxel count).
    pub fn checked_mass(self, density: DensityKgM3) -> Result<MassKg, UnitError> {
        Ok(MassKg(product(self.0, density.0)?))
    }
}

/// Exact number of finest-grid cells along a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoxelCount(u64);

impl VoxelCount {
    /// Construct a cell count; no world-extent or allocation policy implied.
    pub const fn new(cells: u64) -> Self {
        Self(cells)
    }

    /// Read exact integer count.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Convert to an approximate physical length; no inverse snapping.
    pub fn length_m(self) -> LengthM {
        LengthM(self.0 as f64 / CM_PER_METER as f64)
    }

    /// Add lengths in the finest lattice, rejecting overflow.
    pub fn checked_add(self, other: Self) -> Result<Self, UnitError> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or(UnitError::Overflow)
    }

    /// Compute the exact number of finest-grid face squares.
    pub fn area(self, width: Self) -> VoxelArea {
        VoxelArea(u128::from(self.0) * u128::from(width.0))
    }

    /// Convert a nonnegative legacy 1/16-metre extent only if it lies
    /// exactly on the centimetre lattice. 4 legacy cells = 25 cm.
    /// Keep unaligned physical lengths in metres until a rasterization
    /// policy has been explicitly selected.
    pub fn from_legacy_exact(cells: u64) -> Result<Self, UnitError> {
        let numerator = u128::from(cells) * CM_PER_METER as u128;
        if !numerator.is_multiple_of(16) {
            return Err(UnitError::NotCellAligned);
        }
        let cm = u64::try_from(numerator / 16).map_err(|_| UnitError::Overflow)?;
        Ok(Self(cm))
    }
}

/// Exact number of one-square-centimetre face elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoxelArea(u128);

impl VoxelArea {
    /// Construct an exact face-element count.
    pub const fn new(cells: u128) -> Self {
        Self(cells)
    }

    /// Read the exact area in square centimetres.
    pub const fn get(self) -> u128 {
        self.0
    }

    /// Convert to approximate square metres.
    pub fn area_m2(self) -> AreaM2 {
        AreaM2(self.0 as f64 / (CM_PER_METER * CM_PER_METER) as f64)
    }

    /// Exact volume of a rectangular extrusion; checked for u128 overflow.
    pub fn checked_volume(self, depth: VoxelCount) -> Result<VoxelVolume, UnitError> {
        self.0
            .checked_mul(u128::from(depth.0))
            .map(VoxelVolume)
            .ok_or(UnitError::Overflow)
    }
}

/// Exact number of one-cubic-centimetre cells, also integer millilitres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoxelVolume(u128);

impl VoxelVolume {
    /// Construct an exact cell volume.
    pub const fn new(cells: u128) -> Self {
        Self(cells)
    }

    /// Read the exact number of cubic centimetres.
    pub const fn get(self) -> u128 {
        self.0
    }

    /// Convert to approximate cubic metres.
    pub fn volume_m3(self) -> VolumeM3 {
        VolumeM3(self.0 as f64 / (CM_PER_METER * CM_PER_METER * CM_PER_METER) as f64)
    }

    /// Add exact volumes without saturation.
    pub fn checked_add(self, other: Self) -> Result<Self, UnitError> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or(UnitError::Overflow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_cube_preserves_size_and_mass() {
        let edge = VoxelCount::new(100);
        let area = edge.area(edge);
        let volume = area.checked_volume(edge).unwrap();
        assert_eq!(edge.length_m().get(), 1.0);
        assert_eq!(area.get(), 10_000);
        assert_eq!(area.area_m2().get(), 1.0);
        assert_eq!(volume.get(), 1_000_000);
        assert_eq!(volume.volume_m3().get(), 1.0);
        let mass = volume
            .volume_m3()
            .checked_mass(DensityKgM3::new(1000.0).unwrap())
            .unwrap();
        assert_eq!(mass.get(), 1000.0);
        assert_eq!(VoxelVolume::new(1).volume_m3().get(), 1e-6);
    }

    #[test]
    fn legacy_extent_alignment_is_explicit() {
        for n in 0..4096 {
            let converted = VoxelCount::from_legacy_exact(n);
            if n % 4 == 0 {
                assert_eq!(converted.unwrap().get(), n / 4 * 25);
            } else {
                assert_eq!(converted, Err(UnitError::NotCellAligned));
            }
        }
        assert_eq!(
            VoxelCount::from_legacy_exact(u64::MAX - 3),
            Err(UnitError::Overflow)
        );
    }

    #[test]
    fn physical_validation_and_signed_velocity() {
        assert_eq!(LengthM::new(-1.0), Err(UnitError::Negative));
        assert_eq!(LengthM::new(f64::NAN), Err(UnitError::NonFinite));
        assert_eq!(VolumeM3::new(f64::INFINITY), Err(UnitError::NonFinite));
        assert_eq!(Seconds::new(-0.0).unwrap().get().to_bits(), 0);
        assert_eq!(VelocityMps::new(-2.0).unwrap().get(), -2.0);
        assert_eq!(
            VelocityMps::new(f64::NEG_INFINITY),
            Err(UnitError::NonFinite)
        );
    }

    #[test]
    fn checked_geometry_and_physical_overflow() {
        let max = VoxelCount::new(u64::MAX);
        assert_eq!(
            max.checked_add(VoxelCount::new(1)),
            Err(UnitError::Overflow)
        );
        assert_eq!(max.area(max).checked_volume(max), Err(UnitError::Overflow));
        assert_eq!(
            VoxelVolume::new(u128::MAX).checked_add(VoxelVolume::new(1)),
            Err(UnitError::Overflow)
        );
        assert_eq!(
            LengthM::new(f64::MAX)
                .unwrap()
                .checked_area(LengthM::new(2.0).unwrap()),
            Err(UnitError::Overflow)
        );
        let world_edge = VoxelCount::new(26_800_000_001);
        assert_eq!(
            world_edge
                .area(world_edge)
                .checked_volume(world_edge)
                .unwrap()
                .get(),
            26_800_000_001_u128.pow(3)
        );
    }

    #[test]
    fn dimensioned_si_operations() {
        let length = LengthM::new(2.0).unwrap();
        let area = length.checked_area(LengthM::new(3.0).unwrap()).unwrap();
        let volume = area.checked_volume(LengthM::new(0.5).unwrap()).unwrap();
        assert_eq!(area.get(), 6.0);
        assert_eq!(volume.get(), 3.0);
        assert_eq!(
            volume
                .checked_mass(DensityKgM3::new(2700.0).unwrap())
                .unwrap()
                .get(),
            8100.0
        );
    }
}
