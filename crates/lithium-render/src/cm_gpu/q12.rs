use super::{CmGpuError, layout::check_window};
use bytemuck::{Pod, Zeroable};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;

/// Exact subcell ticks per centimetre; twin of `CM_Q12_TICKS` in
/// `cm_trace_q12.wgsl`. This refines ray inputs, not the one-centimetre cells.
pub const Q12_TICKS_PER_CM: u32 = 4096;

/// Storage ABI twin of `CmRayQ12` in `cm_trace_q12.wgsl` and `cm_surface.wgsl` (48 bytes).
/// Fractions and displacements use exact 1/4096 cm ticks. This is a separate
/// input contract from [`super::CmRay`] over the same V1 snapshot.
/// [`super::WideRayQ12`] wraps this layout for V2 snapshots.
/// Prefer [`Self::from_exact`] for checked, lossless adaptation. Explicit
/// camera rounding belongs to [`crate::cm_camera::PerspectiveQ12`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct CmRayQ12 {
    /// Nonnegative centimetre cell relative to the export's integer anchor.
    pub cell: [i32; 3],
    /// Maximum root/child probes, including implicit default children.
    pub work: u32,
    /// Exact fractional ticks, each in 0..4096 (exclusive upper bound).
    pub fraction_q12: [u32; 3],
    /// Reserved; must be zero.
    pub pad0: u32,
    /// Signed ticks over the half-open segment parameter 0 <= u < 1.
    pub displacement_q12: [i32; 3],
    /// Reserved; must be zero.
    pub pad1: u32,
}

impl CmRayQ12 {
    /// Adapt an exact ray without rounding. Subtract the integer anchor
    /// before narrowing; reject off-lattice inputs, zero displacement and
    /// segments leaving the window. The excluded endpoint may touch its edge.
    pub fn from_exact(window: ExportWindow, ray: &ExactRay, work: u32) -> Result<Self, CmGpuError> {
        check_window(window)?;
        Self::encode(window, ray, work)
    }

    // Both callers check their format's window cap before narrowing.
    pub(super) fn encode(
        window: ExportWindow,
        ray: &ExactRay,
        work: u32,
    ) -> Result<Self, CmGpuError> {
        let anchor = window.anchor_cm();
        let extent = window.extent_cm();
        let world = ray.origin().cell().cm();
        let scale = f64::from(Q12_TICKS_PER_CM);
        let mut input = Self {
            work,
            ..Self::zeroed()
        };
        for axis in 0..3 {
            let local = world[axis] - anchor[axis];
            let fraction = ray.origin().fraction_cm()[axis] * scale;
            let delta = ray.displacement_cm()[axis] * scale;
            let limit = f64::from(extent[axis]) * scale;
            if local < 0
                || local >= i64::from(extent[axis])
                || fraction != fraction.trunc()
                || !(-limit..=limit).contains(&delta)
                || delta != delta.trunc()
            {
                return Err(CmGpuError::RayQ12);
            }
            input.cell[axis] = local as i32;
            input.fraction_q12[axis] = fraction as u32;
            input.displacement_q12[axis] = delta as i32;
            // At most 24 roots per axis, under 2^26 ticks per term.
            let end = Q12_TICKS_PER_CM as i32 * input.cell[axis] + fraction as i32 + delta as i32;
            if !(0..=(extent[axis] * Q12_TICKS_PER_CM) as i32).contains(&end) {
                return Err(CmGpuError::RayQ12);
            }
        }
        if input.displacement_q12 == [0; 3] {
            return Err(CmGpuError::RayQ12);
        }
        Ok(input)
    }

    /// Reconstruct the identical represented CPU segment, checking public
    /// fields by a lossless round trip. Integer ticks divided by 4096 are
    /// exactly representable in binary64, even at a distant integer anchor.
    pub fn to_exact(self, window: ExportWindow) -> Result<ExactRay, CmGpuError> {
        check_window(window)?;
        self.decode(window)
    }

    pub(super) fn decode(self, window: ExportWindow) -> Result<ExactRay, CmGpuError> {
        if self.pad0 != 0
            || self.pad1 != 0
            || self.fraction_q12.iter().any(|&q| q >= Q12_TICKS_PER_CM)
        {
            return Err(CmGpuError::RayQ12);
        }
        let anchor = window.anchor_cm();
        let cell = WorldVoxel::new(std::array::from_fn(|axis| {
            anchor[axis] + i64::from(self.cell[axis])
        }))
        .map_err(|_| CmGpuError::RayQ12)?;
        let scale = f64::from(Q12_TICKS_PER_CM);
        let origin = RayOrigin::new(cell, self.fraction_q12.map(|q| f64::from(q) / scale))
            .map_err(|_| CmGpuError::RayQ12)?;
        let ray = ExactRay::segment(origin, self.displacement_q12.map(|d| f64::from(d) / scale))
            .map_err(|_| CmGpuError::RayQ12)?;
        if Self::encode(window, &ray, self.work)? != self {
            return Err(CmGpuError::RayQ12);
        }
        Ok(ray)
    }
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<CmRayQ12>() == 48);
    assert!(offset_of!(CmRayQ12, work) == 12);
    assert!(offset_of!(CmRayQ12, fraction_q12) == 16);
    assert!(offset_of!(CmRayQ12, pad0) == 28);
    assert!(offset_of!(CmRayQ12, displacement_q12) == 32);
    assert!(offset_of!(CmRayQ12, pad1) == 44);
};
