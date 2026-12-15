//! Independent CPU pixel oracle for the bounded compute composite.

use super::{
    LightningEdgeBounds, LightningEnergy, LightningSegment, LightningStyle, LightningVisitCounts,
    PreparedLightning,
};
use crate::cm_gpu::{CmHit, CmRayQ12, CmStatus, CmSurfaceKind, CmSurfacePoint};
use glam::Vec3;

/// Composite one already-resolved material pixel and its exact paired ray/hit.
/// Unknown, exhausted and malformed data retain their input bytes. Zero exposure
/// is a byte-exact no-op. The caller must supply the same validated immutable
/// segment packets and style as the GPU owner. Surface flash is an unshadowed
/// inverse-square presentation proxy; plasma is clipped to the first exact hit.
pub fn lightning_pixel(
    rgba: [u8; 4],
    ray: CmRayQ12,
    hit: CmHit,
    point: CmSurfacePoint,
    segments: &[LightningSegment],
    energy: &[LightningEnergy],
    style: LightningStyle,
) -> [u8; 4] {
    pixel(rgba, ray, hit, point, segments, energy, style, None).0
}

/// Same R07 oracle, with conservative finite plasma culling and work counts.
/// The infinite-falloff surface sum and canonical floating-point accumulation
/// order remain unchanged. This is a reference for the accelerated GPU pass.
pub fn lightning_pixel_accelerated(
    rgba: [u8; 4],
    ray: CmRayQ12,
    hit: CmHit,
    point: CmSurfacePoint,
    prepared: &PreparedLightning,
    energy: &[LightningEnergy],
) -> ([u8; 4], LightningVisitCounts) {
    pixel(
        rgba,
        ray,
        hit,
        point,
        prepared.segments(),
        energy,
        prepared.style(),
        Some(prepared.edge_bounds()),
    )
}

// Both public oracle forms share the original packet inputs; the optional
// immutable bounds must not change the baseline accumulation implementation.
#[allow(clippy::too_many_arguments)]
fn pixel(
    rgba: [u8; 4],
    ray: CmRayQ12,
    hit: CmHit,
    point: CmSurfacePoint,
    segments: &[LightningSegment],
    energy: &[LightningEnergy],
    style: LightningStyle,
    bounds: Option<&[LightningEdgeBounds]>,
) -> ([u8; 4], LightningVisitCounts) {
    let mut visits = LightningVisitCounts::default();
    if !matches!(hit.kind(), Some(CmStatus::Miss | CmStatus::Hit))
        || matches!(point.kind(), CmSurfaceKind::Malformed)
        || point.status != hit.status
        || point != crate::cm_gpu::surface_point(ray, hit)
    {
        return (rgba, visits);
    }
    let origin = Vec3::from_array(std::array::from_fn(|i| {
        ray.cell[i] as f32 + ray.fraction_q12[i] as f32 / 4096.0
    }));
    let delta = Vec3::from_array(ray.displacement_q12.map(|d| d as f32 / 4096.0));
    let limit = if hit.kind() == Some(CmStatus::Hit) {
        if hit.t_den == 0 {
            return (rgba, visits);
        }
        hit.t_num as f32 / hit.t_den as f32
    } else {
        1.0
    };
    let surface = Vec3::from_array(point.position_q12.map(|d| d as f32 / 4096.0));
    let normal = Vec3::from_array(point.normal.map(|d| d as f32));
    let single_face = point.kind() == CmSurfaceKind::Face;
    let mut light = 0.0f32;
    let mut physical_edge = u32::MAX;
    let mut core = 0.0f32;
    let mut core_visible = true;
    for segment in segments {
        let Some(power) = energy.get(segment.edge as usize) else {
            return (rgba, visits);
        };
        if power.value <= 0.0 {
            continue;
        }
        if segment.edge != physical_edge {
            light += core;
            core = 0.0;
            physical_edge = segment.edge;
            if let Some(bounds) = bounds {
                let Some(bound) = bounds.get(segment.edge as usize) else {
                    return (rgba, visits);
                };
                visits.edge_bounds += 1;
                core_visible = bound.intersects(origin, delta, limit);
            }
        }
        let a = Vec3::from_slice(&segment.start_radius_cm[..3]);
        let b = Vec3::from_slice(&segment.end_fraction_cm[..3]);
        let radius = segment.start_radius_cm[3];
        if core_visible {
            visits.closest_segments += 1;
            let (s, distance_squared) = closest(origin, delta, a, b, limit);
            if s < limit && distance_squared <= 16.0 * radius * radius {
                // One physical edge is one luminous curve. Overlapping end caps
                // of its visual subdivisions must not multiply brightness.
                core = core.max(power.value * (-2.0 * distance_squared / (radius * radius)).exp());
            }
        }
        if single_face && style.surface_gain_cm2 > 0.0 {
            visits.surface_segments += 1;
            let to_light = (a + b) * 0.5 - surface;
            let d2 = to_light.length_squared().max(radius * radius);
            let lambert = normal.dot(to_light / d2.sqrt()).max(0.0);
            light +=
                power.value * segment.end_fraction_cm[3] * style.surface_gain_cm2 * lambert / d2;
        }
    }
    light += core;
    if light == 0.0 {
        return (rgba, visits);
    }
    let mut result = rgba;
    for channel in 0..3 {
        let display = f32::from(rgba[channel]) / 255.0;
        let linear = if display <= 0.04045 {
            display / 12.92
        } else {
            ((display + 0.055) / 1.055).powf(2.4)
        };
        let bright = 1.0 - (1.0 - linear) * (-light * style.tint[channel]).exp();
        let value = if bright <= 0.0031308 {
            bright * 12.92
        } else {
            1.055 * bright.powf(1.0 / 2.4) - 0.055
        };
        result[channel] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    if hit.kind() == Some(CmStatus::Miss) {
        result[3] = 255;
    }
    (result, visits)
}

fn closest(origin: Vec3, delta: Vec3, a: Vec3, b: Vec3, limit: f32) -> (f32, f32) {
    let v = b - a;
    let w = origin - a;
    let aa = delta.dot(delta);
    let bb = delta.dot(v);
    let cc = v.dot(v);
    let dd = delta.dot(w);
    let ee = v.dot(w);
    if aa <= 0.0 {
        return (limit, f32::INFINITY);
    }
    let denominator = aa * cc - bb * bb;
    let mut s = if denominator > 1e-6 * aa * cc {
        ((bb * ee - cc * dd) / denominator).clamp(0.0, limit)
    } else {
        0.0
    };
    let mut t = if cc > 1e-12 { (bb * s + ee) / cc } else { 0.0 };
    if t < 0.0 {
        t = 0.0;
        s = (-dd / aa).clamp(0.0, limit);
    }
    if t > 1.0 {
        t = 1.0;
        s = ((bb - dd) / aa).clamp(0.0, limit);
    }
    if cc <= 1e-12 {
        s = (-dd / aa).clamp(0.0, limit);
    }
    (s, (origin + s * delta - (a + t * v)).length_squared())
}
