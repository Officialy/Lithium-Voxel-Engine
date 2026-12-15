use super::*;
use crate::arbor::Attachment;

fn spray(centre: Vec3, length: f32) -> Foliage {
    Foliage {
        id: 1,
        attachment: Attachment {
            branch_id: 0,
            segment: 0,
            t: 0.0,
        },
        kind: FoliageKind::RedwoodSpray,
        centre,
        axis: Vec3::X,
        side: Vec3::Z,
        length_m: length,
        width_m: length.min(0.04),
        leaf_length_m: 0.02,
        leaf_width_m: 0.002,
        shade: 0,
    }
}

#[test]
fn mask_keeps_only_feathers_with_rib_anchors_and_clipped_tips() {
    let leaf = spray(Vec3::ZERO, 0.20);
    assert_eq!(mask(&leaf, -0.099, 0.02), 0);
    assert_eq!(mask(&leaf, 0.0, 0.0), 4);
    let centre = -0.01 + FEATHER_SLOPE * 0.018;
    assert_eq!(mask(&leaf, centre, -0.018), 4);
    assert_eq!(mask(&leaf, centre + 0.009, -0.018), 0);

    // The last negative-side row is anchored at +9.8 cm and therefore has
    // only 5.7 mm of width before its axis reaches the +10 cm envelope tip.
    assert_eq!(mask(&leaf, 0.099, -0.012), 0);
}

#[test]
fn projected_row_candidates_match_all_valid_feather_axes() {
    fn reference(leaf: &Foliage, axis: Vec3, side: Vec3, cell: Cell) -> bool {
        let half_length = (0.5 * leaf.length_m).max(HALF_CELL_M);
        let half_width = (0.5 * leaf.width_m).max(HALF_CELL_M);
        let reach = leaf.leaf_length_m.min(half_width).max(HALF_CELL_M);
        let spacing = (leaf.leaf_width_m * 3.0).max(0.018);
        if segment_touches(
            cell,
            leaf.centre - axis * half_length,
            leaf.centre + axis * half_length,
        ) {
            return true;
        }
        // Deliberately scan every row instead of using the projected query
        // interval. This is the unpruned reference for candidate admission.
        let rows = (2.0 * half_length / spacing).ceil() as i32;
        for (sign, phase) in [(-1.0, 0.0), (1.0, 0.5)] {
            for row in 0..=rows {
                let anchor = (row as f32 + phase) * spacing - half_length;
                if !(-half_length..=half_length).contains(&anchor) {
                    continue;
                }
                let across = reach.min((half_length - anchor) / FEATHER_SLOPE);
                let a = leaf.centre + axis * anchor;
                let b =
                    leaf.centre + axis * (anchor + FEATHER_SLOPE * across) + side * (sign * across);
                if segment_touches(cell, a, b) {
                    return true;
                }
            }
        }
        false
    }
    let mut state = 93_u64;
    for centre in [Vec3::ZERO, Vec3::splat(999.0), Vec3::splat(-999.0)] {
        for direction in [
            Vec3::X,
            Vec3::new(1.0, -2.0, 3.0),
            Vec3::new(-3.0, 2.0, 1.0),
        ] {
            let axis = direction.normalize();
            let side = axis.cross(Vec3::Y).normalize();
            for length in [0.003, 0.20, 2.0] {
                let leaf = spray(centre, length);
                for _ in 0..250 {
                    let offsets: [f32; 3] = std::array::from_fn(|_| {
                        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                        ((state >> 32) % 10_001) as f32 / 10_000.0 - 0.5
                    });
                    let point = centre
                        + axis * (offsets[0] * length * 1.1)
                        + side * (offsets[1] * 0.06)
                        + axis.cross(side) * (offsets[2] * 0.04);
                    let cell = Cell::new(
                        point
                            .to_array()
                            .map(|v| (f64::from(v) * 100.0).floor() as i64),
                    );
                    assert_eq!(
                        spray_axes_touch(&leaf, axis, side, cell),
                        reference(&leaf, axis, side, cell),
                        "centre {centre:?}, direction {direction:?}, length {length}"
                    );
                }
            }
        }
    }
}

#[test]
fn an_axis_aligned_spray_keeps_air_between_selected_feathers() {
    let leaf = spray(Vec3::new(0.0, 0.005, 0.0), 0.20);
    let mut foliage = 0;
    let mut air = 0;
    // These cells lie inside the envelope's feather bands, excluding the rib
    // and the exterior air that would remain even for a dense canopy slab.
    for x in -9..9 {
        for z in [-2, 1] {
            match sample(&leaf, Vec3::X, Vec3::Z, -Vec3::Y, Cell::new([x, 0, z])) {
                0 => air += 1,
                4 => foliage += 1,
                _ => panic!("spray produced another semantic class"),
            }
            assert_eq!(
                sample(&leaf, Vec3::X, Vec3::Z, -Vec3::Y, Cell::new([x, 2, z])),
                0
            );
        }
    }
    assert!(foliage > 0);
    assert!(air > 0);
}
