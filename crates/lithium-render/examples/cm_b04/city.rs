//! B04 buildings from an integer membership function: one test building,
//! and the city of eight blocks on a 64 × 64 m footprint.
//!
//! A building is a hollow box on the ground. Its walls are one leaf
//! (8 cm) thick, with floor slabs every storey and a roof slab. Walls are
//! brick and mortar in a running bond, cut by window openings every bay
//! with 2 cm frames. Some buildings add a six-colour mosaic band at
//! street level or a twenty-colour sign band on the front wall. Building
//! origins, footprints, storeys and slabs are multiples of 8 cm, so every
//! leaf is wholly air, wholly floor or part of the wall shell, and
//! repeated walls intern to shared leaves.

use super::Result;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_leaf::DenseLeaf;
use lithium_core::cm_scale::{LEAF_CELL_COUNT, LEAF_EDGE_CM, REGION_EDGE_CM};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{ExportWindow, REGION_GENERATION_WORK, TreeLimits, TreeWorld};

pub(super) const GROUND: u8 = 1;
pub(super) const MORTAR: u8 = 2;
pub(super) const FRAME: u8 = 3;
pub(super) const FLOOR: u8 = 4;
/// First brick material; building `i` uses `BRICK + 2i` and `BRICK + 2i + 1`.
pub(super) const BRICK: u8 = 10;
pub(super) const MOSAIC: u8 = 30;
pub(super) const SIGN: u8 = 40;
const MOSAIC_COLOURS: i64 = 6;
const SIGN_COLOURS: i64 = 20;

const fn ids<const N: usize>(first: u8) -> [u8; N] {
    let mut ids = [0; N];
    let mut i = 0;
    while i < N {
        ids[i] = first + i as u8;
        i += 1;
    }
    ids
}

/// Every brick, mosaic and sign material, for hit summaries.
pub(super) const BRICK_IDS: [u8; 16] = ids(BRICK);
pub(super) const MOSAIC_IDS: [u8; MOSAIC_COLOURS as usize] = ids(MOSAIC);
pub(super) const SIGN_IDS: [u8; SIGN_COLOURS as usize] = ids(SIGN);

/// Ground cells per square centimetre of footprint.
pub(super) const GROUND_DEPTH: i64 = 8;
const LEAF: i64 = LEAF_EDGE_CM as i64;
const WALL: i64 = LEAF;
const SLAB: i64 = LEAF;
pub(super) const STOREY: i64 = 320;
/// Window period along a wall, and the opening within each bay.
const BAY: i64 = 320;
const OPENING_U: [i64; 2] = [96, 224];
/// Opening heights above each storey's slab base.
const OPENING_Y: [i64; 2] = [104, 264];
const FRAME_WIDTH: i64 = 2;
/// A bay has an opening only if the opening and its frame end at least
/// this far before the wall's far end.
const CORNER_MARGIN: i64 = 96;
const BRICK_LENGTH: i64 = 24;
const COURSE: i64 = 8;
const MOSAIC_Y: [i64; 2] = [16, 80];
const SIGN_Y: [i64; 2] = [272, 304];

/// How a leaf-aligned 8³ block of a building is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Air,
    Floor,
    /// Part of the wall shell: evaluate every cell.
    Wall,
}

/// One building. Coordinates are window-local centimetres.
#[derive(Clone, Copy, Debug)]
pub(super) struct Building {
    /// Minimum corner at ground level; each component a multiple of 8.
    pub origin: [i64; 3],
    /// Footprint along x and z; multiples of 8.
    pub width: i64,
    pub depth: i64,
    pub storeys: i64,
    pub bricks: [u8; 2],
    pub mosaic: bool,
    /// A sign band on the minimum-z wall.
    pub sign: bool,
}

impl Building {
    pub fn height(&self) -> i64 {
        self.storeys * STOREY + SLAB
    }

    /// Half-open window-local bounds.
    pub fn bounds(&self) -> [[i64; 3]; 2] {
        let [x, y, z] = self.origin;
        [
            self.origin,
            [x + self.width, y + self.height(), z + self.depth],
        ]
    }

    fn local(&self, p: [i64; 3]) -> Option<[i64; 3]> {
        let local: [i64; 3] = std::array::from_fn(|i| p[i] - self.origin[i]);
        let size = [self.width, self.height(), self.depth];
        (0..3)
            .all(|i| (0..size[i]).contains(&local[i]))
            .then_some(local)
    }

    /// Material of the window-local cell `p`; air outside the building.
    pub fn material(&self, p: [i64; 3]) -> u8 {
        let Some([x, y, z]) = self.local(p) else {
            return 0;
        };
        let face_z = z < WALL || z >= self.depth - WALL;
        let face_x = x < WALL || x >= self.width - WALL;
        if !face_z && !face_x {
            return if y.rem_euclid(STOREY) < SLAB {
                FLOOR
            } else {
                0
            };
        }
        // Walls on the z faces run along x and own the corner columns;
        // walls on the x faces run along z.
        let (u, length) = if face_z {
            (x, self.width)
        } else {
            (z, self.depth)
        };
        self.wall(u, length, y, face_z && z < WALL)
    }

    fn wall(&self, u: i64, length: i64, y: i64, front: bool) -> u8 {
        let opening_end = u.div_euclid(BAY) * BAY + OPENING_U[1] + FRAME_WIDTH;
        if y < self.storeys * STOREY && opening_end <= length - CORNER_MARGIN {
            let bay = u.rem_euclid(BAY);
            let level = y.rem_euclid(STOREY);
            let within =
                |v: i64, [lo, hi]: [i64; 2], grow: i64| (lo - grow..hi + grow).contains(&v);
            if within(bay, OPENING_U, 0) && within(level, OPENING_Y, 0) {
                return 0;
            }
            if within(bay, OPENING_U, FRAME_WIDTH) && within(level, OPENING_Y, FRAME_WIDTH) {
                return FRAME;
            }
        }
        if self.sign && front && (SIGN_Y[0]..SIGN_Y[1]).contains(&y) {
            return SIGN + (u + 3 * y).rem_euclid(SIGN_COLOURS) as u8;
        }
        if self.mosaic && (MOSAIC_Y[0]..MOSAIC_Y[1]).contains(&y) {
            let tile = u.div_euclid(2) + 3 * y.div_euclid(2);
            return MOSAIC + tile.rem_euclid(MOSAIC_COLOURS) as u8;
        }
        // Running bond: alternate courses shift by half a brick.
        let shifted = u + y.div_euclid(COURSE).rem_euclid(2) * (BRICK_LENGTH / 2);
        if y.rem_euclid(COURSE) == COURSE - 1
            || shifted.rem_euclid(BRICK_LENGTH) == BRICK_LENGTH - 1
        {
            return MORTAR;
        }
        self.bricks[shifted.div_euclid(BRICK_LENGTH).rem_euclid(2) as usize]
    }

    // The class of the 8³ block with window-local minimum `min`, which
    // must be leaf-aligned relative to the origin.
    fn block(&self, min: [i64; 3]) -> Block {
        let Some([x, y, z]) = self.local(min) else {
            return Block::Air;
        };
        if x < WALL || x >= self.width - WALL || z < WALL || z >= self.depth - WALL {
            Block::Wall
        } else if y.rem_euclid(STOREY) < SLAB {
            Block::Floor
        } else {
            Block::Air
        }
    }

    /// Non-air cells, from the block classes and the cells of wall blocks.
    pub fn cells(&self) -> u128 {
        let [lo, hi] = self.bounds();
        let mut count = 0;
        for z in (lo[2]..hi[2]).step_by(LEAF as usize) {
            for y in (lo[1]..hi[1]).step_by(LEAF as usize) {
                for x in (lo[0]..hi[0]).step_by(LEAF as usize) {
                    count += match self.block([x, y, z]) {
                        Block::Air => 0,
                        Block::Floor => LEAF_CELL_COUNT as u128,
                        Block::Wall => leaf_cells([x, y, z], |p| self.material(p))
                            .iter()
                            .filter(|&&m| m != 0)
                            .count() as u128,
                    };
                }
            }
        }
        count
    }
}

fn leaf_cells(min: [i64; 3], material: impl Fn([i64; 3]) -> u8) -> DenseLeaf {
    std::array::from_fn(|i| {
        let i = i as i64;
        material([min[0] + (i & 7), min[1] + ((i >> 3) & 7), min[2] + (i >> 6)])
    })
}

/// Buildings on a ground slab whose top is at window-local `ground_y`.
pub(super) struct Scene {
    pub ground_y: i64,
    pub buildings: Vec<Building>,
}

impl Scene {
    /// Material of the window-local cell `p`.
    pub fn material(&self, p: [i64; 3]) -> u8 {
        if (self.ground_y - GROUND_DEPTH..self.ground_y).contains(&p[1]) {
            return GROUND;
        }
        self.buildings
            .iter()
            .map(|b| b.material(p))
            .find(|&m| m != 0)
            .unwrap_or(0)
    }

    /// The 8³ block with window-local minimum `min`.
    pub fn leaf(&self, min: [i64; 3]) -> DenseLeaf {
        if (self.ground_y - GROUND_DEPTH..self.ground_y).contains(&min[1]) {
            return [GROUND; LEAF_CELL_COUNT];
        }
        for building in &self.buildings {
            match building.block(min) {
                Block::Air => {}
                Block::Floor => return [FLOOR; LEAF_CELL_COUNT],
                Block::Wall => return leaf_cells(min, |p| building.material(p)),
            }
        }
        [0; LEAF_CELL_COUNT]
    }

    /// Ground cells of `window` plus the cells of every building.
    pub fn cells(&self, window: ExportWindow) -> u128 {
        let [x, _, z] = window.extent_cm().map(i64::from);
        let ground = (x * z * GROUND_DEPTH) as u128;
        ground + self.buildings.iter().map(Building::cells).sum::<u128>()
    }
}

/// The single test building, with every wall feature, in a 3 × 2 × 3-root
/// window.
pub(super) const ONE_REGIONS: [u32; 3] = [3, 2, 3];
pub(super) fn one() -> Scene {
    Scene {
        ground_y: 256,
        buildings: vec![Building {
            origin: [472, 256, 472],
            width: 592,
            depth: 584,
            storeys: 2,
            bricks: [BRICK, BRICK + 1],
            mosaic: true,
            sign: true,
        }],
    }
}

/// The city in a 13 × 4 × 13-root window: two rows of four blocks,
/// 13.04 × 29.52 m each, separated by 2.96 m streets.
pub(super) const CITY_REGIONS: [u32; 3] = [13, 4, 13];
const CITY_STOREYS: [i64; 8] = [2, 3, 4, 3, 4, 2, 3, 4];
pub(super) fn city() -> Scene {
    let buildings = (0..8)
        .map(|i| {
            let (column, row) = (i % 4, i / 4);
            Building {
                origin: [152 + column * 1600, 512, 152 + row * 3248],
                width: 1304,
                depth: 2952,
                storeys: CITY_STOREYS[i as usize],
                bricks: [BRICK + 2 * i as u8, BRICK + 2 * i as u8 + 1],
                mosaic: i == 2 || i == 5,
                sign: i == 1 || i == 6,
            }
        })
        .collect();
    Scene {
        ground_y: 512,
        buildings,
    }
}

/// Generate every root of `window` from `scene`.
pub(super) fn build(window: ExportWindow, scene: &Scene, limits: TreeLimits) -> Result<TreeWorld> {
    let mut world = TreeWorld::new(RegistryKey([0xb4; 32]), limits);
    let first = window.anchor_cm().map(|cm| cm.div_euclid(REGION_EDGE_CM));
    let [nx, ny, nz] = window.regions().map(i64::from);
    let mut revision = 0;
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let offset = [x, y, z].map(|r| r * REGION_EDGE_CM);
                let key = RegionKey::new([first[0] + x, first[1] + y, first[2] + z])?;
                revision = world.generate_region(revision, key, REGION_GENERATION_WORK, |p| {
                    scene.leaf(std::array::from_fn(|i| offset[i] + i64::from(p[i])))
                })?;
            }
        }
    }
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::cm_leaf::{CompressedLeaf, LeafCodec};

    fn building() -> Building {
        one().buildings[0]
    }

    #[test]
    fn walls_windows_frames_and_bands_follow_the_layout() {
        let b = building();
        let at = |x: i64, y: i64, z: i64| b.material([472 + x, 256 + y, 472 + z]);
        // Interior air above the ground slab, the slab and the roof slab.
        assert_eq!(at(100, 100, 100), 0);
        assert_eq!(at(100, 3, 100), FLOOR);
        assert_eq!(at(100, 640, 100), FLOOR);
        assert_eq!(at(100, 648, 100), 0);
        // A window opening on the front wall, its frame and wall beside it.
        assert_eq!(at(100, 150, 3), 0);
        assert_eq!(at(95, 150, 3), FRAME);
        assert_eq!(at(225, 150, 3), FRAME);
        assert_ne!(at(226, 150, 3), 0);
        // The second bay's opening would end within the margin: solid.
        assert_ne!(at(450, 150, 3), 0);
        assert_eq!(at(100, 265, 3), FRAME);
        // Mortar course, the sign band on the front and the mosaic band.
        assert_eq!(at(40, 7, 3), MORTAR);
        assert!((SIGN..SIGN + 20).contains(&at(40, 280, 3)));
        assert!(!(SIGN..SIGN + 20).contains(&at(40, 280, 580)));
        assert!((MOSAIC..MOSAIC + 6).contains(&at(40, 20, 580)));
        // No openings near corners; side walls use z along the wall.
        assert_ne!(at(3, 150, 50), 0);
        assert_eq!(at(3, 150, 100), 0);
        assert_eq!(at(592, 0, 0), 0);
    }

    #[test]
    fn block_classes_agree_with_every_cell() {
        let scene = one();
        let b = scene.buildings[0];
        let [lo, hi] = b.bounds();
        let mut sampled = [false; 3];
        let mut ground = false;
        for z in (lo[2] - LEAF..hi[2] + LEAF).step_by(LEAF as usize) {
            for y in (lo[1] - LEAF..hi[1] + LEAF).step_by(LEAF as usize) {
                for x in [lo[0] - 8, lo[0], lo[0] + 8, lo[0] + 296, hi[0] - 8, hi[0]] {
                    let min = [x, y, z];
                    let cells = scene.leaf(min);
                    assert_eq!(cells, leaf_cells(min, |p| scene.material(p)), "{min:?}");
                    if y == scene.ground_y - GROUND_DEPTH {
                        ground = true;
                        assert_eq!(cells, [GROUND; LEAF_CELL_COUNT], "{min:?}");
                        continue;
                    }
                    let class = b.block(min);
                    sampled[class as usize] = true;
                    match class {
                        Block::Air => assert_eq!(cells, [0; LEAF_CELL_COUNT], "{min:?}"),
                        Block::Floor => assert_eq!(cells, [FLOOR; LEAF_CELL_COUNT], "{min:?}"),
                        Block::Wall => assert!(!cells.contains(&FLOOR), "{min:?}"),
                    }
                }
            }
        }
        assert!(ground);
        assert_eq!(sampled, [true; 3], "sample air, floor and wall blocks");
    }

    #[test]
    fn wall_leaves_cover_the_multi_material_codecs() {
        let b = building();
        let codec = |x: i64, y: i64| {
            CompressedLeaf::encode(&leaf_cells([472 + x, 256 + y, 472], |p| b.material(p))).codec()
        };
        // Two bricks either side of a vertical joint on an offset
        // course, with mortar.
        assert_eq!(codec(32, 120), LeafCodec::Palette2);
        // One brick and mortar.
        assert_eq!(codec(40, 120), LeafCodec::Binary);
        // Six mosaic colours, then twenty sign colours.
        assert_eq!(codec(40, 24), LeafCodec::Palette4);
        assert_eq!(codec(40, 280), LeafCodec::Raw8);
    }

    #[test]
    fn city_blocks_stay_inside_the_window_and_apart() {
        let city = city();
        let extent = CITY_REGIONS.map(|r| i64::from(r) * REGION_EDGE_CM);
        for (i, a) in city.buildings.iter().enumerate() {
            let [lo, hi] = a.bounds();
            assert!((0..3).all(|k| lo[k] >= 0 && hi[k] <= extent[k]));
            assert!(a.origin.iter().all(|v| v % 8 == 0));
            for b in &city.buildings[i + 1..] {
                let [blo, bhi] = b.bounds();
                assert!((0..3).any(|k| hi[k] <= blo[k] || bhi[k] <= lo[k]));
            }
        }
    }
}
