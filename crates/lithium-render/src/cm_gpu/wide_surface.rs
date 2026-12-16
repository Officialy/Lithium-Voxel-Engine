//! Window-local point reconstruction for native-Int64 V2 traces.

use super::surface_point::point_within;
use super::wide::ROOT_LIMIT;
use super::{
    CmGpuError, CmHit, CmSurfacePass, CmSurfacePoint, WideQ12Batch, WideRayQ12, WideTraceReceipt,
};
use lithium_core::centimetres::REGION_EDGE_CM;

// Twin of the CM_SURFACE_EXTENT and CM_MATERIAL_EXTENT overrides that
// only the wide passes set.
pub(super) const WIDE_EXTENT_CM: u32 = ROOT_LIMIT * REGION_EDGE_CM as u32;

/// Reconstruct a point from a matched wide packet and its trace result.
///
/// The rounding and ownership rules match [`super::surface_point`]. Bounds
/// admit the 12,288 cm wide window. Products of a displacement and a hit
/// numerator stay below 2^52 and are formed in signed 64-bit arithmetic.
pub fn wide_surface_point(ray: WideRayQ12, hit: CmHit) -> CmSurfacePoint {
    point_within(ray.0, hit, WIDE_EXTENT_CM)
}

/// Optional GPU consumer that records a wide trace and derives one local
/// point per active query, with the [`CmSurfacePass`] storage layout,
/// rounding, binding and submission contract.
///
/// The device must enable [`wgpu::Features::SHADER_INT64`]. There is no
/// two-word fallback for wide travel products. Creation compiles one
/// pipeline; recording reuses it. Rebind after growth or a count change.
pub struct WideSurfacePass(CmSurfacePass);

impl WideSurfacePass {
    /// Allocate output and bind exactly the batch's current active prefix.
    pub fn new(device: &wgpu::Device, batch: &WideQ12Batch) -> Result<Self, CmGpuError> {
        if !device.features().contains(wgpu::Features::SHADER_INT64) {
            return Err(CmGpuError::Int64Required);
        }
        CmSurfacePass::with_extent(device, batch.inner(), Some(WIDE_EXTENT_CM)).map(Self)
    }

    /// Rebind after growth, a count change or a switch to another batch.
    /// On failure the old binding stays usable.
    pub fn rebind(
        &mut self,
        device: &wgpu::Device,
        batch: &WideQ12Batch,
    ) -> Result<(), CmGpuError> {
        self.0.rebind(device, batch.inner())
    }

    /// Upload, trace and reconstruct in order. Stale bindings and count
    /// mismatches are rejected before any packet reaches the queue.
    pub fn write_and_record(
        &self,
        batch: &mut WideQ12Batch,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: &[WideRayQ12],
    ) -> Result<WideTraceReceipt, CmGpuError> {
        self.0.check_binding(batch.inner())?;
        let receipt = batch.write_and_record(queue, encoder, input)?;
        self.0.reconstruct(encoder);
        Ok(receipt)
    }

    /// Retrace retained packets and reconstruct, e.g. after a same-window
    /// geometry edit.
    pub fn record_uploaded(
        &self,
        batch: &WideQ12Batch,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<WideTraceReceipt, CmGpuError> {
        self.0.check_binding(batch.inner())?;
        let receipt = batch.record_uploaded(encoder)?;
        self.0.reconstruct(encoder);
        Ok(receipt)
    }

    /// Storage for the next GPU consumer or an explicit capture. Only the
    /// first `receipt.count()` points are current in submission order.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        self.0.points_buffer()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CmRayQ12, CmStatus, Q12_TICKS_PER_CM, surface_point};
    use super::*;

    const Q: u32 = Q12_TICKS_PER_CM;

    fn wide(ray: CmRayQ12) -> WideRayQ12 {
        WideRayQ12(ray)
    }

    // A full-length diagonal across the widest window whose hit lies one
    // root before the excluded endpoint. Products reach 2^51 and beyond.
    #[test]
    fn full_width_reconstruction_needs_more_than_44_bits() {
        let edge = (WIDE_EXTENT_CM * Q) as i32;
        // Z starts one tick below the far boundary and travels to zero.
        let ray = CmRayQ12 {
            cell: [0, 0, 12287],
            work: 64,
            fraction_q12: [0, 0, Q - 1],
            pad0: 0,
            displacement_q12: [edge, edge - 1, -(edge - 1)],
            pad1: 0,
        };
        let root = 512 * Q;
        let hit = CmHit {
            status: CmStatus::Hit as u32,
            material: 7,
            t_num: 23 * root,
            t_den: 24 * root,
            cell: [23 * 512, 23 * 512 - 1, 512],
            probes: 24,
            normal: [-1, 0, 0],
            pad: 0,
        };
        assert!(u64::from(hit.t_num) * (edge as u64) > 1 << 51);
        let point = wide_surface_point(wide(ray), hit);
        // x = 23/24 * edge exactly; y and z round half away from zero.
        let y = ((i64::from(edge - 1) * 23 + 12) / 24) as i32;
        let z = (edge - 1) - y;
        assert_eq!(point.position(), Some([23 * root as i32, y, z]));
        assert_eq!((point.normal, point.material), (hit.normal, 7));
        // V1 must refuse the same records as malformed.
        assert_eq!(surface_point(ray, hit).status, u32::MAX);
    }

    #[test]
    fn wide_bounds_are_still_checked() {
        let edge = (WIDE_EXTENT_CM * Q) as i32;
        let base = CmRayQ12 {
            cell: [12287, 0, 0],
            work: 8,
            fraction_q12: [0; 3],
            pad0: 0,
            displacement_q12: [Q as i32, 1, 0],
            pad1: 0,
        };
        let hit = CmHit {
            status: CmStatus::Hit as u32,
            material: 1,
            t_num: 1,
            t_den: 2,
            cell: [12287, 0, 0],
            probes: 1,
            normal: [0, -1, 0],
            pad: 0,
        };
        assert_eq!(wide_surface_point(wide(base), hit).status, 1);
        for ray in [
            CmRayQ12 {
                cell: [12288, 0, 0],
                ..base
            },
            CmRayQ12 {
                displacement_q12: [Q as i32 + 1, 1, 0],
                ..base
            },
            CmRayQ12 {
                displacement_q12: [0, edge + 1, 0],
                cell: [0; 3],
                ..base
            },
        ] {
            assert_eq!(wide_surface_point(wide(ray), hit).status, u32::MAX);
        }
        let oversized = CmHit {
            t_den: (WIDE_EXTENT_CM * Q) + 1,
            ..hit
        };
        assert_eq!(wide_surface_point(wide(base), oversized).status, u32::MAX);
    }
}
