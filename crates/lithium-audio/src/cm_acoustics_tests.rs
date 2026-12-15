use super::*;
use lithium_core::cm_tree::{CellBox, TreeLimits, TreeWorld};

const REGISTRY: RegistryKey = RegistryKey([3; 32]);

fn world(anchor: [i64; 3]) -> TreeWorld {
    let mut world = TreeWorld::new(
        REGISTRY,
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 4096,
            branches: 4096,
            regions: 64,
            edits: 4096,
        },
    );
    world
        .fill_region(0, WorldVoxel::new(anchor).unwrap().split().0, 0)
        .unwrap();
    let min = [anchor[0] + 200, anchor[1], anchor[2]];
    let max = [anchor[0] + 300, anchor[1] + 512, anchor[2] + 512];
    world
        .fill_box(
            world.snapshot().revision(),
            CellBox::new(min, max).unwrap(),
            5,
            65_536,
        )
        .unwrap();
    world
}

fn point(anchor: [i64; 3], position: [f64; 3]) -> CmAcousticPoint {
    CmAcousticPoint::from_local_metres(anchor, position).unwrap()
}

fn table() -> CmAcousticTable {
    let mut table = CmAcousticTable::new(REGISTRY);
    table.set_material(5, [0.25, 0.125, 0.0625]).unwrap();
    table
}

#[test]
fn known_wall_uses_actual_centimetre_thickness_and_material_bands() {
    let world = world([0; 3]);
    let snapshot = world.snapshot();
    let table = table();
    let query = CmAcousticQuery::new(44, &snapshot, &table).unwrap();
    let path = query
        .trace(
            point([0; 3], [1.0, 0.1, 0.1]),
            point([0; 3], [4.0, 0.1, 0.1]),
            &mut CmAcousticBudget::new(1, 4096, 4096).unwrap(),
        )
        .unwrap();
    assert_eq!(path.distance_m, 3.0);
    for (actual, expected) in path.transmission.into_iter().zip([0.25, 0.125, 0.0625]) {
        assert!((actual - expected).abs() < 1e-14);
    }
    assert_eq!(path.identity.scene_id, 44);
    assert_eq!(path.identity.registry, REGISTRY);
    assert_eq!(path.identity.snapshot_revision, snapshot.revision());
    assert_eq!(path.transfer.pressure_gain, 0.25);
    assert!(path.transfer.lowpass_hz.unwrap() < 1100.0);
}

#[test]
fn retained_query_pins_complete_geometry_and_profile_after_sources_change_or_drop() {
    let (scene, identity) = {
        let mut world = world([0; 3]);
        let snapshot = world.snapshot();
        let mut table = table();
        let scene = CmAcousticQuery::new(44, &snapshot, &table)
            .unwrap()
            .retain();
        let identity = scene.identity();
        table.set_material(5, [1.0; 3]).unwrap();
        world
            .fill_region(snapshot.revision(), RegionKey::new([0; 3]).unwrap(), 0)
            .unwrap();
        assert_ne!(identity.snapshot_revision, world.snapshot().revision());
        assert_ne!(identity.profile_revision, table.profile_revision());
        (scene, identity)
    };
    let path = scene
        .query()
        .trace(
            point([0; 3], [1.0, 0.1, 0.1]),
            point([0; 3], [4.0, 0.1, 0.1]),
            &mut CmAcousticBudget::new(1, 4096, 4096).unwrap(),
        )
        .unwrap();
    assert_eq!(path.identity, identity);
    assert_eq!(path.transfer.pressure_gain, 0.25);
}

#[test]
fn known_air_preserves_dry_source_and_missing_after_wall_remains_pending() {
    let world = world([0; 3]);
    let snapshot = world.snapshot();
    let table = table();
    let query = CmAcousticQuery::new(44, &snapshot, &table).unwrap();
    let mut budget = CmAcousticBudget::new(2, 8192, 4096).unwrap();
    let listener = point([0; 3], [1.0, 0.1, 0.1]);
    let open = query
        .trace(listener, point([0; 3], [1.5, 0.1, 0.1]), &mut budget)
        .unwrap();
    assert_eq!(open.transmission, [1.0; 3]);
    assert_eq!(open.transfer, PathTransfer::default());
    assert_eq!(
        query.trace(listener, point([0; 3], [7.0, 0.1, 0.1]), &mut budget),
        Err(CmAcousticUnavailable::Pending(
            RegionKey::new([1, 0, 0]).unwrap()
        ))
    );
    assert_eq!(budget.paths_used(), 2);
    assert!(budget.probes_charged() >= 4096 && budget.probes_charged() <= 8192);
}

#[test]
fn world_and_profile_revisions_pin_results_and_unmapped_ids_are_explicit() {
    let mut world = world([0; 3]);
    let old_snapshot = world.snapshot();
    let mut table = CmAcousticTable::new(REGISTRY);
    let listener = point([0; 3], [1.0, 0.1, 0.1]);
    let source = point([0; 3], [4.0, 0.1, 0.1]);
    assert_eq!(
        CmAcousticQuery::new(1, &old_snapshot, &table)
            .unwrap()
            .trace(
                listener,
                source,
                &mut CmAcousticBudget::new(1, 4096, 4096).unwrap()
            ),
        Err(CmAcousticUnavailable::UnmappedMaterial(5))
    );
    table.set_material(5, [0.5; 3]).unwrap();
    let old = CmAcousticQuery::new(1, &old_snapshot, &table)
        .unwrap()
        .trace(
            listener,
            source,
            &mut CmAcousticBudget::new(1, 4096, 4096).unwrap(),
        )
        .unwrap();
    world
        .fill_region(old_snapshot.revision(), RegionKey::new([0; 3]).unwrap(), 0)
        .unwrap();
    table.set_material(5, [0.25; 3]).unwrap();
    let new_snapshot = world.snapshot();
    let new = CmAcousticQuery::new(1, &new_snapshot, &table)
        .unwrap()
        .trace(
            listener,
            source,
            &mut CmAcousticBudget::new(1, 4096, 4096).unwrap(),
        )
        .unwrap();
    assert_ne!(
        old.identity.snapshot_revision,
        new.identity.snapshot_revision
    );
    assert_ne!(old.identity.profile_revision, new.identity.profile_revision);
    assert_eq!(old.transfer.pressure_gain, 0.5);
    assert_eq!(new.transfer, PathTransfer::default());
    assert!(matches!(
        CmAcousticQuery::new(
            1,
            &new_snapshot,
            &CmAcousticTable::new(RegistryKey([4; 32]))
        ),
        Err(CmAcousticError::RegistryMismatch)
    ));
}

#[test]
fn far_and_negative_anchors_preserve_query_results_and_subcell_positions() {
    let mut results = Vec::new();
    for anchor in [[0; 3], [10_240_000_000, 0, 0], [-10_240_000_000, 0, 0]] {
        let world = world(anchor);
        let snapshot = world.snapshot();
        let table = table();
        let source = point(anchor, [4.0025, 0.1, 0.1]);
        let listener = point(anchor, [1.0025, 0.1, 0.1]);
        assert_eq!(source.fraction_q12()[0], 1024);
        assert!((source.relative_metres(anchor).unwrap()[0] - 4.0025).abs() < 1e-15);
        let path = CmAcousticQuery::new(44, &snapshot, &table)
            .unwrap()
            .trace(
                listener,
                source,
                &mut CmAcousticBudget::new(1, 4096, 4096).unwrap(),
            )
            .unwrap();
        results.push((path.distance_m, path.transmission, path.tree_probes));
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
    let negative = point([0; 3], [-0.0025, 0.0, 0.0]);
    assert_eq!(negative.cell().cm()[0], -1);
    assert_eq!(negative.fraction_q12()[0], 3072);
}

#[test]
fn zero_or_exhausted_query_work_is_never_open_for_a_positive_segment() {
    let world = world([0; 3]);
    let snapshot = world.snapshot();
    let table = table();
    let query = CmAcousticQuery::new(44, &snapshot, &table).unwrap();
    let listener = point([0; 3], [1.0, 0.1, 0.1]);
    let source = point([0; 3], [4.0, 0.1, 0.1]);
    for mut budget in [
        CmAcousticBudget::new(0, 4096, 4096).unwrap(),
        CmAcousticBudget::new(1, 0, 0).unwrap(),
        CmAcousticBudget::new(1, 1, 1).unwrap(),
    ] {
        assert_eq!(
            query.trace(listener, source, &mut budget),
            Err(CmAcousticUnavailable::BudgetExceeded)
        );
        assert!(budget.probes_charged() <= 1);
    }
    let mut budget = CmAcousticBudget::new(1, 4096, 4096).unwrap();
    query.trace(listener, source, &mut budget).unwrap();
    assert_eq!(
        query.trace(listener, source, &mut budget),
        Err(CmAcousticUnavailable::BudgetExceeded)
    );
}

#[test]
fn named_pack_binding_validates_bands_and_zero_transmission_stays_finite() {
    let sounds = SoundTable::from_toml("[material.wall]\ntransmission = [0.0, 0.0, 0.0]").unwrap();
    let mut table = CmAcousticTable::new(REGISTRY);
    table.bind_named(5, "wall", &sounds).unwrap();
    let revision = table.profile_revision();
    table.bind_named(5, "wall", &sounds).unwrap();
    assert_eq!(table.profile_revision(), revision);
    assert_eq!(
        table.set_material(6, [0.1, 0.2, 0.3]),
        Err(CmAcousticError::Transmission)
    );
    assert_eq!(
        table.set_material(0, [0.0; 3]),
        Err(CmAcousticError::AirMaterial)
    );
    let world = world([0; 3]);
    let snapshot = world.snapshot();
    let path = CmAcousticQuery::new(44, &snapshot, &table)
        .unwrap()
        .trace(
            point([0; 3], [1.0, 0.1, 0.1]),
            point([0; 3], [4.0, 0.1, 0.1]),
            &mut CmAcousticBudget::new(1, 4096, 4096).unwrap(),
        )
        .unwrap();
    assert_eq!(path.transmission, [0.0; 3]);
    assert_eq!(path.transfer.pressure_gain, 0.0);
    assert_eq!(path.transfer.lowpass_hz, Some(80.0));
}

#[test]
fn invalid_coordinates_and_budget_settings_fail_before_traversal() {
    assert!(matches!(
        CmAcousticPoint::from_local_metres([0; 3], [f64::NAN, 0.0, 0.0]),
        Err(CmAcousticError::Coordinate)
    ));
    assert!(matches!(
        CmAcousticPoint::from_local_metres([0; 3], [30_001.0, 0.0, 0.0]),
        Err(CmAcousticError::Coordinate)
    ));
    assert!(matches!(
        CmAcousticPoint::new(WorldVoxel::ZERO, [4096, 0, 0]),
        Err(CmAcousticError::Coordinate)
    ));
    assert!(matches!(
        CmAcousticBudget::new(65, 1, 1),
        Err(CmAcousticError::Budget)
    ));
}
