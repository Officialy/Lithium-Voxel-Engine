//! Bounded, normalized-f32 electrostatic compute prototype.
//!
//! This is an explicit preparation/validation job, not the authority for leader
//! growth. It consumes the same prescribed-source problem as the binary64 CPU
//! reference, including its single floating equipotential conductor. Blocking
//! readback independently checks the original SI equations on the CPU.

mod prepared;
mod solve;
#[cfg(test)]
mod tests;

use bytemuck::{Pod, Zeroable};
use lithium_atmosphere::lightning::field::FieldError;

pub use prepared::PreparedField;

/// Hard prototype ceiling, independent of caller admission.
pub const MAX_GPU_FIELD_CELLS: usize = 32 * 32 * 32;
/// Hard complete-sweep ceiling for a single blocking preparation job.
pub const MAX_GPU_FIELD_SWEEPS: usize = 4096;

/// CPU and GPU admission limits checked before device allocation.
#[derive(Clone, Copy, Debug)]
pub struct FieldGpuLimits {
    /// Maximum number of nodes, including fixed outer faces.
    pub cells: usize,
    /// Maximum complete Jacobi sweeps in one job.
    pub sweeps: usize,
    /// Maximum retained GPU buffers, including readback storage.
    pub gpu_bytes: usize,
}

impl Default for FieldGpuLimits {
    fn default() -> Self {
        Self {
            cells: MAX_GPU_FIELD_CELLS,
            sweeps: MAX_GPU_FIELD_SWEEPS,
            gpu_bytes: 4 << 20,
        }
    }
}

/// Explicit refusal; an iteration limit is represented by `converged: false`.
#[derive(Debug, thiserror::Error)]
pub enum FieldGpuError {
    /// The CPU problem could not be read.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// Invalid, unrepresentable or over-budget input.
    #[error("GPU field admission failed: {0}")]
    Admission(&'static str),
    /// Resource, shader or pipeline validation failed, or the driver could not
    /// compile the admitted compute pipelines.
    #[error(transparent)]
    Shader(#[from] crate::ShaderError),
    /// A driver readback failed.
    #[error("GPU field readback failed: {0}")]
    Readback(String),
    /// A device value or independent SI verification calculation was non-finite.
    #[error("GPU field value or verification arithmetic was non-finite")]
    NonFinite,
}

/// Verification against the original binary64 SI problem, after GPU readback.
#[derive(Clone, Copy, Debug)]
pub struct FieldGpuReport {
    /// Complete submitted sweeps (there is no hidden early-exit estimate).
    pub sweeps: usize,
    /// Maximum free-node, fixed-boundary or floating-constraint residual in volts.
    pub residual_v: f64,
    /// Whether the original equations satisfy the caller's voltage tolerance.
    pub converged: bool,
    /// Maximum fixed-boundary conversion error, in volts.
    pub boundary_error_v: f64,
    /// Maximum initial/source/fixed/floating-target f32 conversion error in voltage units.
    pub input_quantization_v: f64,
    /// Measured surface-flux charge, when a floating conductor exists.
    pub floating_charge_c: Option<f64>,
    /// Absolute difference from its prescribed total charge, in coulombs.
    pub floating_charge_error_c: Option<f64>,
}

/// Blocking preparation output. Values use x-fastest CPU-grid order.
#[derive(Debug)]
pub struct FieldGpuReadback {
    /// Reconstructed SI potentials in volts; f32 results promoted to binary64.
    pub potentials_v: Vec<f64>,
    /// Independent original-equation check.
    pub report: FieldGpuReport,
}

// Twin: storm_field.wgsl FieldNode; 16 bytes, scalar fields only.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FieldNode {
    kind: u32,
    fixed: f32,
    source: f32,
    padding: u32,
}
const _: () = assert!(size_of::<FieldNode>() == 16);

// Twin: storm_field.wgsl FieldParams; 48 bytes, three four-wide vectors.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FieldParams {
    dimensions_count: [u32; 4],
    faces_padding: [u32; 4],
    target_padding: [f32; 4],
}
const _: () = assert!(size_of::<FieldParams>() == 48);

/// Retained ping-pong buffers and pipelines for one immutable admitted problem.
///
/// `solve_blocking` resets to the admitted initial state on every invocation.
/// It must run outside the frame loop and audio callback; the readback waits.
pub struct GpuField {
    problem: PreparedField,
    values: [wgpu::Buffer; 2],
    readback: wgpu::Buffer,
    bindings: [wgpu::BindGroup; 2],
    relax: wgpu::ComputePipeline,
    floating: wgpu::ComputePipeline,
    scatter: wgpu::ComputePipeline,
}
