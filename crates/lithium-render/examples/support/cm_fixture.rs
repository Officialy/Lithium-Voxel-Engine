//! Checked centimetre fixture shared by the previews and interactive viewer.

use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{CellBox, Query, TreeLimits, TreeSnapshot, TreeWorld};
use std::error::Error;

/// Example-boundary errors retain their concrete source messages.
pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error>>;

// X position, exact width in centimetres, fixture-only material ID.
const SPINDLES: [(i64, i64, u8); 3] = [(506, 1, 2), (540, 2, 3), (578, 4, 4)];

fn fill(world: &mut TreeWorld, min: [i64; 3], max: [i64; 3], material: u8) -> Result<()> {
    world.fill_box(
        world.snapshot().revision(),
        CellBox::new(min, max)?,
        material,
        500_000,
    )?;
    Ok(())
}

/// Fill or clear one spindle using the same extents as the checked fixture.
pub(super) fn set_spindle(world: &mut TreeWorld, index: usize, present: bool) -> Result<()> {
    let &(x, width, material) = SPINDLES.get(index).ok_or("no such fixture spindle")?;
    fill(
        world,
        [x, 492, 480],
        [x + width, 628, 484],
        if present { material } else { 0 },
    )
}

/// Return the checked world and its view before any roots were materialized.
pub(super) fn checked_world() -> Result<(TreeWorld, TreeSnapshot)> {
    let mut world = TreeWorld::new(
        RegistryKey([0x53; 32]),
        TreeLimits {
            leaf_bytes: 32 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 8,
            edits: 2048,
        },
    );
    let unknown = world.snapshot();
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                world.fill_region(world.snapshot().revision(), RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    fill(&mut world, [480; 3], [640; 3], 1)?;
    // Three through-windows leave a 160 cm cubic frame with 12 cm beams.
    for (min, max) in [
        ([492, 492, 480], [628, 628, 640]),
        ([480, 492, 492], [640, 628, 628]),
        ([492, 480, 492], [628, 640, 628]),
    ] {
        fill(&mut world, min, max, 0)?;
    }
    for index in 0..SPINDLES.len() {
        set_spindle(&mut world, index, true)?;
    }
    fill(&mut world, [460, 472, 460], [660, 480, 660], 5)?;
    let snapshot = world.snapshot();
    verify_geometry(&snapshot)?;
    Ok((world, unknown))
}

fn verify_geometry(snapshot: &TreeSnapshot) -> Result<()> {
    for (x, width, material) in SPINDLES {
        let bounds = CellBox::new([x, 492, 480], [x + width, 628, 484])?;
        let expected = width as u128 * 136 * 4;
        if snapshot.present_count(bounds, 100_000) != Query::Ready(expected)
            || snapshot.voxel(WorldVoxel::new([x, 550, 482])?) != Query::Ready(material)
        {
            return Err(format!("CPU geometry check failed for the {width} cm spindle").into());
        }
    }
    for x in [505, 507] {
        if snapshot.voxel(WorldVoxel::new([x, 550, 482])?) != Query::Ready(0) {
            return Err("the one-centimetre spindle must have air immediately beside it".into());
        }
    }
    let ray = ExactRay::segment(
        RayOrigin::new(WorldVoxel::new([504, 550, 482])?, [0.5; 3])?,
        [8.0, 0.0, 0.0],
    )?;
    match snapshot.raycast(&ray, 2048) {
        Query::Ready(Some(hit)) if hit.cell.cm() == [506, 550, 482] && hit.material == 2 => {}
        result => return Err(format!("CPU one-centimetre ray check failed: {result:?}").into()),
    }
    Ok(())
}
