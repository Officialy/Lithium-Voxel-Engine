//! Fixed capacities, an explicit emitter approximation and wire records.

use super::super::{LightningError, PreparedLightning};
use bytemuck::{Pod, Zeroable};
use glam::UVec2;
use lithium_core::cm_tree::ExportWindow;

/// A compact analytic density volume, in the prepared window's local cm.
/// Density is `max(0, 1 - length_squared((p-center)/radii))²` inside its ellipsoid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StormCloud {
    /// Center of the finite ellipsoid in local centimetres.
    pub center_cm: [f32; 3],
    /// Positive semiaxes; the entire bounding box must lie in the snapshot.
    pub radii_cm: [f32; 3],
    /// Extinction per centimetre at unit density, in `[0, 1]`.
    pub extinction_per_cm: f32,
    /// Scattering / extinction ratio in `[0, 1]`; scattering is isotropic.
    pub albedo: f32,
    /// Authored exposure-to-irradiance scale, `[0, 1e6]` square centimetres.
    pub gain_cm2: f32,
}

impl Default for StormCloud {
    fn default() -> Self {
        Self {
            center_cm: [256.0, 320.0, 256.0],
            radii_cm: [180.0, 160.0, 180.0],
            extinction_per_cm: 0.025,
            albedo: 0.9,
            gain_cm2: 16_384.0,
        }
    }
}

/// Explicit quality and resource limits for cloud and shadowed surface flash.
/// All physical edges contribute exposure. Up to `emitter_bins` consecutive
/// canonical edge bins use fixed geometry-weighted point centroids. This is a
/// declared spatial approximation; it is independent of visual subdivision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StormTransportConfig {
    /// Authored finite density field.
    pub cloud: StormCloud,
    /// Irradiance cells per axis, each in `[2, 32]`. Center-aligned trilinear
    /// sampling reads at most eight retained cells per camera step.
    pub grid: [u32; 3],
    /// Maximum contiguous canonical bins, in `[1, 32]`.
    pub emitter_bins: u32,
    /// Fixed camera integration samples, in `[1, 128]`.
    pub march_steps: u32,
    /// Fixed incoming cloud-extinction samples, in `[1, 32]`.
    pub shadow_steps: u32,
    /// Exact voxel traversal probes per secondary ray, in `[1, 65536]`.
    pub trace_work: u32,
    /// Admission bound `(pixels + grid_cells) * emitters * trace_work`, <=2^30.
    pub max_trace_probes: u64,
    /// Retained additional GPU bytes, at most 256 MiB; excludes the base pass.
    pub max_bytes: u64,
}

impl Default for StormTransportConfig {
    fn default() -> Self {
        Self {
            cloud: StormCloud::default(),
            grid: [8; 3],
            emitter_bins: 8,
            march_steps: 48,
            shadow_steps: 8,
            trace_work: 512,
            max_trace_probes: 1 << 27,
            max_bytes: 64 << 20,
        }
    }
}

/// Complete worst-case admission, not an elapsed-GPU-time claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StormAdmission {
    /// Retained point bins; every physical edge belongs to exactly one bin.
    pub emitters: u32,
    /// Fixed cloud irradiance cells.
    pub cloud_cells: u32,
    /// Maximum secondary visibility queries when both caches are dirty.
    pub secondary_rays: u64,
    /// Maximum snapshot descriptor/voxel probes for those queries.
    pub trace_probes: u64,
    /// Retained additional logical GPU bytes, including output and status.
    pub gpu_bytes: u64,
    /// Fixed camera-density samples at a fully valid active pixel.
    pub march_steps: u32,
}

/// One immutable quantized point emitter, with no dropped physical edges.
/// WGSL twin `StormEmitter`, 32 bytes. A bin's power is the sum of its edges'
/// current frame exposures; its centroid is fixed when geometry is admitted.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct StormEmitter {
    /// Local Q12 source position, rounded once during geometry preparation.
    pub position_q12: [i32; 3],
    /// First physical edge contributing exposure.
    pub first_edge: u32,
    /// Number of consecutive physical edges contributing exposure.
    pub edge_count: u32,
    /// Reserved zero words.
    pub reserved: [u32; 3],
}

/// Prepared fixed geometry and admission, also shared by the CPU oracle.
pub struct PreparedStormTransport {
    pub(super) config: StormTransportConfig,
    pub(super) emitters: Vec<StormEmitter>,
    pub(super) uniform: StormUniform,
    pub(super) admission: StormAdmission,
    pub(super) window: ExportWindow,
}

impl PreparedStormTransport {
    /// Reject counts, memory and worst-case traversal work before any GPU work.
    pub fn new(
        lightning: &PreparedLightning,
        size: UVec2,
        config: StormTransportConfig,
    ) -> Result<Self, LightningError> {
        let cloud = config.cloud;
        let extent = lightning.window().extent_cm();
        if size.x == 0
            || size.y == 0
            || config.grid.iter().any(|v| !(2..=32).contains(v))
            || !(1..=32).contains(&config.emitter_bins)
            || !(1..=128).contains(&config.march_steps)
            || !(1..=32).contains(&config.shadow_steps)
            || !(1..=65536).contains(&config.trace_work)
            || !(1..=1 << 30).contains(&config.max_trace_probes)
            || !(1..=256 << 20).contains(&config.max_bytes)
            || !cloud.extinction_per_cm.is_finite()
            || !(0.0..=1.0).contains(&cloud.extinction_per_cm)
            || !cloud.albedo.is_finite()
            || !(0.0..=1.0).contains(&cloud.albedo)
            || !cloud.gain_cm2.is_finite()
            || !(0.0..=1e6).contains(&cloud.gain_cm2)
            || (0..3).any(|axis| {
                !cloud.center_cm[axis].is_finite()
                    || !cloud.radii_cm[axis].is_finite()
                    || cloud.radii_cm[axis] <= 0.0
                    || cloud.center_cm[axis] - cloud.radii_cm[axis] < 0.0
                    || cloud.center_cm[axis] + cloud.radii_cm[axis] > extent[axis] as f32
            })
        {
            return Err(LightningError::Invalid);
        }
        let pixels = u64::from(size.x) * u64::from(size.y);
        if pixels > u64::from(u32::MAX) {
            return Err(LightningError::Budget);
        }
        let cells = config.grid.into_iter().product::<u32>();
        let bins = config.emitter_bins.min(lightning.edge_count() as u32);
        let secondary_rays = (pixels + u64::from(cells)) * u64::from(bins);
        let trace_probes = secondary_rays.saturating_mul(u64::from(config.trace_work));
        // One 16-byte cache item per secondary ray and resolved cloud cell;
        // an RGBA8 output, u32 per-pixel status, cached bin powers, emitters
        // and uniform. Each exposure is reduced to bins once, not per pixel.
        let gpu_bytes = (secondary_rays + u64::from(cells)) * 16
            + pixels * 8
            + u64::from(bins) * 48
            + size_of::<StormUniform>() as u64;
        if trace_probes > config.max_trace_probes || gpu_bytes > config.max_bytes {
            return Err(LightningError::Budget);
        }
        let mut emitters = Vec::new();
        emitters
            .try_reserve_exact(bins as usize)
            .map_err(|_| LightningError::Allocation)?;
        let edges = lightning.edge_count();
        for bin in 0..bins as usize {
            let first = bin * edges / bins as usize;
            let end = (bin + 1) * edges / bins as usize;
            let mut center = [0.0f64; 3];
            for edge in &lightning.edge_bounds()[first..end] {
                let start = edge.range[0] as usize;
                let count = edge.range[1] as usize;
                // Physical endpoints are unchanged by visual refinement.
                let a = lightning.segments()[start];
                let b = lightning.segments()[start + count - 1];
                for (axis, value) in center.iter_mut().enumerate() {
                    *value += 0.5
                        * (f64::from(a.start_radius_cm[axis]) + f64::from(b.end_fraction_cm[axis]));
                }
            }
            let total = (end - first) as f64;
            emitters.push(StormEmitter {
                position_q12: center.map(|v| (v / total * 4096.0).round() as i32),
                first_edge: first as u32,
                edge_count: (end - first) as u32,
                reserved: [0; 3],
            });
        }
        let style = lightning.style();
        let uniform = StormUniform {
            image: [size.x, size.y, bins, pixels as u32],
            grid: [config.grid[0], config.grid[1], config.grid[2], cells],
            counts: [
                config.march_steps,
                config.shadow_steps,
                config.trace_work,
                cells * (bins + 1),
            ],
            center_extinction: [
                cloud.center_cm[0],
                cloud.center_cm[1],
                cloud.center_cm[2],
                cloud.extinction_per_cm,
            ],
            radii_albedo: [
                cloud.radii_cm[0],
                cloud.radii_cm[1],
                cloud.radii_cm[2],
                cloud.albedo,
            ],
            tint_surface: [
                style.tint[0],
                style.tint[1],
                style.tint[2],
                style.surface_gain_cm2,
            ],
            optics: [cloud.gain_cm2, style.radius_cm * style.radius_cm, 0.0, 0.0],
        };
        Ok(Self {
            config,
            emitters,
            uniform,
            admission: StormAdmission {
                emitters: bins,
                cloud_cells: cells,
                secondary_rays,
                trace_probes,
                gpu_bytes,
                march_steps: config.march_steps,
            },
            window: lightning.window(),
        })
    }

    /// Declared quality policy and limits.
    pub fn config(&self) -> StormTransportConfig {
        self.config
    }
    /// Immutable canonical emitter bins.
    pub fn emitters(&self) -> &[StormEmitter] {
        &self.emitters
    }
    /// Logical memory and worst-case work admitted by this preparation.
    pub fn admission(&self) -> StormAdmission {
        self.admission
    }
}

/// WGSL twin `StormUniform`, seven 16-byte vectors.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct StormUniform {
    pub image: [u32; 4],
    pub grid: [u32; 4],
    pub counts: [u32; 4],
    pub center_extinction: [f32; 4],
    pub radii_albedo: [f32; 4],
    pub tint_surface: [f32; 4],
    pub optics: [f32; 4],
}

/// Cache coefficient and explicit uncertainty, WGSL twin `StormCell`.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub(super) struct StormCell {
    pub value: f32,
    pub status: u32,
    pub reserved: [u32; 2],
}
const _: () = {
    assert!(size_of::<StormUniform>() == 112);
    assert!(size_of::<StormEmitter>() == 32);
    assert!(size_of::<StormCell>() == 16);
};
