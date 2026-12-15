use super::Cell;

/// Explicit directional sampling of the field-driven candidate frontier.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CandidateNeighborhood {
    /// Original six axial neighbours in -x,+x,-y,+y,-z,+z order.
    #[default]
    Axial6,
    /// Six axial plus twelve face-diagonal and eight body-diagonal neighbours.
    ///
    /// Axial candidates come first; remaining offsets are ordered by z, y, x
    /// with x changing fastest. Drive is voltage drop divided by physical edge
    /// length. This reduces missing directions but remains a discrete grid model.
    Cubic26,
}

impl CandidateNeighborhood {
    /// Maximum neighbour visits per graph node in a frontier scan.
    pub const fn count(self) -> usize {
        match self {
            Self::Axial6 => 6,
            Self::Cubic26 => 26,
        }
    }

    pub(super) fn neighbors(
        self,
        cell: Cell,
        dimensions: [usize; 3],
    ) -> impl Iterator<Item = (Cell, f64)> {
        let mut result = [None; 26];
        for (index, offset) in OFFSETS.iter().take(self.count()).enumerate() {
            let next = std::array::from_fn(|axis| cell[axis].checked_add_signed(offset[axis]));
            if let [Some(x), Some(y), Some(z)] = next {
                let next = [x, y, z];
                if (0..3).all(|axis| next[axis] < dimensions[axis]) {
                    let axes = offset.iter().filter(|&&v| v != 0).count();
                    // Exactly 1.0 for the legacy path: preserve its arithmetic.
                    let length_in_cells = match axes {
                        1 => 1.0,
                        2 => std::f64::consts::SQRT_2,
                        _ => 3.0_f64.sqrt(),
                    };
                    result[index] = Some((next, length_in_cells));
                }
            }
        }
        result.into_iter().flatten()
    }
}

const OFFSETS: [[isize; 3]; 26] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, -1, -1],
    [0, -1, -1],
    [1, -1, -1],
    [-1, 0, -1],
    [1, 0, -1],
    [-1, 1, -1],
    [0, 1, -1],
    [1, 1, -1],
    [-1, -1, 0],
    [1, -1, 0],
    [-1, 1, 0],
    [1, 1, 0],
    [-1, -1, 1],
    [0, -1, 1],
    [1, -1, 1],
    [-1, 0, 1],
    [1, 0, 1],
    [-1, 1, 1],
    [0, 1, 1],
    [1, 1, 1],
];
