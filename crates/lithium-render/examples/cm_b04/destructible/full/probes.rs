//! Window-local B06 witnesses, identical at both anchors and every revision.

use super::{CUT_MAX, CUT_MIN, DRILL, MAX, MIN};
use crate::{Segment, cm_walk::Q};

fn ray(from: [i64; 3], to: [i64; 3]) -> Segment {
    Segment {
        start: from.map(|v| v * Q + Q / 2),
        delta: std::array::from_fn(|i| ((to[i] - from[i]) * Q) as i32),
    }
}

/// Trace both ways through the drill, partition and adjacent intact cells.
/// Street grids cover both facades. Inside each wing the view crosses the
/// partition towards the opposite wing, including its floor and ceiling.
pub(in crate::destructible) fn segments() -> Vec<Segment> {
    let mut out = Vec::new();
    let mut pair = |a, b| out.extend([ray(a, b), ray(b, a)]);
    let [x, y, _] = DRILL;
    for (u, v) in [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
        pair([u, v, 3], [u, v, 160]);
    }
    // Cross the entire height from below and above, at each side of the
    // cut and at both cells straddling the x and z region seams.
    for x in [1015, 1016, 1023, 1024, 1031, 1032] {
        for z in [8, 23, 24, 511, 512, 991, 992, 1007] {
            pair([x, 96, z], [x, 928, z]);
        }
    }
    // Offset the regular rows to avoid duplicating the opening-edge rays.
    for y in (MIN[1] + 1..MAX[1]).step_by(32) {
        for x in (MIN[0]..MAX[0]).step_by(32) {
            pair([x, y, 3], [x, y, 1016]);
        }
    }
    // The two central ground-floor openings are doors only at the front.
    for left in [152, 456, 760] {
        for edge in [left - 1, left, left + 143, left + 144] {
            for x in [edge, 2047 - edge] {
                for y in [127, 128, 223, 224, 367, 368, 607, 608, 751, 752] {
                    pair([x, y, 3], [x, y, 1016]);
                }
            }
        }
    }
    for (eye, target) in [(540, 1508), (1508, 540)] {
        for floor in [128, 520] {
            for y in (floor - 32..=floor + 416).step_by(28) {
                for z in (24..992).step_by(32) {
                    out.push(ray([eye, floor + 156, 520], [target, y, z]));
                }
            }
        }
    }
    out
}

/// Include intact borders, exact slab and wall boundaries, and both
/// sides of the seam in addition to the regular cross-section grid.
fn axis(min: i64, max: i64, stride: usize, boundaries: &[i64]) -> Vec<i64> {
    let mut values: Vec<_> = (min - 1..=max).step_by(stride).collect();
    for &edge in boundaries {
        values.extend([edge - 1, edge]);
    }
    values.sort_unstable();
    values.dedup();
    values
}

/// Check every root, every drilled cell and its one-cell border, and
/// every x column through the cut on a strided y-z grid.
pub(in crate::destructible) fn samples() -> Vec<[i64; 3]> {
    let mut out = Vec::new();
    for z in [256, 768] {
        for y in [112, 896] {
            for x in [32, 544, 1056, 1568] {
                out.push([x, y, z]);
            }
        }
    }
    let [x, y, z] = DRILL;
    for w in z - 1..=z + 16 {
        for v in y - 1..=y + 1 {
            for u in x - 1..=x + 1 {
                out.push([u, v, w]);
            }
        }
    }
    let ys = axis(
        CUT_MIN[1],
        CUT_MAX[1],
        16,
        &[112, 128, 504, 512, 520, 896, 912],
    );
    let zs = axis(CUT_MIN[2], CUT_MAX[2], 20, &[8, 24, 512, 992, 1008]);
    for z in zs {
        for &y in &ys {
            for x in CUT_MIN[0] - 1..=CUT_MAX[0] {
                out.push([x, y, z]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn rays_cross_the_drill_and_partition_both_ways() -> crate::Result<()> {
        let rays = segments();
        let unique: BTreeSet<_> = rays.iter().map(|r| (r.start, r.delta)).collect();
        assert_eq!(unique.len(), rays.len());
        for (a, b) in [
            ([321, 257, 3], [321, 257, 160]),
            ([322, 257, 3], [322, 257, 160]),
            ([1023, 96, 512], [1023, 928, 512]),
            ([1032, 96, 511], [1032, 928, 511]),
        ] {
            assert!(rays.contains(&ray(a, b)));
            assert!(rays.contains(&ray(b, a)));
        }
        for window in crate::windows([4, 2, 2], [-2, -1, -1])? {
            for ray in &rays {
                ray.exact(window)?;
            }
        }
        Ok(())
    }

    #[test]
    fn lookup_grid_covers_every_root_and_both_sides_of_each_cut_seam() {
        let points = samples();
        let unique: BTreeSet<_> = points.iter().copied().collect();
        assert_eq!(points.len(), unique.len());
        let roots: BTreeSet<_> = points.iter().map(|p| p.map(|v| v / 512)).collect();
        assert_eq!(roots.len(), 16);
        for x in [1015, 1016, 1023, 1024, 1031, 1032] {
            for y in [111, 112, 511, 512, 911, 912] {
                for z in [7, 8, 511, 512, 1007, 1008] {
                    assert!(unique.contains(&[x, y, z]));
                }
            }
        }
        for z in 7..=24 {
            assert!(unique.contains(&[321, 257, z]));
        }
    }
}
