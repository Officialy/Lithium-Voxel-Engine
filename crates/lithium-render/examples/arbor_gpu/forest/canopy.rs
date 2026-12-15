//! Material-specific reduction on aligned cubes in the original 1 cm grid.
use lithium_core::cm_leaf::DenseLeaf;

/// Use the signed world corner so a cube keeps the same threshold on reload.
/// Only marginal oak coverage needs a varying threshold.
fn phase([x, y, z]: [i64; 3]) -> usize {
    let h = super::hash(x, z) ^ (y as u32).wrapping_mul(0x9e37_79b1);
    (h.wrapping_mul(0x85eb_ca77) >> 30) as usize
}

/// Choose the material for one cube. Its non-overlapping sample counts
/// include air. Steps are 1, 2, 4 or 8 centimetres.
pub(super) fn classify(hist: [usize; 8], step: usize, origin: [i64; 3]) -> u8 {
    let volume = step * step * step;
    let ground = hist[5] + hist[6] + hist[7];
    let wood = hist[1] + hist[2];
    let foliage = hist[3] + hist[4];

    // Retain low ground relief. A layer of moss or grass on a soil block
    // should also win ties with the buried soil.
    if ground * 8 >= volume && ground >= wood.max(foliage) {
        return if hist[7] >= hist[6].max(hist[5]) {
            7
        } else if hist[6] >= hist[5] {
            6
        } else {
            5
        };
    }

    // A twig's cross section need not grow in proportion to the cube face.
    // Cap wood support at four cells per cm of length beyond a 4 cm cube.
    // A coarse outside face should display the shell, even if the core wins
    // a simple material vote. Fully interior cubes keep the wood class.
    if wood >= volume.div_ceil(8).min(4 * step) && wood >= foliage {
        return if hist[2] > 0 { 2 } else { 1 };
    }

    // The thin oak mask overfills silhouettes when a single occupied cell
    // produces an opaque 2 cm cube. Keep one quarter of these marginal tips
    // and soften the 4 cm threshold over 7..10 occupied cells. Redwood
    // sprays include connected axes and keep the lower support threshold.
    let oak = hist[3] >= hist[4];
    let threshold = match (oak, step) {
        (true, 2) => 1 + usize::from(phase(origin) != 0),
        (true, 4) => 7 + phase(origin),
        _ => volume.div_ceil(8),
    };
    if foliage < threshold {
        0
    } else if oak {
        3
    } else {
        4
    }
}

/// Downsample each cube in a native 8³ leaf independently. Its world
/// minimum must be aligned to the step on all three axes.
pub(super) fn reduce(cells: &mut DenseLeaf, step: usize, origin: [i64; 3]) {
    if step == 1 || cells.iter().all(|v| *v == cells[0]) {
        return;
    }
    for z in (0..8).step_by(step) {
        for y in (0..8).step_by(step) {
            for x in (0..8).step_by(step) {
                let mut counts = [0; 8];
                for k in z..z + step {
                    for j in y..y + step {
                        let start = x + 8 * j + 64 * k;
                        for &v in &cells[start..start + step] {
                            counts[v as usize] += 1;
                        }
                    }
                }
                let corner = [
                    origin[0] + x as i64,
                    origin[1] + y as i64,
                    origin[2] + z as i64,
                ];
                let value = classify(counts, step, corner);
                for k in z..z + step {
                    for j in y..y + step {
                        let start = x + 8 * j + 64 * k;
                        cells[start..start + step].fill(value);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homogeneous_cubes_preserve_every_material_at_every_step() {
        for step in [1, 2, 4, 8] {
            for kind in 0..8 {
                let mut hist = [0; 8];
                hist[kind] = step * step * step;
                assert_eq!(classify(hist, step, [-8; 3]), kind as u8);
            }
        }
    }

    #[test]
    fn shell_twig_and_ground_support_survive() {
        let at = [-8, 16, -24];
        assert_eq!(classify([4, 55, 5, 0, 0, 0, 0, 0], 4, at), 2);
        assert_eq!(classify([480, 0, 32, 0, 0, 0, 0, 0], 8, at), 2);
        assert_eq!(classify([481, 0, 31, 0, 0, 0, 0, 0], 8, at), 0);
        assert_eq!(classify([0, 0, 0, 0, 0, 256, 256, 0], 8, at), 6);
    }

    #[test]
    fn sparse_oak_edges_are_world_locked_and_sprays_retain_their_ribs() {
        let mut oak = [0; 512];
        let mut spray = [0; 512];
        for i in (0..8).step_by(2) {
            oak[i] = 3;
            spray[i] = 4;
        }
        let mut total = 0;
        for x in -8..8 {
            let base = [8 * x, -8, 0];
            let mut cells = oak;
            reduce(&mut cells, 2, base);
            for i in (0..8).step_by(2) {
                let corner = [base[0] + i as i64, -8, 0];
                let expected = classify([7, 0, 0, 1, 0, 0, 0, 0], 2, corner);
                assert_eq!(cells[i + 73], expected);
                total += usize::from(expected == 3);
            }
        }
        assert!((1..64).contains(&total));
        reduce(&mut spray, 2, [-8, -8, 0]);
        assert_eq!(spray.iter().filter(|&&v| v == 4).count(), 32);
    }
}
