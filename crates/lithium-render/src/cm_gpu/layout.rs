use super::CmGpuError;
use bytemuck::{Pod, Zeroable};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;

/// Status words shared verbatim with the `CM_*` values in `cm_trace.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum CmStatus {
    /// The half-open segment found no occupied cell.
    Miss = 0,
    /// A material was found (lookup includes air; tracing excludes it).
    Hit = 1,
    /// The queried root is unknown, rather than known air.
    Pending = 2,
    /// The per-query root/child probe allowance was exhausted.
    Budget = 3,
    /// A header, reference, descriptor or addressed leaf record was invalid.
    InvalidSnapshot = 4,
    /// Input violates the selected bounded ray contract.
    InvalidRay = 5,
}

/// Storage ABI twin of `CmRay` in `cm_trace.wgsl` (48 bytes, three vec4 rows).
/// Public fields permit explicit malformed-input validation. Prefer
/// [`Self::from_exact`] for application rays and [`Self::lookup`] for cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct CmRay {
    /// Nonnegative centimetre cell relative to the export's integer anchor.
    pub cell: [i32; 3],
    /// Maximum root/child probes, including implicit default children.
    pub work: u32,
    /// Exact fractions in quarter-cell units, each in 0..=3.
    pub fraction_q: [u32; 3],
    /// Reserved; must be zero.
    pub pad0: u32,
    /// Signed integer displacement over segment parameter 0 <= u < 1.
    pub displacement: [i32; 3],
    /// Reserved; must be zero.
    pub pad1: u32,
}

impl CmRay {
    /// Adapt without rounding: subtract the integer world anchor before
    /// narrowing, and require exactly representable quarter fractions.
    pub fn from_exact(window: ExportWindow, ray: &ExactRay, work: u32) -> Result<Self, CmGpuError> {
        let mut input = Self::lookup(window, ray.origin().cell(), work)?;
        let extent = window.extent_cm();
        for (axis, extent) in extent.into_iter().enumerate() {
            let quarter = ray.origin().fraction_cm()[axis] * 4.0;
            let delta = ray.displacement_cm()[axis];
            if quarter != quarter.trunc()
                || !(-1024.0..=1024.0).contains(&delta)
                || delta != delta.trunc()
            {
                return Err(CmGpuError::Ray);
            }
            input.fraction_q[axis] = quarter as u32;
            input.displacement[axis] = delta as i32;
            let end = 4 * input.cell[axis] + quarter as i32 + 4 * delta as i32;
            if !(0..=4 * extent as i32).contains(&end) {
                return Err(CmGpuError::Ray);
            }
        }
        if input.displacement == [0; 3] {
            return Err(CmGpuError::Ray);
        }
        Ok(input)
    }

    /// A lookup query with zero displacement. Both shader entries validate
    /// the input fields; the lookup entry does not walk the segment.
    pub fn lookup(window: ExportWindow, cell: WorldVoxel, work: u32) -> Result<Self, CmGpuError> {
        check_window(window)?;
        let anchor = window.anchor_cm();
        let extent = window.extent_cm();
        let world = cell.cm();
        let mut local = [0; 3];
        for axis in 0..3 {
            let value = world[axis] - anchor[axis];
            if value < 0 || value >= i64::from(extent[axis]) {
                return Err(CmGpuError::Ray);
            }
            local[axis] = value as i32;
        }
        Ok(Self {
            cell: local,
            work,
            ..Self::zeroed()
        })
    }

    /// Reconstruct a checked exact CPU ray for parity or diagnostics.
    pub fn to_exact(self, window: ExportWindow) -> Result<ExactRay, CmGpuError> {
        check_window(window)?;
        if self.pad0 != 0 || self.pad1 != 0 || self.fraction_q.iter().any(|&q| q > 3) {
            return Err(CmGpuError::Ray);
        }
        let anchor = window.anchor_cm();
        let cell = WorldVoxel::new(std::array::from_fn(|axis| {
            anchor[axis] + i64::from(self.cell[axis])
        }))
        .map_err(|_| CmGpuError::Ray)?;
        let origin = RayOrigin::new(cell, self.fraction_q.map(|q| f64::from(q) * 0.25))
            .map_err(|_| CmGpuError::Ray)?;
        let ray = ExactRay::segment(origin, self.displacement.map(f64::from))
            .map_err(|_| CmGpuError::Ray)?;
        if Self::from_exact(window, &ray, self.work)? != self {
            return Err(CmGpuError::Ray);
        }
        Ok(ray)
    }
}

/// Storage ABI twin of `CmHit` in `cm_trace.wgsl`, `cm_trace_q12.wgsl`,
/// `cm_diagnostic.wgsl`, `cm_material.wgsl` and `cm_surface.wgsl` (48 bytes).
/// `t_num/t_den` is the exact segment parameter; it is not a metre distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct CmHit {
    /// Raw [`CmStatus`] word; [`Self::kind`] rejects unrecognized values.
    pub status: u32,
    /// Material ID for a hit, otherwise zero.
    pub material: u32,
    /// Nonnegative numerator of the segment parameter.
    pub t_num: u32,
    /// Positive denominator of the segment parameter.
    pub t_den: u32,
    /// Window-local hit cell, or current cell on pending/budget results.
    pub cell: [i32; 3],
    /// Consumed root/child probes.
    pub probes: u32,
    /// Entry faces opposite travel; ties can set more than one axis.
    pub normal: [i32; 3],
    /// Reserved zero.
    pub pad: u32,
}

impl CmHit {
    /// Decode the status without an unchecked enum conversion.
    pub fn kind(self) -> Option<CmStatus> {
        CmStatus::from_raw(self.status)
    }
}

impl CmStatus {
    pub(super) fn from_raw(status: u32) -> Option<Self> {
        Some(match status {
            0 => CmStatus::Miss,
            1 => CmStatus::Hit,
            2 => CmStatus::Pending,
            3 => CmStatus::Budget,
            4 => CmStatus::InvalidSnapshot,
            5 => CmStatus::InvalidRay,
            _ => return None,
        })
    }
}

pub(super) fn check_window(window: ExportWindow) -> Result<(), CmGpuError> {
    if window.regions().into_iter().any(|n| !(1..=2).contains(&n)) {
        return Err(CmGpuError::Window);
    }
    Ok(())
}

// WGSL uses raw u32 words for these records; names/order below are the twin
// of header reads, branch records and leaf descriptors in cm_snapshot.wgsl.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct Header {
    pub words: [u32; 16],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct Branch {
    pub first_child: u32,
    pub mask_lo: u32,
    pub mask_hi: u32,
    pub default_material: u32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct LeafDescriptor {
    pub offset: u32,
    pub byte_len: u32,
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<Header>() == 64);
    assert!(size_of::<Branch>() == 16);
    assert!(offset_of!(Branch, default_material) == 12);
    assert!(size_of::<LeafDescriptor>() == 8);
    assert!(offset_of!(LeafDescriptor, byte_len) == 4);
    assert!(size_of::<CmRay>() == 48);
    assert!(offset_of!(CmRay, work) == 12);
    assert!(offset_of!(CmRay, fraction_q) == 16);
    assert!(offset_of!(CmRay, pad0) == 28);
    assert!(offset_of!(CmRay, displacement) == 32);
    assert!(offset_of!(CmRay, pad1) == 44);
    assert!(size_of::<CmHit>() == 48);
    assert!(offset_of!(CmHit, cell) == 16);
    assert!(offset_of!(CmHit, probes) == 28);
    assert!(offset_of!(CmHit, normal) == 32);
    assert!(offset_of!(CmHit, pad) == 44);
};
