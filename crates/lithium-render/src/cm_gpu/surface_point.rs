//! Integer CPU reference for the Q12 surface reconstruction pass.

use super::{CmHit, CmRayQ12, CmStatus, Q12_TICKS_PER_CM};
use bytemuck::{Pod, Zeroable};

/// Storage ABI twin of `CmSurfacePoint` in `cm_surface.wgsl` and `cm_material.wgsl` (32 bytes).
/// Interpret the local coordinates and material using the window and registry
/// of the matching trace. Keep the original [`CmHit`] for exact cell ownership.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
pub struct CmSurfacePoint {
    /// Rounded window-local ticks. Use [`Self::position`] to exclude non-hits.
    pub position_q12: [i32; 3],
    /// Trace status verbatim, or `u32::MAX` on a malformed hit pair.
    pub status: u32,
    /// All signed entry faces. Initial hits and non-hits have no faces.
    pub normal: [i32; 3],
    /// Trace material in the snapshot's registry, zero for non-hits.
    pub material: u32,
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<CmSurfacePoint>() == 32);
    assert!(offset_of!(CmSurfacePoint, position_q12) == 0);
    assert!(offset_of!(CmSurfacePoint, status) == 12);
    assert!(offset_of!(CmSurfacePoint, normal) == 16);
    assert!(offset_of!(CmSurfacePoint, material) == 28);
};

/// Surface semantics for a consumer deciding how to handle a trace result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmSurfaceKind {
    /// The first occupied interval begins at the origin, without an entry face.
    Initial,
    /// One axis supplies a signed entry face.
    Face,
    /// Two or three entry planes tied. The signs represent separate faces.
    MultiFace,
    /// The finite segment ended without a hit.
    Miss,
    /// The trace encountered unknown data.
    Pending,
    /// The probe allowance ran out before resolution.
    Budget,
    /// The trace rejected its snapshot.
    InvalidSnapshot,
    /// The trace rejected its input packet.
    InvalidRay,
    /// The result has an unknown status or reconstruction rejected a hit.
    Malformed,
}

impl CmSurfacePoint {
    fn unresolved(status: u32) -> Self {
        Self {
            status,
            ..Self::zeroed()
        }
    }

    /// Distinguish initial and tied hits without selecting a shading normal.
    pub fn kind(&self) -> CmSurfaceKind {
        match CmStatus::from_raw(self.status) {
            Some(CmStatus::Hit) => match self.normal.iter().filter(|&&n| n != 0).count() {
                0 => CmSurfaceKind::Initial,
                1 => CmSurfaceKind::Face,
                _ => CmSurfaceKind::MultiFace,
            },
            Some(CmStatus::Miss) => CmSurfaceKind::Miss,
            Some(CmStatus::Pending) => CmSurfaceKind::Pending,
            Some(CmStatus::Budget) => CmSurfaceKind::Budget,
            Some(CmStatus::InvalidSnapshot) => CmSurfaceKind::InvalidSnapshot,
            Some(CmStatus::InvalidRay) => CmSurfaceKind::InvalidRay,
            None => CmSurfaceKind::Malformed,
        }
    }

    /// Return local Q12 ticks for hits only. The zero vector is a valid point.
    pub fn position(&self) -> Option<[i32; 3]> {
        (self.status == CmStatus::Hit as u32).then_some(self.position_q12)
    }
}

/// Reconstruct a point from a matched Q12 packet and its trace result.
///
/// Each component rounds the signed displacement at `t_num / t_den` to the
/// nearest tick, with ties away from zero, before adding the integer origin.
/// Error is at most half a tick per component. Rounding may reach a boundary,
/// so use the trace's cell and signed faces for ownership.
///
/// Callers must pair records from the same trace. The checks here enforce
/// numeric bounds for the maximum two-root window. Only the tracer knows
/// the actual extent, resident geometry and provenance of the hit.
pub fn surface_point(ray: CmRayQ12, hit: CmHit) -> CmSurfacePoint {
    point_within(ray, hit, 1024)
}

// `extent_cm` is the format's maximum window extent per axis: 1,024 for V1
// or 12,288 for the native wide pass. Both bound every product below 2^52.
pub(super) fn point_within(ray: CmRayQ12, hit: CmHit, extent_cm: u32) -> CmSurfacePoint {
    let max_ticks = extent_cm * Q12_TICKS_PER_CM;
    if hit.kind() != Some(CmStatus::Hit) {
        return CmSurfacePoint::unresolved(hit.status);
    }
    let malformed = CmSurfacePoint::unresolved(u32::MAX);
    if hit.t_den == 0
        || hit.t_den > max_ticks
        || hit.t_num >= hit.t_den
        || !(1..=u32::from(u8::MAX)).contains(&hit.material)
        || hit.normal.iter().any(|n| !(-1..=1).contains(n))
        || (hit.normal == [0; 3]) != (hit.t_num == 0)
        || hit.pad != 0
        || ray.pad0 != 0
        || ray.pad1 != 0
        || ray.displacement_q12 == [0; 3]
    {
        return malformed;
    }

    let den = i64::from(hit.t_den);
    let mut position_q12 = [0; 3];
    for (axis, coordinate) in position_q12.iter_mut().enumerate() {
        let cell = ray.cell[axis];
        let fraction = ray.fraction_q12[axis];
        let delta = ray.displacement_q12[axis];
        if !(0..extent_cm as i32).contains(&cell)
            || fraction >= Q12_TICKS_PER_CM
            || delta.unsigned_abs() > max_ticks
        {
            return malformed;
        }
        let start = cell * Q12_TICKS_PER_CM as i32 + fraction as i32;
        if !(0..=max_ticks as i32).contains(&(start + delta)) {
            return malformed;
        }
        // Magnitude below 2^52. Signed division truncates toward zero.
        let product = i64::from(delta) * i64::from(hit.t_num);
        let offset = (product + product.signum() * (den / 2)) / den;
        *coordinate = start + offset as i32;
    }
    CmSurfacePoint {
        position_q12,
        status: hit.status,
        normal: hit.normal,
        material: hit.material,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_TICKS: u32 = 1024 * Q12_TICKS_PER_CM;

    // One tick before the region seam on X. The other two axes reach
    // half-tick offsets in opposite directions at the crossing.
    const RAY: CmRayQ12 = CmRayQ12 {
        cell: [511, 0, 0],
        work: 8192,
        fraction_q12: [4095, 10, 10],
        pad0: 0,
        displacement_q12: [2, 1, -5],
        pad1: 0,
    };
    const HIT: CmHit = CmHit {
        status: CmStatus::Hit as u32,
        material: 255,
        t_num: 1,
        t_den: 2,
        cell: [512, 0, 0],
        probes: 2,
        normal: [-1, 0, 0],
        pad: 0,
    };

    #[test]
    fn signed_half_ticks_round_away_from_the_origin_at_a_region_seam() {
        let point = surface_point(RAY, HIT);
        assert_eq!(point.kind(), CmSurfaceKind::Face);
        assert_eq!(point.position(), Some([2_097_152, 11, 7]));
        assert_eq!(point.normal, HIT.normal);
        assert_eq!(point.material, 255);

        // The excluded endpoint touches both Y and Z window boundaries.
        // Rounding the non-entry axes to them does not add entry faces.
        let ray = CmRayQ12 {
            cell: [511, 1023, 0],
            fraction_q12: [4095, 4095, 1],
            displacement_q12: [2, 1, -1],
            ..RAY
        };
        let hit = CmHit {
            cell: [512, 1023, 0],
            ..HIT
        };
        let point = surface_point(ray, hit);
        assert_eq!(point.position(), Some([2_097_152, 4_194_304, 0]));
        assert_eq!(point.kind(), CmSurfaceKind::Face);
    }

    #[test]
    fn initial_hit_at_zero_is_distinct_from_absence() {
        let ray = CmRayQ12 {
            cell: [0; 3],
            fraction_q12: [0; 3],
            displacement_q12: [1, 0, 0],
            ..RAY
        };
        let hit = CmHit {
            cell: [0; 3],
            t_num: 0,
            t_den: 1,
            normal: [0; 3],
            material: 1,
            ..HIT
        };
        let point = surface_point(ray, hit);
        assert_eq!(point.kind(), CmSurfaceKind::Initial);
        assert_eq!(point.position(), Some([0; 3]));
        assert_eq!(point.normal, [0; 3]);
        assert_eq!(point.material, 1);
    }

    #[test]
    fn tied_entry_faces_keep_every_sign_including_negative_travel() {
        for z in [0, 1] {
            let ray = CmRayQ12 {
                cell: [511, 512, 511],
                fraction_q12: [4095, 1, 4095],
                displacement_q12: [2, -2, 2 * z],
                ..RAY
            };
            let hit = CmHit {
                cell: [512, 511, 511 + z],
                normal: [-1, 1, -z],
                ..HIT
            };
            let point = surface_point(ray, hit);
            assert_eq!(point.kind(), CmSurfaceKind::MultiFace);
            assert_eq!(point.normal, hit.normal);
            assert_eq!(
                point.position(),
                Some([2_097_152, 2_097_152, 2_097_151 + z])
            );
        }
    }

    #[test]
    fn full_span_products_preserve_low_ticks_on_both_sides_of_half() {
        // The products exceed u32. At t = 1/4, the absolute Y and Z
        // offsets have fractional parts of 1/4 and 3/4 respectively.
        let ray = CmRayQ12 {
            cell: [0, 0, 1023],
            fraction_q12: [0, 0, 4095],
            displacement_q12: [4_194_304, 4_194_301, -4_194_303],
            ..RAY
        };
        let hit = CmHit {
            t_num: 1_048_576,
            t_den: MAX_TICKS,
            cell: [256, 255, 767],
            ..HIT
        };
        assert_eq!(
            surface_point(ray, hit).position(),
            Some([1_048_576, 1_048_575, 3_145_727])
        );
        let late = CmHit {
            t_num: 4_190_208,
            cell: [1023, 1022, 0],
            ..hit
        };
        assert_eq!(
            surface_point(ray, late).position(),
            Some([4_190_208, 4_190_205, 4096])
        );
    }

    #[test]
    fn odd_denominators_never_turn_near_ties_into_ties() {
        for (start, num, offset) in [(1, 2_097_151, 0), (0, 2_097_152, 1)] {
            let ray = CmRayQ12 {
                cell: [0; 3],
                fraction_q12: [start, 10, 10],
                displacement_q12: [4_194_303, 1, -1],
                ..RAY
            };
            let hit = CmHit {
                t_num: num,
                t_den: 4_194_303,
                ..HIT
            };
            assert_eq!(
                surface_point(ray, hit).position(),
                Some([2_097_152, 10 + offset, 10 - offset])
            );
        }
    }

    #[test]
    fn unresolved_and_unknown_status_words_survive_even_with_bad_input() {
        for (status, kind) in [
            (0, CmSurfaceKind::Miss),
            (2, CmSurfaceKind::Pending),
            (3, CmSurfaceKind::Budget),
            (4, CmSurfaceKind::InvalidSnapshot),
            (5, CmSurfaceKind::InvalidRay),
            (6, CmSurfaceKind::Malformed),
            (u32::MAX, CmSurfaceKind::Malformed),
        ] {
            let hit = CmHit {
                status,
                t_den: 0,
                ..HIT
            };
            let point = surface_point(CmRayQ12::zeroed(), hit);
            assert_eq!(point.kind(), kind);
            assert_eq!(point.position(), None);
            assert_eq!(
                point,
                CmSurfacePoint {
                    status,
                    ..CmSurfacePoint::zeroed()
                }
            );
        }
    }

    fn assert_malformed(ray: CmRayQ12, hit: CmHit) {
        let point = surface_point(ray, hit);
        assert_eq!(point.kind(), CmSurfaceKind::Malformed);
        assert_eq!(point.position(), None);
        assert_eq!(
            point,
            CmSurfacePoint {
                status: u32::MAX,
                ..CmSurfacePoint::zeroed()
            }
        );
    }

    #[test]
    fn invalid_hit_metadata_has_no_position_faces_or_material() {
        for hit in [
            CmHit { t_den: 0, ..HIT },
            CmHit {
                t_den: MAX_TICKS + 1,
                ..HIT
            },
            CmHit { t_num: 2, ..HIT },
            CmHit {
                t_num: u32::MAX,
                ..HIT
            },
            CmHit { t_num: 0, ..HIT },
            CmHit {
                normal: [0; 3],
                ..HIT
            },
            CmHit {
                normal: [0, 2, 0],
                ..HIT
            },
            CmHit {
                normal: [0, 0, i32::MIN],
                ..HIT
            },
            CmHit { material: 0, ..HIT },
            CmHit {
                material: 256,
                ..HIT
            },
            CmHit { pad: 1, ..HIT },
        ] {
            assert_malformed(RAY, hit);
        }
    }

    #[test]
    fn malformed_packets_are_rejected_before_unbounded_arithmetic() {
        for ray in [
            CmRayQ12 { pad0: 1, ..RAY },
            CmRayQ12 { pad1: 1, ..RAY },
            CmRayQ12 {
                cell: [-1, 0, 0],
                ..RAY
            },
            CmRayQ12 {
                cell: [0, 1024, 0],
                ..RAY
            },
            CmRayQ12 {
                cell: [0, 0, i32::MAX],
                ..RAY
            },
            CmRayQ12 {
                fraction_q12: [0, 4096, 10],
                ..RAY
            },
            CmRayQ12 {
                displacement_q12: [0; 3],
                ..RAY
            },
            CmRayQ12 {
                displacement_q12: [i32::MIN, 0, 0],
                ..RAY
            },
            CmRayQ12 {
                displacement_q12: [4_194_305, 0, 0],
                ..RAY
            },
            CmRayQ12 {
                displacement_q12: [0, -11, 0],
                ..RAY
            },
            CmRayQ12 {
                displacement_q12: [0, 0, 4_194_295],
                ..RAY
            },
        ] {
            assert_malformed(ray, HIT);
        }
    }
}
