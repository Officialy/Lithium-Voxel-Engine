//! Crop-local diagnostics, with boundary uncertainty kept separate.

use lithium_gen::arbor::VoxelCrop;

#[derive(Default)]
pub(super) struct Report {
    pub wood_cells: usize,
    pub wood_components: usize,
    pub foliage_cells: usize,
    pub supported: usize,
    pub unsupported: usize,
    pub boundary: usize,
}

pub(super) fn inspect(crop: &VoxelCrop) -> Report {
    let mut report = Report::default();
    let mut seen = vec![false; crop.cells.len()];
    let mut queue = Vec::new();
    for (index, &value) in crop.cells.iter().enumerate() {
        if !(1..=2).contains(&value) {
            continue;
        }
        report.wood_cells += 1;
        if seen[index] {
            continue;
        }
        report.wood_components += 1;
        queue.clear();
        queue.push(index);
        seen[index] = true;
        let mut cursor = 0;
        while cursor < queue.len() {
            let cell = queue[cursor];
            cursor += 1;
            neighbours(crop, cell, true, |next| {
                if !seen[next] && (1..=2).contains(&crop.cells[next]) {
                    seen[next] = true;
                    queue.push(next);
                }
            });
        }
    }
    for (index, &value) in crop.cells.iter().enumerate() {
        if !(3..=4).contains(&value) || seen[index] {
            continue;
        }
        let mut touches_wood = false;
        let mut touches_boundary = false;
        queue.clear();
        queue.push(index);
        seen[index] = true;
        let mut cursor = 0;
        while cursor < queue.len() {
            let cell = queue[cursor];
            cursor += 1;
            let coordinate = coordinates(crop, cell);
            touches_boundary |= coordinate
                .iter()
                .zip(crop.dimensions)
                .any(|(&v, n)| v == 0 || v + 1 == n as usize);
            neighbours(crop, cell, false, |next| {
                touches_wood |= (1..=2).contains(&crop.cells[next]);
                if !seen[next] && (3..=4).contains(&crop.cells[next]) {
                    seen[next] = true;
                    queue.push(next);
                }
            });
        }
        report.foliage_cells += queue.len();
        if touches_wood {
            report.supported += queue.len();
        } else if touches_boundary {
            report.boundary += queue.len();
        } else {
            report.unsupported += queue.len();
        }
    }
    report
}

fn coordinates(crop: &VoxelCrop, index: usize) -> [usize; 3] {
    let [width, height, _] = crop.dimensions.map(|n| n as usize);
    [
        index % width,
        index / width % height,
        index / (width * height),
    ]
}

fn neighbours(crop: &VoxelCrop, index: usize, faces_only: bool, mut visit: impl FnMut(usize)) {
    let [x, y, z] = coordinates(crop, index).map(|v| v as i64);
    let [width, height, depth] = crop.dimensions.map(i64::from);
    for dz in -1i64..=1 {
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                let distance = dx.abs() + dy.abs() + dz.abs();
                if distance == 0 || (faces_only && distance != 1) {
                    continue;
                }
                let [a, b, c] = [x + dx, y + dy, z + dz];
                if a >= 0 && a < width && b >= 0 && b < height && c >= 0 && c < depth {
                    visit((a + width * (b + height * c)) as usize);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> VoxelCrop {
        VoxelCrop {
            min_cm: [0; 3],
            dimensions: [6; 3],
            cells: vec![0; 216],
        }
    }

    #[test]
    fn wood_needs_faces_but_foliage_can_touch_a_corner() {
        let mut crop = fixture();
        crop.cells[1 + 6 + 36] = 2;
        crop.cells[2 + 12 + 72] = 2;
        crop.cells[3 + 18 + 108] = 3;
        let report = inspect(&crop);
        assert_eq!(report.wood_components, 2);
        assert_eq!(report.supported, 1);
        assert_eq!(report.unsupported, 0);
    }

    #[test]
    fn enclosed_and_boundary_foliage_have_different_status() {
        let mut crop = fixture();
        crop.cells[1 + 6 + 36] = 3;
        crop.cells[5 + 30 + 180] = 4;
        let report = inspect(&crop);
        assert_eq!(report.unsupported, 1);
        assert_eq!(report.boundary, 1);
        assert_eq!(report.foliage_cells, 2);
    }
}
