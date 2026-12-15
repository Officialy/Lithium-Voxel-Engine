use super::*;
use lithium_atmosphere::lightning::{
    graph::NodeId,
    laboratory::{GroundedConfig, GroundedDischarge},
};
use lithium_core::{
    centimetres::RegionKey,
    cm_tree::{CellBox, TreeLimits, TreeWorld},
};

fn world(known: bool) -> TreeWorld {
    let mut world = TreeWorld::new(
        RegistryKey([0x74; 32]),
        TreeLimits {
            leaf_bytes: 4 << 20,
            leaf_entries: 8192,
            branches: 8192,
            regions: 4,
            edits: 8192,
        },
    );
    if known {
        for z in -1..1 {
            for x in -1..1 {
                world
                    .fill_region(
                        world.snapshot().revision(),
                        RegionKey::new([x, 0, z]).unwrap(),
                        0,
                    )
                    .unwrap();
            }
        }
        world
            .fill_box(
                world.snapshot().revision(),
                CellBox::new([-400, 0, -400], [400, 12, 400]).unwrap(),
                1,
                1_000_000,
            )
            .unwrap();
    }
    world
}

fn segment(from_m: [f64; 3], to_m: [f64; 3], target: Option<f64>) -> CandidateSegment {
    CandidateSegment {
        anchor_cm: [0; 3],
        parent: NodeId(0),
        from_cell: [1, 1, 1],
        to_cell: [1, 0, 1],
        from_m,
        to_m,
        attachment_potential_v: target,
    }
}

#[test]
fn exact_contact_is_separate_from_the_field_sample_and_unknown_is_refused() {
    let world = world(true);
    let snapshot = world.snapshot();
    let mut profile = ElectricalProfile::new(snapshot.registry()).unwrap();
    profile
        .set(1, ElectricalMaterial::Grounded { potential_v: 0.0 })
        .unwrap();
    let mut query =
        ElectricalConstraint::new(1, &snapshot, &profile, ElectricalBudget::default()).unwrap();
    let candidate = segment([0.25, 0.4125, 0.25], [0.25, 0.10, 0.25], Some(0.0));
    let SegmentDecision::Contact(contact) = query.classify(&candidate).unwrap() else {
        panic!("no contact");
    };
    assert_eq!(contact.position_m, [0.25, 0.12, 0.25]);
    assert_ne!(contact.position_m, candidate.to_m);
    let receipt = query.contact(contact.contact_id).unwrap();
    assert_eq!(receipt.cell_cm, [25, 11, 25]);
    assert_eq!(receipt.entry_faces, [0, 1, 0]);
    assert_eq!(
        query
            .classify(&segment(candidate.from_m, candidate.to_m, None))
            .unwrap(),
        SegmentDecision::Blocked
    );
    let missing = super::tests::world(false).snapshot();
    let mut missing_query =
        ElectricalConstraint::new(2, &missing, &profile, ElectricalBudget::default()).unwrap();
    assert_eq!(
        missing_query.classify(&candidate),
        Err(ConstraintFailure::Unavailable)
    );
}

#[test]
fn diagonal_crossing_cannot_tunnel_and_unmapped_or_exhausted_work_refuses() {
    let mut world = world(true);
    // Both endpoints are clear; this one-centimetre voxel lies in the diagonal interior.
    world
        .fill_box(
            world.snapshot().revision(),
            CellBox::new([50, 50, 50], [51, 51, 51]).unwrap(),
            2,
            100_000,
        )
        .unwrap();
    let snapshot = world.snapshot();
    let mut profile = ElectricalProfile::new(snapshot.registry()).unwrap();
    let candidate = segment([0.4, 0.4, 0.4], [0.7, 0.7, 0.7], None);
    let mut unmapped =
        ElectricalConstraint::new(1, &snapshot, &profile, ElectricalBudget::default()).unwrap();
    assert_eq!(
        unmapped.classify(&candidate),
        Err(ConstraintFailure::UnboundMaterial)
    );
    profile.set(2, ElectricalMaterial::Insulator).unwrap();
    let mut query =
        ElectricalConstraint::new(1, &snapshot, &profile, ElectricalBudget::default()).unwrap();
    assert_eq!(
        query.classify(&candidate).unwrap(),
        SegmentDecision::Blocked
    );
    let mut limited = ElectricalConstraint::new(
        1,
        &snapshot,
        &profile,
        ElectricalBudget {
            total_probes: 0,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        limited.classify(&candidate),
        Err(ConstraintFailure::BudgetExhausted)
    );
}

#[test]
fn grounded_voxel_fixture_publishes_only_converged_contact_rooted_pulse() {
    let world = world(true);
    let snapshot = world.snapshot();
    let mut profile = ElectricalProfile::new(snapshot.registry()).unwrap();
    profile
        .set(1, ElectricalMaterial::Grounded { potential_v: 0.0 })
        .unwrap();
    let mut query =
        ElectricalConstraint::new(1, &snapshot, &profile, ElectricalBudget::default()).unwrap();
    let discharge = GroundedDischarge::generate(GroundedConfig::centimetre(7), &mut query).unwrap();
    assert!(discharge.final_field().converged);
    let attachment = discharge.attachment();
    let exact = query.contact(attachment.contact.contact_id).unwrap();
    assert_eq!(attachment.contact.position_m, exact.position_m);
    assert_eq!(exact.position_m[1], 0.12);
    assert_eq!(exact.entry_faces[1], 1);
    assert_eq!(
        discharge.graph().nodes()[attachment.node.0 as usize].position_m,
        exact.position_m
    );
    // The pulse API itself refuses publication for non-converged attachment.
    let _pulse = discharge.pulse(30_000.0).unwrap();
    eprintln!(
        "voxel attachment={attachment:?}; work={:?}; final={:?}",
        query.work(),
        discharge.final_field()
    );
}
