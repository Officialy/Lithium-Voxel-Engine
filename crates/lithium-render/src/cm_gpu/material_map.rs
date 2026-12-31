//! Host reference for cm_material.wgsl. Appearance is registry-local.

use super::{
    CmGpuError, CmHit, CmStatus, CmSurfacePoint, DIAGNOSTIC_FACE_SHIFT, DIAGNOSTIC_INITIAL,
    DIAGNOSTIC_MALFORMED, DIAGNOSTIC_MULTI, DIAGNOSTIC_UNKNOWN_STATUS, DiagnosticPixel,
    Q12_TICKS_PER_CM,
};
use lithium_core::cm_store::RegistryKey;

/// Complete V1 appearance mapping, keyed by the world's material identity.
/// The owner supplies all RGBA8 bytes, including alpha. ID zero is air and
/// never sampled. A different appearance for the same semantics may retain
/// the key. Changed ID semantics require a new key and snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmMaterialTable {
    registry: RegistryKey,
    pub(super) colors: [[u8; 4]; 256],
}

impl CmMaterialTable {
    /// Associate an explicit colour for every byte ID with one full key.
    pub fn new(registry: RegistryKey, colors: [[u8; 4]; 256]) -> Self {
        Self { registry, colors }
    }

    /// The identity checked against the immutable upload before binding.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    pub(super) fn check(&self, snapshot: RegistryKey) -> Result<(), CmGpuError> {
        if self.registry != snapshot {
            return Err(CmGpuError::MaterialRegistry {
                table: self.registry,
                snapshot,
            });
        }
        Ok(())
    }
}

/// Resolve one matched hit and point with the table for that trace's registry.
/// Bare records carry no registry identity. [`super::CmMaterialPass`] enforces
/// it when recording. Valid surfaces retain all signed entry axes. Non-hits
/// and inconsistent pairs write transparent black with an independent status.
pub fn material_pixel(
    hit: CmHit,
    point: CmSurfacePoint,
    table: &CmMaterialTable,
) -> DiagnosticPixel {
    pixel_within(hit, point, table, 1024)
}

// Twin of cm_material.wgsl with CM_MATERIAL_EXTENT = `extent_cm`. Cells
// and tick positions stay below 12,288 * 4,096 < 2^31 for every caller.
pub(super) fn pixel_within(
    hit: CmHit,
    point: CmSurfacePoint,
    table: &CmMaterialTable,
    extent_cm: u32,
) -> DiagnosticPixel {
    let empty = |status_flags| DiagnosticPixel {
        rgba: [0; 4],
        status_flags,
    };
    let Some(kind) = hit.kind() else {
        return empty(DIAGNOSTIC_UNKNOWN_STATUS);
    };
    if kind != CmStatus::Hit {
        return empty(hit.status);
    }
    let malformed = empty(hit.status | DIAGNOSTIC_MALFORMED);
    if point.status != hit.status
        || point.material != hit.material
        || point.normal != hit.normal
        || !(1..=255).contains(&hit.material)
        || hit.pad != 0
        || hit.t_den > extent_cm * Q12_TICKS_PER_CM
        || hit.t_num >= hit.t_den
        || (hit.normal == [0; 3]) != (hit.t_num == 0)
    {
        return malformed;
    }
    let mut faces = 0u32;
    for axis in 0..3 {
        // A secondary coordinate can round onto either boundary. Only
        // the signed entry axes require equality with a particular plane.
        let cell = hit.cell[axis];
        if !(0..extent_cm as i32).contains(&cell) {
            return malformed;
        }
        let ticks = Q12_TICKS_PER_CM as i32;
        let low = cell * ticks;
        let high = low + ticks;
        let position = point.position_q12[axis];
        match hit.normal[axis] {
            -1 if position == low => faces |= 1 << (2 * axis),
            1 if position == high => faces |= 2 << (2 * axis),
            0 if (low..=high).contains(&position) => {}
            _ => return malformed,
        }
    }
    let class = match faces.count_ones() {
        0 => DIAGNOSTIC_INITIAL,
        1 => 0,
        _ => DIAGNOSTIC_MULTI,
    };
    DiagnosticPixel {
        rgba: table.colors[point.material as usize],
        status_flags: hit.status | (faces << DIAGNOSTIC_FACE_SHIFT) | class,
    }
}
