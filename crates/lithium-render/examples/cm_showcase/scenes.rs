//! Editable versions of the verified benchmark fixtures. The generators run
//! against their original windows. Flight margins are additional known-air
//! roots, leaving every generated cell at its original world coordinate.

use crate::Result;
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WorldVoxel};
use lithium_core::cm_tree::{CellBox, ExportWindow, Query, TreeLimits, TreeSnapshot, TreeWorld};

#[path = "../support/cm_fixture.rs"]
mod bars;
#[path = "../cm_b01/plane.rs"]
mod plane;
// The single-tree benchmark counts cells by brute force in its oracle.
#[allow(dead_code)]
#[path = "../cm_b03/tree.rs"]
mod tree;
// The forest's independent cell oracle runs in cm_b03.
#[allow(dead_code)]
#[path = "../cm_b03/forest.rs"]
mod forest;
// Material groups and the cell oracle support cm_b04's ray checks.
#[allow(dead_code)]
#[path = "../cm_b04/city.rs"]
mod city;
#[path = "../cm_b04/destructible/full/geometry.rs"]
mod geometry;
// The full random region and packed V1 checks run in cm_b05.
#[allow(dead_code)]
#[path = "../cm_b05/fixture.rs"]
mod stress;
#[path = "../cm_b04/destructible/full/structure.rs"]
mod structure;

use city::FLOOR;
pub(super) use geometry::{CUT_MAX, CUT_MIN, DRILL, THICKNESS};

/// Materials restored by the B06 wall and partition repairs.
pub(super) const BRICK: u8 = city::BRICK;
pub(super) const FRAME: u8 = city::FRAME;

// Bounds on the authoritative tree, including edited branches held by old
// snapshots. The widest scene is the 24 × 11 × 24 plane. The random slab
// starts with 65,536 distinct leaves. The frame keeps its own smaller caps.
const LIMITS: TreeLimits = TreeLimits {
    regions: 24 * 11 * 24,
    branches: 1 << 22,
    leaf_entries: 1 << 17,
    leaf_bytes: 128 << 20,
    edits: 65 * 65 * 65,
};

/// The selection order is also the keyboard shortcut order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Plane,
    Tree,
    Forest,
    Building,
    City,
    Checker,
    Sparse,
    Random,
    Destruction,
    FarPlane,
    Bars,
}

pub(super) const ALL: [Kind; 11] = [
    Kind::Plane,
    Kind::Tree,
    Kind::Forest,
    Kind::Building,
    Kind::City,
    Kind::Checker,
    Kind::Sparse,
    Kind::Random,
    Kind::Destruction,
    Kind::FarPlane,
    Kind::Bars,
];

/// Camera positions are local centimetres. Speed is centimetres per second.
pub(super) struct Scene {
    pub world: TreeWorld,
    pub window: ExportWindow,
    pub eye: [i32; 3],
    pub target: [i32; 3],
    pub speed: f32,
}

fn window(anchor: [i64; 3], roots: [u32; 3]) -> Result<ExportWindow> {
    Ok(ExportWindow::new(RegionKey::new(anchor)?, roots)?)
}

/// Script coordinates and structural planes use the unpadded B06 anchor.
pub(super) fn destruction_window() -> Result<ExportWindow> {
    window(geometry::NEAR, geometry::REGIONS)
}

/// First azimuth of each B01 orbit. The interactive lens uses the same
/// horizontal field of view with a range determined by the scene window.
pub(super) fn orbit(radius: i32) -> crate::camera::Pose {
    let [x, y, z] = plane::CENTER.map(|v| v as i32);
    let mut pose =
        crate::camera::Pose::look_at([x, y + radius * 3 / 5, z + radius * 4 / 5], [x, y, z]);
    pose.lens.fov_x = 2.0 * (33.0_f32 / 43.0).atan();
    pose
}

/// Check the original building's six-face partition after a scripted edit.
/// Freehand edits can introduce new boundaries outside this partition.
pub(super) fn components(snapshot: &TreeSnapshot, cut: bool, drilled: bool) -> Result<Vec<u128>> {
    let sizes = structure::components(snapshot, destruction_window()?, &geometry::planes())?;
    let bore = if drilled { THICKNESS as u128 } else { 0 };
    let expected = if cut {
        let wing = (geometry::ORIGINAL - 12_800_000) / 2;
        vec![wing - bore, wing]
    } else {
        vec![geometry::ORIGINAL - bore]
    };
    if sizes != expected {
        return Err(format!("B06 components {sizes:?}, expected {expected:?}").into());
    }
    Ok(sizes)
}

impl Kind {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Plane => "B01 Layered plane",
            Self::Tree => "B03 Single tree",
            Self::Forest => "B03 Forest",
            Self::Building => "B04 Brick house",
            Self::City => "B04 City",
            Self::Checker => "B05 Checkerboard",
            Self::Sparse => "B05 Sparse band",
            Self::Random => "B05 Random slab",
            Self::Destruction => "B06 Destruction",
            Self::FarPlane => "B09 World edge",
            Self::Bars => "Frame and bars",
        }
    }

    /// Generate a fresh editable world and validate all roots before upload.
    pub(super) fn build(self) -> Result<Scene> {
        match self {
            Self::Plane | Self::FarPlane => {
                let window = plane::windows()?[usize::from(self == Self::FarPlane)];
                Scene {
                    world: plane::build(window, LIMITS)?,
                    window,
                    // Look along the exposed edge to show all three layers.
                    eye: [48, 2600, 5960],
                    target: [320, 2560, 6830],
                    speed: 800.0,
                }
                .checked(13_824_000_000)
            }
            Self::Tree => {
                let window = window([-1; 3], [2; 3])?;
                Scene {
                    world: tree::build(window, [512; 3], LIMITS)?,
                    window,
                    eye: [162, 782, 72],
                    target: [512, 720, 512],
                    speed: 200.0,
                }
                .surround([1; 3])?
                .checked(1024 * 1024 * 8 + 487_986)
            }
            Self::Forest => {
                let window = window([-6, -2, -6], forest::REGIONS)?;
                Scene {
                    world: forest::build(window, &forest::TreeBlocks::new(), LIMITS)?,
                    window,
                    eye: [1880, 1930, 232],
                    target: [3370, 1120, 2080],
                    speed: 480.0,
                }
                .surround([2; 3])?
                .checked(6656 * 6656 * 8 + 256 * 487_986)
            }
            Self::Building | Self::City => {
                let (layout, window, eye, target, speed, margin) = if self == Self::Building {
                    (
                        city::one(),
                        window([-1; 3], city::ONE_REGIONS)?,
                        [95, 798, -210],
                        [768, 546, 738],
                        240.0,
                        [2; 3],
                    )
                } else {
                    (
                        city::city(),
                        window([-6, -1, -6], city::CITY_REGIONS)?,
                        [970, 2550, -1030],
                        [2700, 815, 2140],
                        620.0,
                        [3; 3],
                    )
                };
                Scene {
                    world: city::build(window, &layout, LIMITS)?,
                    window,
                    eye,
                    target,
                    speed,
                }
                .surround(margin)?
                // The B04 oracle counts every wall cell. Use the verified
                // totals so a scene switch needs only the root counts.
                .checked(if self == Self::Building {
                    37_442_560
                } else {
                    1_793_318_400
                })
            }
            Self::Checker | Self::Sparse | Self::Random => {
                let (layout, eye, target) = match self {
                    Self::Checker => (stress::Scene::Checker, [184, 548, -228], [736, 231, 232]),
                    Self::Sparse => (stress::Scene::Sparse, [425, 363, -256], [536, 262, 178]),
                    // A full random upload exceeds the default 128 MiB storage binding.
                    _ => (stress::Scene::Slab(0), [295, 424, -312], [720, 256, 48]),
                };
                Scene {
                    world: layout.build(LIMITS)?,
                    window: stress::window()?,
                    eye,
                    target,
                    speed: 130.0,
                }
                .surround([1; 3])?
                .checked(layout.present())
            }
            Self::Destruction => {
                let window = destruction_window()?;
                Scene {
                    world: geometry::build(window, LIMITS)?,
                    window,
                    eye: [-326, 1350, -1330],
                    target: [1024, 490, 410],
                    speed: 360.0,
                }
                .surround([3, 2, 3])?
                .checked(geometry::ORIGINAL)
            }
            Self::Bars => {
                let (world, _) = bars::checked_world()?;
                let frame = 160_u128.pow(3) - (3 * 160 * 136 * 136 - 2 * 136 * 136 * 136);
                Scene {
                    world,
                    window: window([0; 3], [2; 3])?,
                    eye: [435, 605, 345],
                    target: [560, 525, 560],
                    speed: 100.0,
                }
                .checked(frame + 7 * 136 * 4 + 200 * 200 * 8)
            }
        }
    }
}

impl Scene {
    /// Materialize a shell around the original window, never inside it.
    /// The camera moves by the local origin shift, keeping its world pose.
    fn surround(mut self, margin: [u32; 3]) -> Result<Self> {
        let original = self.window.regions();
        let first = self
            .window
            .anchor_cm()
            .map(|v| v.div_euclid(REGION_EDGE_CM));
        let start = std::array::from_fn(|i| first[i] - i64::from(margin[i]));
        let size = std::array::from_fn(|i| original[i] + 2 * margin[i]);
        self.window = window(start, size)?;
        let mut revision = self.world.snapshot().revision();
        for z in 0..size[2] {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let index = [x, y, z];
                    if (0..3).all(|i| (margin[i]..margin[i] + original[i]).contains(&index[i])) {
                        continue;
                    }
                    let key =
                        RegionKey::new(std::array::from_fn(|i| start[i] + i64::from(index[i])))?;
                    revision = self.world.fill_region(revision, key, 0)?;
                }
            }
        }
        for (i, roots) in margin.into_iter().enumerate() {
            let shift = roots as i32 * REGION_EDGE_CM as i32;
            self.eye[i] += shift;
            self.target[i] += shift;
        }
        Ok(self)
    }

    fn checked(self, cells: u128) -> Result<Self> {
        let snapshot = self.world.snapshot();
        let anchor = self.window.anchor_cm();
        let extent = self.window.extent_cm().map(i64::from);
        let bounds = CellBox::new(anchor, std::array::from_fn(|i| anchor[i] + extent[i]))?;
        let occupied = snapshot.present_count(bounds, LIMITS.regions);
        if occupied != Query::Ready(cells) {
            return Err(format!("expected {cells} occupied cells, found {occupied:?}").into());
        }
        let eye = WorldVoxel::new(anchor)?.checked_offset(self.eye.map(i64::from))?;
        if snapshot.voxel(eye) != Query::Ready(0) {
            return Err("initial camera must be inside known air".into());
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_and_building_keep_their_world_coordinates_inside_the_flight_margin() -> Result<()> {
        let frame = Kind::Bars.build()?;
        assert_eq!(
            frame
                .world
                .snapshot()
                .voxel(WorldVoxel::new([506, 550, 482])?),
            Query::Ready(2)
        );
        let scene = Kind::Destruction.build()?;
        let snapshot = scene.world.snapshot();
        let anchor = WorldVoxel::new(destruction_window()?.anchor_cm())?;
        for dz in 0..THICKNESS {
            let cell = anchor.checked_offset([DRILL[0], DRILL[1], DRILL[2] + dz])?;
            assert_eq!(snapshot.voxel(cell), Query::Ready(BRICK));
        }
        assert_eq!(
            snapshot.voxel(anchor.checked_offset(CUT_MIN)?),
            Query::Ready(FRAME)
        );
        assert_eq!(
            snapshot.voxel(WorldVoxel::new(scene.window.anchor_cm())?),
            Query::Ready(0)
        );
        assert_eq!(components(&snapshot, false, false)?, [170_663_936]);
        Ok(())
    }

    #[test]
    fn the_two_plane_origins_differ_but_the_local_views_match() -> Result<()> {
        let near = Kind::Plane.build()?;
        let far = Kind::FarPlane.build()?;
        assert_ne!(near.window.anchor_cm(), far.window.anchor_cm());
        assert_eq!(near.eye, far.eye);
        assert_eq!(near.target, far.target);
        let center = plane::CENTER;
        for scene in [near, far] {
            let point = WorldVoxel::new(scene.window.anchor_cm())?.checked_offset([
                center[0],
                center[1] - 1,
                center[2],
            ])?;
            assert_eq!(scene.world.snapshot().voxel(point), Query::Ready(3));
        }
        Ok(())
    }
}
