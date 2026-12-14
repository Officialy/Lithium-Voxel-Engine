//! Finite known centimetre geometry matching the GPU lightning laboratory.

use std::error::Error;

use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{CellBox, TreeLimits, TreeSnapshot, TreeWorld},
};

use lithium_audio::cm_acoustics::CmAcousticTable;

pub(super) type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub(super) fn snapshot(wall: bool) -> Result<TreeSnapshot> {
    let mut world = TreeWorld::new(
        RegistryKey([0x74; 32]),
        TreeLimits {
            leaf_bytes: 32 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 8,
            edits: 65_536,
        },
    );
    for z in -1..1 {
        for y in 0..2 {
            for x in -1..1 {
                world.fill_region(world.snapshot().revision(), RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    for (min, max, id) in [
        ([-500, 0, -500], [500, 12, 500], 1),
        ([-100, 12, -100], [-88, 220, 100], 2),
        ([88, 12, -100], [100, 220, 100], 2),
        ([-100, 208, -100], [100, 220, 100], 2),
        ([-50, 12, -100], [-48, 208, -96], 3),
        ([0, 12, -100], [1, 208, -96], 3),
        ([48, 12, -100], [52, 208, -96], 3),
    ] {
        world.fill_box(
            world.snapshot().revision(),
            CellBox::new(min, max)?,
            id,
            1_000_000,
        )?;
    }
    if wall {
        world.fill_box(
            world.snapshot().revision(),
            CellBox::new([-250, 0, -220], [250, 650, -180])?,
            4,
            1_000_000,
        )?;
    }
    Ok(world.snapshot())
}

pub(super) fn table(snapshot: &TreeSnapshot) -> Result<CmAcousticTable> {
    let mut table = CmAcousticTable::new(snapshot.registry());
    for (id, transmission) in [
        (1, [0.08, 0.002, 0.00005]),
        (2, [0.15, 0.02, 0.003]),
        (3, [0.4, 0.2, 0.08]),
        (4, [0.08, 0.002, 0.00005]),
    ] {
        table.set_material(id, transmission)?;
    }
    Ok(table)
}
