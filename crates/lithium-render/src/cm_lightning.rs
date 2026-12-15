//! Bounded lightning presentation over one exact centimetre material image.
//!
//! Physical graph coordinates and pulse times remain the atmosphere authority.
//! This consumer prepares stable visual polylines, integrates finite frame
//! exposure off the render path, and records a separate compute composite.
//! The optional [`storm`] tier adds bounded flash-driven cloud scattering and
//! exact voxel visibility without changing traversal authority or world state.

mod acceleration;
mod gpu;
mod prepared;
mod reference;
pub mod storm;

#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod tests;

pub use acceleration::{LightningEdgeBounds, LightningVisitCounts};
pub use gpu::CmLightningPass;
pub use prepared::{
    LightningEnergy, LightningLimits, LightningSegment, LightningStyle, PreparedLightning,
};
pub use reference::{lightning_pixel, lightning_pixel_accelerated};

/// A rejected preparation, image association or GPU admission.
#[derive(Debug, thiserror::Error)]
pub enum LightningError {
    /// Invalid finite geometry, style, pulse identity or time interval.
    #[error("invalid lightning geometry, style, pulse or exposure interval")]
    Invalid,
    /// Declared segment, physical-edge, pulse or byte allowance was exceeded.
    #[error("lightning preparation exceeds its explicit count or byte budget")]
    Budget,
    /// A fallible reservation failed.
    #[error("unable to allocate admitted lightning buffers")]
    Allocation,
    /// An exposure slice is not exactly one entry per prepared physical edge.
    #[error("lightning exposure count differs from its prepared physical edges")]
    ExposureCount,
    /// The source window or prepared event differs from the retained binding.
    #[error("lightning source does not belong to the retained image window")]
    Binding,
    /// The image has not yet traced its camera packets.
    #[error("trace the centimetre image before reusing it for lightning")]
    Uninitialized,
    /// A GPU resource would exceed an advertised device limit.
    #[error("lightning GPU resource exceeds a device limit")]
    DeviceLimit,
    /// Source graph validation failed.
    #[error(transparent)]
    Graph(#[from] lithium_atmosphere::lightning::graph::GraphError),
    /// Source pulse validation or quadrature failed.
    #[error(transparent)]
    Pulse(#[from] lithium_atmosphere::lightning::pulse::PulseError),
    /// Bounded presentation refinement failed.
    #[error(transparent)]
    Refinement(#[from] lithium_atmosphere::lightning::refinement::RefinementError),
    /// Centimetre image admission or recording failed.
    #[error(transparent)]
    Image(#[from] crate::cm_gpu::CmGpuError),
    /// Shader creation or driver compilation failed.
    #[error(transparent)]
    Shader(#[from] crate::ShaderError),
}

/// Exact standalone source compiled by the composite and checked by Naga.
pub fn shader_source() -> &'static str {
    include_str!("../shaders/cm_lightning.wgsl")
}
