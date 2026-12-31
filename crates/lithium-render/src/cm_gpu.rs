//! Isolated centimetre snapshot upload and exact bounded compute queries.
//!
//! This prototype is separate from the active legacy renderer. Its integer
//! V1 tracers accept either quarter-centimetre origins/integer displacements
//! or 1/4096 cm ticks in a window of at most two 512 cm regions per axis.
//! [`WideSnapshotGpu`] isolates native-Int64 Q12 checks up to 24 regions
//! per axis. V1 batches and image passes cannot bind that upload.
//! Checked adapters never silently round arbitrary rays. CPU metadata stays attached to
//! each owned upload; registry plus revision is not a global cache identity.

mod batch;
mod diagnostic;
mod dispatch;
mod layout;
mod material;
mod q12;
mod snapshot;
mod surface;
mod surface_point;
mod wide;
mod wide_batch;
mod wide_surface;

#[cfg(test)]
mod batch_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod q12_tests;
#[cfg(test)]
mod tests;

pub use batch::{Q12Batch, Q12TraceReceipt};
pub use diagnostic::{
    CmDiagnostic, DIAGNOSTIC_COLOR_FORMAT, DIAGNOSTIC_FACE_MASK, DIAGNOSTIC_FACE_SHIFT,
    DIAGNOSTIC_INITIAL, DIAGNOSTIC_MALFORMED, DIAGNOSTIC_MULTI, DIAGNOSTIC_STATUS_FORMAT,
    DIAGNOSTIC_STATUS_MASK, DIAGNOSTIC_UNKNOWN_STATUS, DiagnosticError, DiagnosticPalette,
    DiagnosticPixel, diagnostic_pixel, diagnostic_shader_source,
};
pub use dispatch::{Q12Traversal, SnapshotGpu};
pub use layout::{CmHit, CmRay, CmStatus};
pub use material::{
    CmImageBatch, CmIndexedOutput, CmMaterialOutput, CmMaterialPass, CmMaterialTable,
    MATERIAL_ID_SHIFT, WideCameraUpload, WideMaterialPass, material_pixel, material_shader_source,
    wide_material_pixel,
};
pub use q12::{CmRayQ12, Q12_TICKS_PER_CM};
pub use snapshot::PackedSnapshot;
pub use surface::{CmSurfacePass, surface_shader_source};
pub use surface_point::{CmSurfaceKind, CmSurfacePoint, surface_point};
pub use wide::{WideRayQ12, WideSnapshotGpu};
pub use wide_batch::{WideQ12Batch, WideTraceReceipt};
pub use wide_surface::{WideSurfacePass, wide_surface_point};

/// Snapshot buffer marker shared by V1 and V2; twin of `CM_GPU_MAGIC`
/// in `cm_snapshot.wgsl`.
pub const SNAPSHOT_MAGIC: u32 = 0x434d_3634;
/// Independent V1 GPU wire version, not the compressed-leaf codec version.
/// Twin of `CM_GPU_VERSION` in `cm_window_v1.wgsl`.
pub const SNAPSHOT_VERSION: u32 = 1;
/// Number of u32 header words before the x-fast root table.
pub const HEADER_WORDS: usize = 16;

/// Failures during admission, recording, or explicit query readback.
#[derive(Debug, thiserror::Error)]
pub enum CmGpuError {
    /// The bounded integer tracer needs one or two complete roots per axis.
    #[error("centimetre GPU windows require one or two roots per axis")]
    Window,
    /// The wide Q12 tracer bounds every axis to 24 whole regions.
    #[error("wide Q12 windows require one through 24 roots per axis")]
    WideWindow,
    /// Wide Q12 requires native products on the actual device.
    #[error("wide Q12 requires SHADER_INT64 enabled on the device")]
    Int64Required,
    /// The wide ray must be exactly representable and contained.
    #[error("wide Q12 requires a nonzero, contained segment on the 1/4096 cm lattice")]
    WideRay,
    /// The caller's word allowance would be exceeded.
    #[error("centimetre snapshot word budget exhausted")]
    WordBudget,
    /// An index, byte size or count does not fit its wire representation.
    #[error("centimetre GPU index or size overflow")]
    Overflow,
    /// A fallible host-vector reservation failed.
    #[error("centimetre GPU host allocation failed")]
    Allocation,
    /// The exact CPU ray is outside this deliberately restricted GPU input.
    #[error(
        "ray requires a quarter-cell origin and a contained, nonzero integer displacement of at most 1024 cm per axis"
    )]
    Ray,
    /// The exact CPU ray is not a contained nonzero Q12 segment.
    #[error(
        "ray requires exact 1/4096 cm ticks and a contained, nonzero displacement of at most 1024 cm per axis"
    )]
    RayQ12,
    /// Active queries must be nonzero and fit the explicitly reserved capacity.
    #[error(
        "centimetre GPU active count must be nonzero, fit capacity, and match supplied packets"
    )]
    BatchCount,
    /// A new buffer, larger active range, or changed window needs fresh packets.
    #[error("centimetre GPU batch has no uploaded packets for its active range and window")]
    BatchUninitialized,
    /// The compact camera upload must target the current ray buffer and active range.
    #[error("rebind the camera upload to the current wide image")]
    CameraBinding,
    /// The attempted camera operation requires a different input layout.
    #[error("camera input layout does not match the wide image")]
    CameraFormat,
    /// Query storage or its active range changed since the point pass was bound.
    #[error("rebind the centimetre surface pass to the current Q12 batch and active count")]
    SurfaceBinding,
    /// The immutable table belongs to a different material namespace.
    #[error("centimetre material table registry {table:?} differs from snapshot {snapshot:?}")]
    MaterialRegistry {
        /// Full registry key of the incoming table.
        table: lithium_core::cm_store::RegistryKey,
        /// Full registry key of the source upload.
        snapshot: lithium_core::cm_store::RegistryKey,
    },
    /// The current source needs both a material table and a recorded trace.
    #[error("prepare a material table and trace the current centimetre image before resolving")]
    MaterialUninitialized,
    /// The shared color and status texture contract rejected this image.
    #[error(transparent)]
    Image(#[from] DiagnosticError),
    /// A storage buffer or dispatch would exceed an actual device limit.
    #[error("centimetre GPU batch exceeds device limits: {0}")]
    DeviceLimit(&'static str),
    /// WGSL/pipeline validation or driver compilation failed.
    #[error(transparent)]
    Shader(#[from] crate::ShaderError),
    /// Polling or mapping query results failed.
    #[error("centimetre GPU readback failed: {0}")]
    Readback(String),
}

/// The exact source used for both headless validation and GPU pipelines.
/// Scale literals come from the core authority, without legacy includes.
pub fn shader_source() -> String {
    let mut source = lithium_core::cm_scale::wgsl_constants();
    source.push_str(V1_WINDOW);
    source.push_str(include_str!("../shaders/cm_snapshot.wgsl"));
    source.push_str(include_str!("../shaders/cm_trace.wgsl"));
    source
}

const V1_WINDOW: &str = include_str!("../shaders/cm_window_v1.wgsl");
const NATIVE_PRODUCT: &str = include_str!("../shaders/cm_q12_compare_int64.wgsl");
const FULL_RAYS: &str = include_str!("../shaders/cm_rays_full.wgsl");

/// Baseline Q12 query module for devices without optional shader features.
/// The native variant shares the V1 decoder, traversal and `CmHit` ABI.
pub fn shader_source_q12() -> String {
    shader_source_q12_for(wgpu::Features::empty())
}

// Choose before module validation so the baseline shader has no 64-bit types.
fn shader_source_q12_for(features: wgpu::Features) -> String {
    let comparison = if features.contains(wgpu::Features::SHADER_INT64) {
        NATIVE_PRODUCT
    } else {
        include_str!("../shaders/cm_q12_compare_fallback.wgsl")
    };
    q12_module(V1_WINDOW, comparison, FULL_RAYS)
}

fn q12_module(window: &str, comparison: &str, rays: &str) -> String {
    let mut source = lithium_core::cm_scale::wgsl_constants();
    source.push_str(window);
    source.push_str(include_str!("../shaders/cm_snapshot.wgsl"));
    source.push_str(comparison);
    source.push_str("@group(0) @binding(1) ");
    source.push_str(rays);
    source.push_str(include_str!("../shaders/cm_trace_q12.wgsl"));
    source
}
