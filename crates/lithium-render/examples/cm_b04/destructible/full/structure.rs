//! Exact six-face connectivity for a building cut by axis-aligned planes.
//! Every non-air material in this fixture counts as structural.

use crate::Result;
use lithium_core::cm_tree::{CellBox, ExportWindow, Query, TreeSnapshot};

const MAX_BOXES: usize = 1 << 18;
const WORK_PER_BOX: usize = 1 << 20;

/// Return the number of solid centimetre cells in each connected component,
/// smallest first. All geometry and edit boundaries must occur in the
/// window-local planes. A partially occupied box invalidates the partition.
pub(super) fn components(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    planes: &[Vec<i64>; 3],
) -> Result<Vec<u128>> {
    let mut size = 1;
    for (axis, extent) in planes.iter().zip(window.extent_cm()) {
        if axis.len() < 2
            || axis[0] < 0
            || axis[axis.len() - 1] > i64::from(extent)
            || axis.windows(2).any(|p| p[0] >= p[1])
        {
            return Err("B06 expected ordered structural planes inside the window".into());
        }
        let intervals = axis.len() - 1;
        if intervals > MAX_BOXES / size {
            return Err("B06 structural grid budget exceeded".into());
        }
        size *= intervals;
    }

    // ExportWindow guarantees the checked local endpoints fit at this anchor.
    let anchor = window.anchor_cm();
    let mut volumes = Vec::with_capacity(size);
    for z in planes[2].windows(2) {
        for y in planes[1].windows(2) {
            for x in planes[0].windows(2) {
                let corner = |i: usize| [anchor[0] + x[i], anchor[1] + y[i], anchor[2] + z[i]];
                let bounds = CellBox::new(corner(0), corner(1))?;
                let count = snapshot.present_count(bounds, WORK_PER_BOX);
                match count {
                    Query::Ready(n) if n == 0 || n == bounds.volume() => volumes.push(n),
                    _ => {
                        return Err(
                            format!("B06 structural box {bounds:?} incomplete: {count:?}").into(),
                        );
                    }
                }
            }
        }
    }
    Ok(flood(
        &mut volumes,
        planes.each_ref().map(|axis| axis.len() - 1),
    ))
}

// The partition is a Cartesian product, so adjacent solid boxes always
// share a complete face. Consume each volume as soon as it is enqueued.
fn flood(volumes: &mut [u128], [nx, ny, nz]: [usize; 3]) -> Vec<u128> {
    let mut stack = Vec::new();
    let mut sizes = Vec::new();
    for seed in 0..volumes.len() {
        if volumes[seed] == 0 {
            continue;
        }
        let mut total = std::mem::take(&mut volumes[seed]);
        stack.push(seed);
        while let Some(i) = stack.pop() {
            let mut visit = |j: usize| {
                if volumes[j] != 0 {
                    total += std::mem::take(&mut volumes[j]);
                    stack.push(j);
                }
            };
            for (stride, len) in [(1, nx), (nx, ny), (nx * ny, nz)] {
                let coordinate = (i / stride) % len;
                if coordinate > 0 {
                    visit(i - stride);
                }
                if coordinate + 1 < len {
                    visit(i + stride);
                }
            }
        }
        sizes.push(total);
    }
    sizes.sort_unstable();
    sizes
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::{TreeLimits, TreeWorld};

    const LIMITS: TreeLimits = TreeLimits {
        leaf_bytes: 1 << 16,
        leaf_entries: 64,
        branches: 64,
        regions: 2,
        edits: 0,
    };

    #[test]
    fn edges_corners_and_row_wraps_do_not_connect() {
        // (0,0,0), (1,1,0) and (2,2,1) have edge and corner contact.
        let mut boxes = [0; 18];
        for i in [0, 4, 17] {
            boxes[i] = 1;
        }
        assert_eq!(flood(&mut boxes, [3, 3, 2]), [1, 1, 1]);
        let mut wrap = [0, 1, 2, 0, 0, 0];
        assert_eq!(flood(&mut wrap, [2, 3, 1]), [1, 2]);
    }

    #[test]
    fn flood_can_follow_a_path_in_both_directions_on_all_axes() {
        // The joined path goes around a gap on the first layer.
        let mut boxes = [0; 36];
        for i in [0, 12, 24, 28, 32, 33, 34, 35, 23, 11, 7, 3, 2] {
            boxes[i] = 1;
        }
        assert_eq!(flood(&mut boxes, [4, 3, 3]), [13]);
    }

    #[test]
    fn invalid_partitions_are_rejected_before_counting() -> Result<()> {
        let window = ExportWindow::new(RegionKey::new([0; 3])?, [1; 3])?;
        let mut world = TreeWorld::new(RegistryKey([0; 32]), LIMITS);
        world.fill_region(0, RegionKey::new([0; 3])?, 0)?;
        let empty = world.snapshot();
        for invalid in [
            vec![],
            vec![0],
            vec![-1, 1],
            vec![0, 0],
            vec![1, 0],
            vec![0, 513],
        ] {
            assert!(components(&empty, window, &[invalid, vec![0, 1], vec![0, 1]]).is_err());
        }
        let large = std::array::from_fn(|_| (0..=65).collect());
        assert!(components(&empty, window, &large).is_err());
        Ok(())
    }

    #[test]
    fn one_cell_cut_disconnects_across_a_region_seam_at_both_anchors() -> Result<()> {
        let planes = [vec![508, 511, 512, 520], vec![5, 6], vec![2, 3]];
        let edge = WORLD_LIMIT_CM / REGION_EDGE_CM;
        for near in [[-1; 3], [edge - 2, edge - 1, -edge]] {
            let window = ExportWindow::new(RegionKey::new(near)?, [2, 1, 1])?;
            let mut world = TreeWorld::new(RegistryKey([0; 32]), LIMITS);
            let [x, y, z] = window.anchor_cm();
            let [rx, ry, rz] = window.anchor_cm().map(|v| v.div_euclid(REGION_EDGE_CM));
            let left = world.fill_region(0, RegionKey::new([rx, ry, rz])?, 0)?;
            assert!(components(&world.snapshot(), window, &planes).is_err());
            let ready = world.fill_region(left, RegionKey::new([rx + 1, ry, rz])?, 0)?;
            let bar = CellBox::new([x + 508, y + 5, z + 2], [x + 520, y + 6, z + 3])?;
            let filled = world.fill_box(ready, bar, 1, WORK_PER_BOX)?;
            let before = world.snapshot();
            let cut = CellBox::new([x + 511, y + 5, z + 2], [x + 512, y + 6, z + 3])?;
            world.fill_box(filled, cut, 0, WORK_PER_BOX)?;
            assert_eq!(components(&before, window, &planes)?, [12]);
            assert_eq!(components(&world.snapshot(), window, &planes)?, [3, 8]);
            let coarse = [vec![508, 520], vec![5, 6], vec![2, 3]];
            assert!(components(&world.snapshot(), window, &coarse).is_err());
        }
        Ok(())
    }
}
