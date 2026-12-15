//! Opt-in bounded flash transport. This is an authored single-scattering tier,
//! not a physical multiple-scattering cloud solver or a hardware-RT backend.

mod config;
mod gpu;
#[cfg(test)]
mod gpu_tests;
mod reference;
#[cfg(test)]
mod tests;

pub use config::{
    PreparedStormTransport, StormAdmission, StormCloud, StormEmitter, StormTransportConfig,
};
pub(super) use gpu::StormTransport;
pub use reference::{StormReference, StormStatus, shadow_ray_q12};

/// Source composed with the production immutable snapshot decoder and exact
/// Q12 traversal. It is also validated by the baseline-capability ABI tests.
pub fn shader_source() -> String {
    let mut source = crate::cm_gpu::shader_source_q12();
    source.push_str(include_str!("../../shaders/cm_storm.wgsl"));
    source
}
