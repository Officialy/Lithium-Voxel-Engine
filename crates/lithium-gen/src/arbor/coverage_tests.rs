use super::*;

#[test]
fn constant_radius_sweep_matches_axis_aligned_capsule_box_distance() {
    let a = Vec3::new(0.0, 0.0, 0.0);
    let b = Vec3::new(0.0, 0.125, 0.0);
    let radius = 0.03125_f32;
    let radius64 = f64::from(radius);
    for z in -6..6 {
        for y in -6..20 {
            for x in -6..6 {
                let cell = Cell::new([x, y, z]);
                let distance = DVec3::new(
                    cell.lo.x.max(-cell.hi.x).max(0.0),
                    (-cell.hi.y).max(cell.lo.y - 0.125).max(0.0),
                    cell.lo.z.max(-cell.hi.z).max(0.0),
                );
                let expected = distance.length_squared() <= radius64 * radius64;
                assert_eq!(
                    swept_ball_touches(cell, a, b, radius, radius),
                    expected,
                    "{x}, {y}, {z}"
                );
                assert_eq!(
                    swept_ball_touches(cell, b, a, radius, radius),
                    expected,
                    "reversed {x}, {y}, {z}"
                );
            }
        }
    }
}

#[test]
fn closed_sphere_touches_are_included_without_a_minimum_radius() {
    // Dyadic coordinates and radius place the x tangent exactly on x=0.
    let centre = Vec3::splat(0.125);
    let radius = 0.125;
    assert!(swept_ball_touches(
        Cell::new([-1, 12, 12]),
        centre,
        centre,
        radius,
        radius,
    ));
    assert!(!swept_ball_touches(
        Cell::new([-2, 12, 12]),
        centre,
        centre,
        radius,
        radius,
    ));
    let tiny = Vec3::splat(0.005);
    assert!(swept_ball_touches(
        Cell::new([0, 0, 0]),
        tiny,
        tiny,
        0.0001,
        0.0001,
    ));
    assert!(!swept_ball_touches(
        Cell::new([1, 0, 0]),
        tiny,
        tiny,
        0.0001,
        0.0001,
    ));
}

#[test]
fn segment_clip_matches_zero_radius_sweeps_including_closed_ties() {
    for (a, b) in [
        (Vec3::ZERO, Vec3::splat(0.125)),
        (Vec3::new(-0.125, 0.0, 0.0), Vec3::new(0.125, 0.0, 0.0)),
        (
            Vec3::new(-0.0625, 0.0625, 0.125),
            Vec3::new(0.0625, -0.0625, -0.125),
        ),
        (Vec3::splat(0.125), Vec3::splat(0.125)),
    ] {
        for z in -14..14 {
            for y in -8..14 {
                for x in -14..14 {
                    let cell = Cell::new([x, y, z]);
                    assert_eq!(
                        segment_touches(cell, a, b),
                        swept_ball_touches(cell, a, b, 0.0, 0.0),
                        "{a:?}->{b:?}, cell {x}, {y}, {z}"
                    );
                }
            }
        }
    }
}

#[test]
fn variable_sweeps_match_independent_convex_distance_search() {
    // Distance from a moving point to a convex box is convex. Subtracting the
    // linear radius preserves convexity, so ternary refinement provides an
    // independent reference without the production quadratic partition.
    fn separation(cell: Cell, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f64 {
        let evaluate = |t: f64| {
            let point = a.as_dvec3().lerp(b.as_dvec3(), t);
            let closest = point.clamp(cell.lo, cell.hi);
            point.distance(closest) - (f64::from(ra) + t * (f64::from(rb) - f64::from(ra)))
        };
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..90 {
            let left = (2.0 * lo + hi) / 3.0;
            let right = (lo + 2.0 * hi) / 3.0;
            if evaluate(left) <= evaluate(right) {
                hi = right;
            } else {
                lo = left;
            }
        }
        evaluate((lo + hi) * 0.5)
            .min(evaluate(0.0))
            .min(evaluate(1.0))
    }
    let shapes = [
        (
            Vec3::new(-0.15, 0.05, 0.11),
            Vec3::new(0.20, -0.07, -0.09),
            0.03,
            0.001,
        ),
        (
            Vec3::new(0.02, -0.10, 0.15),
            Vec3::new(0.02, 0.20, -0.15),
            0.0001,
            0.08,
        ),
        (Vec3::ZERO, Vec3::new(0.005, 0.005, 0.005), 0.01, 0.10),
        (
            Vec3::new(0.12, -0.06, 0.03),
            Vec3::new(-0.10, -0.06, -0.12),
            0.09,
            0.09,
        ),
    ];
    let mut state = 57_u64;
    let mut checked = 0;
    for (a, b, ra, rb) in shapes {
        for _ in 0..800 {
            let coordinate = std::array::from_fn(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                ((state >> 32) % 61) as i64 - 30
            });
            let cell = Cell::new(coordinate);
            let gap = separation(cell, a, b, ra, rb);
            if gap.abs() < 1e-8 {
                continue;
            }
            let expected = gap < 0.0;
            assert_eq!(
                swept_ball_touches(cell, a, b, ra, rb),
                expected,
                "{coordinate:?}, separation {gap}, {a:?}->{b:?}"
            );
            assert_eq!(swept_ball_touches(cell, b, a, rb, ra), expected);
            checked += 1;
        }
    }
    assert!(checked > 3_000);
}

#[test]
fn splitting_a_sweep_preserves_coverage() {
    // Dyadic endpoints and midpoint preserve exactly the same linear sweep.
    let a = Vec3::new(-0.125, 0.0625, -0.0625);
    let b = Vec3::new(0.125, -0.0625, 0.0625);
    let midpoint = (a + b) * 0.5;
    let (ra, rb) = (0.03125, 0.015625);
    let rm = (ra + rb) * 0.5;
    for z in -10..10 {
        for y in -10..10 {
            for x in -16..16 {
                let cell = Cell::new([x, y, z]);
                let whole = swept_ball_touches(cell, a, b, ra, rb);
                let pieces = swept_ball_touches(cell, a, midpoint, ra, rm)
                    || swept_ball_touches(cell, midpoint, b, rm, rb);
                assert_eq!(whole, pieces, "{x}, {y}, {z}");
            }
        }
    }
}

#[test]
fn long_diagonal_retains_its_tiny_cross_section_at_both_coordinate_limits() {
    let a = Vec3::new(-1_000.0, -1_000.0, -1_000.0);
    let b = Vec3::new(1_000.0, 1_000.0, 1_000.0);
    for q in [-100_001, -100_000, -1, 0, 99_999, 100_000] {
        for offset in [[0, 0, 0], [0, -1, 0], [0, 0, -1], [-1, 0, 0]] {
            let cell = Cell::new(std::array::from_fn(|i| q + offset[i]));
            let expected = q > -100_001 || offset == [0; 3];
            assert_eq!(
                swept_ball_touches(cell, a, b, 0.0001, 0.0001),
                expected,
                "{q}, {offset:?}"
            );
        }
    }
    assert!(!swept_ball_touches(
        Cell::new([99_999, 99_997, 99_999]),
        a,
        b,
        0.0001,
        0.0001,
    ));
}
