//! CPU transport oracle. Its caller supplies an authoritative snapshot query;
//! unknown and exhausted work never turn into a clear visibility segment.

use super::super::{LightningEnergy, LightningError};
use super::{PreparedStormTransport, config::StormCell};
use crate::cm_gpu::{CmHit, CmRayQ12, CmStatus, CmSurfaceKind, CmSurfacePoint};
use glam::Vec3;
use lithium_core::cm_tree::ExportWindow;

/// Independent transport uncertainty bits. Zero means all contributing queries
/// were known (a known blocker is also resolved). Unknown light is suppressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StormStatus(pub u32);

impl StormStatus {
    /// At least one contributing shadow entered unknown snapshot data.
    pub const PENDING: u32 = 1;
    /// At least one contributing shadow exhausted its descriptor/voxel budget.
    pub const BUDGET: u32 = 2;
    /// Malformed snapshot, ray, point association or exposure data.
    pub const INVALID: u32 = 4;

    pub(super) fn from_query(status: CmStatus) -> Self {
        Self(match status {
            CmStatus::Miss | CmStatus::Hit => 0,
            CmStatus::Pending => Self::PENDING,
            CmStatus::Budget => Self::BUDGET,
            CmStatus::InvalidSnapshot | CmStatus::InvalidRay => Self::INVALID,
        })
    }
}

/// Construct the exact half-open secondary segment used by the GPU. Surface
/// callers add one signed outward Q12 tick to a validated single-face point.
/// The source endpoint may lie on the window boundary; origins may not.
pub fn shadow_ray_q12(
    window: ExportWindow,
    origin_q12: [i32; 3],
    source_q12: [i32; 3],
    work: u32,
) -> Result<CmRayQ12, LightningError> {
    let extent = window.extent_cm();
    if window.regions().iter().any(|v| !(1..=2).contains(v))
        || (0..3).any(|axis| {
            origin_q12[axis] < 0
                || i64::from(origin_q12[axis]) >= i64::from(extent[axis]) * 4096
                || source_q12[axis] < 0
                || i64::from(source_q12[axis]) > i64::from(extent[axis]) * 4096
        })
        || origin_q12 == source_q12
    {
        return Err(LightningError::Invalid);
    }
    Ok(CmRayQ12 {
        cell: origin_q12.map(|v| v / 4096),
        work,
        fraction_q12: origin_q12.map(|v| (v % 4096) as u32),
        pad0: 0,
        displacement_q12: std::array::from_fn(|axis| source_q12[axis] - origin_q12[axis]),
        pad1: 0,
    })
}

/// Retained CPU oracle for the same admitted approximate cloud/point-emitter
/// tier. Construction performs fixed cloud visibility queries; exposure updates
/// and pixel evaluation allocate nothing. This is validation support, not the
/// real-time GPU implementation. Surface visibility is queried per oracle pixel.
pub struct StormReference {
    prepared: PreparedStormTransport,
    cloud_visibility: Vec<StormCell>,
    irradiance: Vec<StormCell>,
    powers: [f32; 32],
    active: bool,
}

impl StormReference {
    /// Build immutable cloud visibility with a caller-owned exact snapshot.
    /// The callback receives the same quantized segments and work allowance as
    /// the shader. Return its authoritative status, including unknown/budget.
    pub fn new(
        prepared: PreparedStormTransport,
        mut trace: impl FnMut(CmRayQ12) -> CmStatus,
    ) -> Result<Self, LightningError> {
        let cells = prepared.admission.cloud_cells as usize;
        let bins = prepared.emitters.len();
        let mut cloud_visibility = Vec::new();
        let mut irradiance = Vec::new();
        cloud_visibility
            .try_reserve_exact(cells * bins)
            .map_err(|_| LightningError::Allocation)?;
        irradiance
            .try_reserve_exact(cells)
            .map_err(|_| LightningError::Allocation)?;
        irradiance.resize(cells, StormCell::default());
        for cell in 0..cells {
            let position = grid_position(&prepared, cell as u32);
            let p = Vec3::from_array(position.map(|v| v as f32 / 4096.0));
            for emitter in &prepared.emitters {
                let mut entry = StormCell::default();
                if density(&prepared, p) > 0.0 {
                    let status = shadow_ray_q12(
                        prepared.window,
                        position,
                        emitter.position_q12,
                        prepared.config.trace_work,
                    )
                    .map(&mut trace)
                    .unwrap_or(CmStatus::InvalidRay);
                    entry.status = StormStatus::from_query(status).0;
                    if status == CmStatus::Miss {
                        let source =
                            Vec3::from_array(emitter.position_q12.map(|v| v as f32 / 4096.0));
                        let d2 = (source - p)
                            .length_squared()
                            .max(prepared.uniform.optics[1]);
                        entry.value = incoming(&prepared, p, source) / d2;
                    }
                }
                cloud_visibility.push(entry);
            }
        }
        Ok(Self {
            prepared,
            cloud_visibility,
            irradiance,
            powers: [0.0; 32],
            active: false,
        })
    }

    /// Reweight cached visibility with every physical edge's pulse exposure.
    pub fn write_exposure(&mut self, energy: &[LightningEnergy]) -> Result<(), LightningError> {
        let expected = self
            .prepared
            .emitters
            .last()
            .map_or(0, |e| e.first_edge + e.edge_count) as usize;
        if energy.len() != expected {
            return Err(LightningError::ExposureCount);
        }
        if energy.iter().any(|e| {
            !e.value.is_finite() || !(0.0..=1e6).contains(&e.value) || e.reserved != [0; 3]
        }) {
            return Err(LightningError::Invalid);
        }
        self.active = energy.iter().any(|e| e.value > 0.0);
        for (bin, emitter) in self.prepared.emitters.iter().enumerate() {
            self.powers[bin] = energy
                [emitter.first_edge as usize..(emitter.first_edge + emitter.edge_count) as usize]
                .iter()
                .map(|e| e.value)
                .sum();
        }
        let bins = self.prepared.emitters.len();
        for (cell, result) in self.irradiance.iter_mut().enumerate() {
            *result = StormCell::default();
            for bin in 0..bins {
                if self.powers[bin] > 0.0 {
                    let cache = self.cloud_visibility[cell * bins + bin];
                    result.value += self.powers[bin] * cache.value;
                    result.status |= cache.status;
                }
            }
        }
        Ok(())
    }

    /// Composite onto the already depth-clipped plasma-only R07 pixel. Its
    /// surface gain must be zero: this tier supplies occluded surface light.
    pub fn pixel(
        &self,
        rgba: [u8; 4],
        ray: CmRayQ12,
        hit: CmHit,
        point: CmSurfacePoint,
        mut trace: impl FnMut(CmRayQ12) -> CmStatus,
    ) -> ([u8; 4], StormStatus) {
        if !self.active {
            return (rgba, StormStatus(0));
        }
        let Some(kind) = hit.kind() else {
            return (rgba, StormStatus(StormStatus::INVALID));
        };
        if !matches!(kind, CmStatus::Miss | CmStatus::Hit) {
            return (rgba, StormStatus::from_query(kind));
        }
        if point != crate::cm_gpu::surface_point(ray, hit)
            || matches!(point.kind(), CmSurfaceKind::Malformed)
        {
            return (rgba, StormStatus(StormStatus::INVALID));
        }
        let (mut light, mut status) = self.surface_light(point, &mut trace);
        let origin = Vec3::from_array(std::array::from_fn(|axis| {
            ray.cell[axis] as f32 + ray.fraction_q12[axis] as f32 / 4096.0
        }));
        let delta = Vec3::from_array(ray.displacement_q12.map(|v| v as f32 / 4096.0));
        let limit = if kind == CmStatus::Hit {
            if hit.t_den == 0 {
                return (rgba, StormStatus(StormStatus::INVALID));
            }
            hit.t_num as f32 / hit.t_den as f32
        } else {
            1.0
        };
        let step = delta * limit / self.prepared.config.march_steps as f32;
        let step_cm = step.length();
        let mut transmittance = 1.0;
        let cloud = self.prepared.config.cloud;
        for sample in 0..self.prepared.config.march_steps {
            let p = origin + (sample as f32 + 0.5) * step;
            let density = density(&self.prepared, p);
            if density > 0.0 {
                let incident = self.sample(p);
                let attenuation = (-cloud.extinction_per_cm * density * step_cm).exp();
                light += transmittance
                    * (1.0 - attenuation)
                    * cloud.albedo
                    * incident.value
                    * cloud.gain_cm2
                    * 0.079_577_47;
                transmittance *= attenuation;
                status.0 |= incident.status;
            }
        }
        (
            blend(rgba, light, self.prepared.uniform.tint_surface, kind),
            status,
        )
    }

    /// Exact-visibility surface contribution for fixtures. Geometry is the
    /// paired Q12 single-face point; uncertain emitters add no guessed light.
    pub fn surface_light(
        &self,
        point: CmSurfacePoint,
        mut trace: impl FnMut(CmRayQ12) -> CmStatus,
    ) -> (f32, StormStatus) {
        let mut light = 0.0;
        let mut uncertainty = StormStatus(0);
        if point.kind() != CmSurfaceKind::Face
            || !self.active
            || self.prepared.uniform.tint_surface[3] == 0.0
        {
            return (light, uncertainty);
        }
        let p = Vec3::from_array(point.position_q12.map(|v| v as f32 / 4096.0));
        let normal = Vec3::from_array(point.normal.map(|v| v as f32));
        let start = std::array::from_fn(|axis| point.position_q12[axis] + point.normal[axis]);
        for (bin, emitter) in self.prepared.emitters.iter().enumerate() {
            if self.powers[bin] == 0.0 {
                continue;
            }
            let source = Vec3::from_array(emitter.position_q12.map(|v| v as f32 / 4096.0));
            let to_light = source - p;
            let d2 = to_light
                .length_squared()
                .max(self.prepared.uniform.optics[1]);
            let lambert = normal.dot(to_light / d2.sqrt()).max(0.0);
            if lambert > 0.0 {
                let status = shadow_ray_q12(
                    self.prepared.window,
                    start,
                    emitter.position_q12,
                    self.prepared.config.trace_work,
                )
                .map(&mut trace)
                .unwrap_or(CmStatus::InvalidRay);
                uncertainty.0 |= StormStatus::from_query(status).0;
                if status == CmStatus::Miss {
                    let value = lambert * incoming(&self.prepared, p, source) / d2;
                    light += self.powers[bin] * value * self.prepared.uniform.tint_surface[3];
                }
            }
        }
        (light, uncertainty)
    }

    fn sample(&self, p: Vec3) -> StormCell {
        let cloud = self.prepared.config.cloud;
        let radii = Vec3::from_array(cloud.radii_cm);
        let coordinate = (p - Vec3::from_array(cloud.center_cm) + radii) / (2.0 * radii);
        if coordinate.cmplt(Vec3::ZERO).any() || coordinate.cmpge(Vec3::ONE).any() {
            return StormCell::default();
        }
        let dims = self.prepared.config.grid;
        interpolate(&self.irradiance, dims, coordinate)
    }
}

fn interpolate(grid: &[StormCell], dims: [u32; 3], coordinate: Vec3) -> StormCell {
    // Mirror storm_sample's center alignment, clamp, corner order and scalar
    // multiply/add order. Status is an OR, never an interpolated integer.
    let grid_position = (coordinate * Vec3::from_array(dims.map(|v| v as f32)) - Vec3::splat(0.5))
        .clamp(Vec3::ZERO, Vec3::from_array(dims.map(|v| (v - 1) as f32)));
    let lower = grid_position.floor().to_array().map(|v| v as u32);
    let upper: [u32; 3] = std::array::from_fn(|axis| (lower[axis] + 1).min(dims[axis] - 1));
    let fraction = grid_position - Vec3::from_array(lower.map(|v| v as f32));
    let mut result = StormCell::default();
    for corner in 0..8 {
        let high: [bool; 3] = std::array::from_fn(|axis| corner & (1 << axis) != 0);
        let xyz: [u32; 3] =
            std::array::from_fn(|axis| if high[axis] { upper[axis] } else { lower[axis] });
        let weights: [f32; 3] = std::array::from_fn(|axis| {
            if high[axis] {
                fraction[axis]
            } else {
                1.0 - fraction[axis]
            }
        });
        let weight = (weights[0] * weights[1]) * weights[2];
        if weight > 0.0 {
            let sample = grid[(xyz[0] + dims[0] * (xyz[1] + dims[1] * xyz[2])) as usize];
            result.value += weight * sample.value;
            result.status |= sample.status;
        }
    }
    result
}

fn grid_position(prepared: &PreparedStormTransport, index: u32) -> [i32; 3] {
    let dims = prepared.config.grid;
    let xyz = [
        index % dims[0],
        (index / dims[0]) % dims[1],
        index / (dims[0] * dims[1]),
    ];
    let cloud = prepared.config.cloud;
    std::array::from_fn(|axis| {
        let p = cloud.center_cm[axis] - cloud.radii_cm[axis]
            + (xyz[axis] as f32 + 0.5) * (2.0 * cloud.radii_cm[axis] / dims[axis] as f32);
        (p * 4096.0 + 0.5).floor() as i32
    })
}

fn density(prepared: &PreparedStormTransport, p: Vec3) -> f32 {
    let cloud = prepared.config.cloud;
    let q = (p - Vec3::from_array(cloud.center_cm)) / Vec3::from_array(cloud.radii_cm);
    let shape = (1.0 - q.length_squared()).max(0.0);
    shape * shape
}

fn incoming(prepared: &PreparedStormTransport, a: Vec3, b: Vec3) -> f32 {
    let step = (b - a) / prepared.config.shadow_steps as f32;
    let mut value = 0.0;
    for n in 0..prepared.config.shadow_steps {
        value += density(prepared, a + (n as f32 + 0.5) * step);
    }
    (-prepared.config.cloud.extinction_per_cm * step.length() * value).exp()
}

fn blend(rgba: [u8; 4], light: f32, tint: [f32; 4], kind: CmStatus) -> [u8; 4] {
    if light == 0.0 {
        return rgba;
    }
    let mut result = rgba;
    for channel in 0..3 {
        let s = f32::from(rgba[channel]) / 255.0;
        let linear = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
        let bright = 1.0 - (1.0 - linear) * (-light * tint[channel]).exp();
        let encoded = if bright <= 0.0031308 {
            bright * 12.92
        } else {
            1.055 * bright.powf(1.0 / 2.4) - 0.055
        };
        result[channel] = (encoded.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    if kind == CmStatus::Miss {
        result[3] = 255;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trilinear_centers_are_exact_and_only_nonzero_corners_propagate_uncertainty() {
        let mut grid = [StormCell::default(); 8];
        for (index, cell) in grid.iter_mut().enumerate() {
            cell.value = index as f32;
        }
        grid[0].status = StormStatus::PENDING;
        grid[1].status = StormStatus::BUDGET;
        grid[2].status = StormStatus::INVALID;
        let first = interpolate(&grid, [2; 3], Vec3::splat(0.25));
        assert_eq!((first.value, first.status), (0.0, StormStatus::PENDING));
        let last = interpolate(&grid, [2; 3], Vec3::splat(0.75));
        assert_eq!((last.value, last.status), (7.0, 0));
        let center = interpolate(&grid, [2; 3], Vec3::splat(0.5));
        assert_eq!((center.value, center.status), (3.5, 7));
        let x_pair = interpolate(&grid, [2; 3], Vec3::new(0.5, 0.25, 0.25));
        assert_eq!(
            (x_pair.value, x_pair.status),
            (0.5, StormStatus::PENDING | StormStatus::BUDGET)
        );
        let edge = interpolate(&grid, [2; 3], Vec3::splat(0.01));
        assert_eq!((edge.value, edge.status), (first.value, first.status));
        // A linear irradiance ramp stays continuous across the old nearest
        // cell boundary; this directly exercises the observed banding cause.
        let before = interpolate(&grid, [2; 3], Vec3::new(0.499, 0.25, 0.25));
        let after = interpolate(&grid, [2; 3], Vec3::new(0.501, 0.25, 0.25));
        assert!((after.value - before.value - 0.004).abs() < 1e-6);
    }
}
