//! Explicit perspective sampling for the bounded centimetre Q12 tracer.
//!
//! [`Camera::pixel_dir`] supplies the represented `f32` direction. Each
//! component is widened exactly to `f64`, multiplied by the nominal range,
//! then rounded once to the nearest 1/4096 cm tick, with ties to even. The
//! split origin's fractions use the same rule; rounding to one centimetre
//! carries into the integer cell. There is no clipping or clamping of rays.
//!
//! [`PerspectiveSample::exact`] is reconstructed from the emitted packet.
//! That segment is the CPU/GPU parity authority. Origin and displacement
//! rounding each change a component by at most half a tick relative to the
//! represented source values, or one tick at the endpoint when combined.
//! These bounds do not preserve grazing hits.
//! Integer translations of the origin and window preserve the local packet;
//! independently recomputing floating camera directions on other platforms
//! is not a promise of identical ticks.

use crate::camera::Camera;
use crate::cm_gpu::{CmGpuError, CmRayQ12, Q12_TICKS_PER_CM};
use glam::{UVec2, Vec3};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::ExportWindow;

#[cfg(test)]
#[path = "cm_camera/tests.rs"]
mod tests;

/// Invalid camera configuration or a sample outside the Q12 ray contract.
#[derive(Debug, thiserror::Error)]
pub enum CameraRayError {
    /// Each window axis must contain one or two complete 512 cm roots.
    #[error("perspective Q12 windows require one or two roots per axis")]
    Window,
    /// Both image dimensions must be positive; there is no implicit resize.
    #[error("perspective image dimensions must be nonzero")]
    ImageSize,
    /// Yaw, pitch and roll must be finite; no orientation clamp is applied.
    #[error("perspective orientation angles must be finite")]
    Orientation,
    /// FOV and scale must be positive and finite, with a finite product.
    #[error("perspective field of view and scale must be positive and finite")]
    FieldOfView,
    /// Nominal range must be finite, positive and at most 1024 centimetres.
    #[error("perspective range must be finite and in (0, 1024] centimetres")]
    Range,
    /// The original split origin lies outside the window on this axis.
    #[error("perspective source origin is outside the window on axis {axis}")]
    OriginOutside {
        /// Coordinate axis, with X=0, Y=1 and Z=2.
        axis: usize,
    },
    /// Rounding a fraction into the next cell leaves the window.
    #[error("perspective origin rounding leaves the window on axis {axis}")]
    OriginCarry {
        /// Coordinate axis, with X=0, Y=1 and Z=2.
        axis: usize,
    },
    /// Pixel coordinates must lie within the configured image.
    #[error("perspective pixel is outside the image")]
    Pixel,
    /// The camera produced a nonfinite or zero direction.
    #[error("perspective camera produced an invalid direction")]
    Direction,
    /// A rounded displacement component exceeds the bounded wire contract.
    #[error("perspective displacement exceeds the Q12 limit on axis {axis}")]
    Displacement {
        /// Coordinate axis, with X=0, Y=1 and Z=2.
        axis: usize,
    },
    /// Every displacement component rounded to zero ticks.
    #[error("perspective segment collapses to zero length after rounding")]
    ZeroLength,
    /// The emitted segment's endpoint lies outside the closed window bounds.
    #[error("perspective rounded endpoint leaves the window on axis {axis}")]
    Endpoint {
        /// Coordinate axis, with X=0, Y=1 and Z=2.
        axis: usize,
    },
    /// The strict packet adapter rejected the emitted segment.
    #[error("perspective Q12 packet validation failed: {0}")]
    Packet(#[source] CmGpuError),
}

/// One unjittered pixel sample and its explicit quantization diagnostics.
#[derive(Clone, Debug)]
pub struct PerspectiveSample {
    /// Authoritative Q12 packet, ready for `SnapshotGpu::trace_q12`.
    pub input: CmRayQ12,
    /// The identical segment reconstructed from `input`, for CPU traversal.
    pub exact: ExactRay,
    /// The single `Camera::pixel_dir` result, before widening or rounding.
    pub source_direction: Vec3,
    /// Rounded minus source origin, per axis in centimetres. This includes
    /// any cell carry and is computed without a large world-float addition.
    pub origin_rounding_cm: [f64; 3],
    /// Rounded minus represented `f64(direction) * range_cm`, per axis in
    /// centimetres. Each magnitude is at most half a Q12 tick.
    pub displacement_rounding_cm: [f64; 3],
}

/// Immutable camera settings and a once-quantized common split origin.
///
/// The supplied [`RayOrigin`] is authoritative. `Camera.position` and
/// `Camera.near` are unused, including when they are nonfinite. Sampling
/// starts at this origin and covers the half-open parameter interval [0, 1).
/// There is no projection jitter or near-plane shift.
#[derive(Clone, Copy, Debug)]
pub struct PerspectiveQ12 {
    window: ExportWindow,
    camera: Camera,
    size: UVec2,
    range_cm: f64,
    cell: [i32; 3],
    fraction_q12: [u32; 3],
    origin_rounding_cm: [f64; 3],
}

impl PerspectiveQ12 {
    /// Validate the camera and quantize its split origin with ties to even.
    ///
    /// Positive finite FOV inputs retain [`Camera::view_fov_x`]'s existing
    /// clamp of their product to [0.1, 3.0] radians. Finite orientation angles
    /// are used as supplied. The range is nominal: `pixel_dir` is a normalized
    /// `f32` direction, and no additional normalization changes its values.
    /// Individual pixels may still fail endpoint containment when sampled.
    pub fn new(
        window: ExportWindow,
        origin: RayOrigin,
        camera: Camera,
        size: UVec2,
        range_cm: f64,
    ) -> Result<Self, CameraRayError> {
        if window.regions().into_iter().any(|n| !(1..=2).contains(&n)) {
            return Err(CameraRayError::Window);
        }
        if size.x == 0 || size.y == 0 {
            return Err(CameraRayError::ImageSize);
        }
        if [camera.yaw, camera.pitch, camera.roll]
            .into_iter()
            .any(|v| !v.is_finite())
        {
            return Err(CameraRayError::Orientation);
        }
        if !camera.fov_x.is_finite()
            || camera.fov_x <= 0.0
            || !camera.fov_scale.is_finite()
            || camera.fov_scale <= 0.0
            || !(camera.fov_x * camera.fov_scale).is_finite()
        {
            return Err(CameraRayError::FieldOfView);
        }
        if !range_cm.is_finite() || !(0.0..=1024.0).contains(&range_cm) || range_cm == 0.0 {
            return Err(CameraRayError::Range);
        }
        let anchor = window.anchor_cm();
        let extent = window.extent_cm();
        let source_cell = origin.cell().cm();
        let source_fraction = origin.fraction_cm();
        let scale = f64::from(Q12_TICKS_PER_CM);
        let mut cell = [0; 3];
        let mut fraction_q12 = [0; 3];
        let mut origin_rounding_cm = [0.0; 3];
        for axis in 0..3 {
            let local = source_cell[axis] - anchor[axis];
            if !(0..i64::from(extent[axis])).contains(&local) {
                return Err(CameraRayError::OriginOutside { axis });
            }
            // A valid RayOrigin fraction rounds into 0..=4096 ticks.
            let rounded = (source_fraction[axis] * scale).round_ties_even() as u32;
            let carried = local + i64::from(rounded / Q12_TICKS_PER_CM);
            if carried >= i64::from(extent[axis]) {
                return Err(CameraRayError::OriginCarry { axis });
            }
            cell[axis] = carried as i32;
            fraction_q12[axis] = rounded % Q12_TICKS_PER_CM;
            origin_rounding_cm[axis] = f64::from(rounded) / scale - source_fraction[axis];
        }
        Ok(Self {
            window,
            camera,
            size,
            range_cm,
            cell,
            fraction_q12,
            origin_rounding_cm,
        })
    }

    /// Sample one pixel centre and round its finite displacement once.
    ///
    /// The original `f32` direction is widened component by component. The
    /// emitted origin must be inside the window, and its endpoint may touch
    /// the boundary. Containment applies to the rounded segment; the source
    /// endpoint can differ by up to one tick per axis and be outside it.
    /// A zero probe allowance is retained for an explicit budget result.
    pub fn sample(&self, pixel: UVec2, work: u32) -> Result<PerspectiveSample, CameraRayError> {
        if pixel.x >= self.size.x || pixel.y >= self.size.y {
            return Err(CameraRayError::Pixel);
        }
        let source_direction = self.camera.pixel_dir(pixel, self.size);
        if !source_direction.is_finite() || source_direction == Vec3::ZERO {
            return Err(CameraRayError::Direction);
        }
        let source = source_direction
            .to_array()
            .map(|component| f64::from(component) * self.range_cm);
        let (displacement_q12, displacement_rounding_cm) = quantize_displacement(source)?;
        let extent = self.window.extent_cm();
        let scale = i64::from(Q12_TICKS_PER_CM);
        for axis in 0..3 {
            let endpoint = scale * i64::from(self.cell[axis])
                + i64::from(self.fraction_q12[axis])
                + i64::from(displacement_q12[axis]);
            if !(0..=scale * i64::from(extent[axis])).contains(&endpoint) {
                return Err(CameraRayError::Endpoint { axis });
            }
        }
        let input = CmRayQ12 {
            cell: self.cell,
            work,
            fraction_q12: self.fraction_q12,
            pad0: 0,
            displacement_q12,
            pad1: 0,
        };
        let exact = input
            .to_exact(self.window)
            .map_err(CameraRayError::Packet)?;
        Ok(PerspectiveSample {
            input,
            exact,
            source_direction,
            origin_rounding_cm: self.origin_rounding_cm,
            displacement_rounding_cm,
        })
    }
}

fn quantize_displacement(source: [f64; 3]) -> Result<([i32; 3], [f64; 3]), CameraRayError> {
    let scale = f64::from(Q12_TICKS_PER_CM);
    let limit = 1024.0 * scale;
    let mut ticks = [0; 3];
    let mut error = [0.0; 3];
    for axis in 0..3 {
        let rounded = (source[axis] * scale).round_ties_even();
        if !(-limit..=limit).contains(&rounded) {
            return Err(CameraRayError::Displacement { axis });
        }
        ticks[axis] = rounded as i32;
        error[axis] = f64::from(ticks[axis]) / scale - source[axis];
    }
    if ticks == [0; 3] {
        return Err(CameraRayError::ZeroLength);
    }
    Ok((ticks, error))
}
