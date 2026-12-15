use super::*;
use crate::lightning::field::FieldConfig;

pub(super) fn field(size: usize) -> FieldGrid {
    FieldGrid::new(FieldConfig {
        dimensions: [size; 3],
        spacing_m: 1.0,
        origin_m: [0.0; 3],
        permittivity_f_per_m: 1.0,
        max_cells: size * size * size,
    })
    .unwrap()
}

pub(super) fn config(size: usize) -> GrowthConfig {
    GrowthConfig {
        seed_cell: [size / 2; 3],
        random_seed: 41,
        anchor_cm: [-100_000, 200_000, 0],
        max_nodes: 24,
        exponent: 2.0,
        threshold_v_per_m: 0.0,
        reference_field_v_per_m: 1.0,
        seed_time_us: 500,
        step_time_us: 20,
        solve: SolveConfig {
            max_iterations: 2_000,
            tolerance_v: 1e-7,
        },
        conductor: ConductorMode::FixedPotential {
            potential_v: 1.0,
            polarity: LeaderPolarity::Positive,
        },
        attachment_cells: Vec::new(),
    }
}

pub(super) fn linear_field(size: usize) -> FieldGrid {
    let mut field = field(size);
    for z in 0..size {
        for y in 0..size {
            for x in 0..size {
                if [x, y, z].iter().any(|&c| c == 0 || c == size - 1) {
                    field
                        .set_boundary([x, y, z], Boundary::FixedPotential(y as f64))
                        .unwrap();
                }
            }
        }
    }
    field
}

#[test]
fn same_seed_produces_the_same_persistent_branched_tree() {
    let mut first = SequentialGrowth::new(field(9), config(9)).unwrap();
    let mut second = SequentialGrowth::new(field(9), config(9)).unwrap();
    assert_eq!(first.run().unwrap(), GrowthStop::NodeBudget);
    assert_eq!(second.run().unwrap(), GrowthStop::NodeBudget);
    assert_eq!(first.graph(), second.graph());
    assert_eq!(first.graph().nodes().len(), 24);
    assert_eq!(first.last_solve_node_count(), Some(23));
    let mut children = [0; 24];
    for node in first.graph().nodes().iter().skip(1) {
        let parent = node.parent.unwrap();
        assert!(parent.index() < node.id.index());
        children[parent.index()] += 1;
        assert_eq!(first.graph().edge_length_m(node.id).unwrap(), 1.0);
        assert_eq!(node.birth_time_us, 500 + node.id.0 as u64 * 20);
    }
    assert!(children.iter().any(|&n| n > 1));
    let snapshot = first.graph().clone();
    assert_eq!(
        first.step().unwrap(),
        GrowthStep::Stopped(GrowthStop::NodeBudget)
    );
    assert_eq!(first.graph(), &snapshot);
    assert!(first.solve_current_field().unwrap().converged);
    assert_eq!(first.last_solve_node_count(), Some(24));
    assert_eq!(first.stopped(), Some(&GrowthStop::NodeBudget));
    assert_eq!(first.graph(), &snapshot);
    assert!(first.allocated_bytes() >= first.field().allocated_bytes());
}

#[test]
fn axial_graph_matches_the_frozen_r07_reference() {
    // Captured by compiling the unmodified 602ab6e growth implementation in an
    // isolated crate. This checks legacy topology, rather than comparing two
    // entry points which now happen to share the new implementation.
    let expected = [
        (None, [4, 4, 4]),
        (Some(0), [3, 4, 4]),
        (Some(1), [2, 4, 4]),
        (Some(0), [4, 3, 4]),
        (Some(2), [2, 4, 3]),
        (Some(4), [2, 4, 2]),
        (Some(4), [2, 3, 3]),
        (Some(5), [2, 5, 2]),
        (Some(0), [4, 4, 5]),
        (Some(6), [1, 3, 3]),
        (Some(2), [2, 4, 5]),
        (Some(3), [4, 2, 4]),
        (Some(10), [1, 4, 5]),
        (Some(5), [1, 4, 2]),
        (Some(6), [2, 2, 3]),
        (Some(12), [1, 3, 5]),
        (Some(2), [2, 5, 4]),
        (Some(7), [2, 6, 2]),
        (Some(14), [2, 2, 2]),
        (Some(11), [3, 2, 4]),
        (Some(17), [3, 6, 2]),
        (Some(20), [4, 6, 2]),
        (Some(7), [2, 5, 1]),
        (Some(13), [1, 4, 1]),
    ];
    let mut growth = SequentialGrowth::new(field(9), config(9)).unwrap();
    assert_eq!(growth.run().unwrap(), GrowthStop::NodeBudget);
    for (node, (parent, cell)) in growth.graph().nodes().iter().zip(expected) {
        assert_eq!(node.parent, parent.map(NodeId));
        assert_eq!(node.position_m, cell.map(f64::from));
        assert_eq!(node.birth_time_us, 500 + 20 * u64::from(node.id.0));
    }
    let report = growth.solve_current_field().unwrap();
    assert_eq!(report.iterations, 91);
    assert!((report.residual_v - 9.207_827_059_154_461e-8).abs() < 1e-18);
}

#[test]
fn polarity_selects_opposite_directions_in_the_same_linear_field() {
    for (polarity, expected_y) in [
        (LeaderPolarity::Positive, 3.0),
        (LeaderPolarity::Negative, 5.0),
    ] {
        let mut settings = config(9);
        settings.max_nodes = 2;
        settings.threshold_v_per_m = 0.5;
        settings.conductor = ConductorMode::FixedPotential {
            potential_v: 4.0,
            polarity,
        };
        let mut growth = SequentialGrowth::new(linear_field(9), settings).unwrap();
        assert_eq!(growth.step().unwrap(), GrowthStep::Added(NodeId(1)));
        assert_eq!(growth.graph().nodes()[1].position_m, [4.0, expected_y, 4.0]);
        assert_eq!(growth.graph().nodes()[1].polarity, Some(polarity));
    }
}

#[test]
fn zero_field_stalls_without_fabricated_growth() {
    let mut settings = config(7);
    settings.conductor = ConductorMode::FloatingBidirectional { charge_c: 0.0 };
    let mut growth = SequentialGrowth::new(field(7), settings).unwrap();
    assert_eq!(growth.run().unwrap(), GrowthStop::Stalled);
    assert_eq!(growth.graph().nodes().len(), 1);
    assert_eq!(growth.last_solve().unwrap().floating_charge_c, Some(0.0));
}

#[test]
fn unconverged_field_is_reported_before_selecting_a_branch() {
    let mut settings = config(9);
    settings.solve.max_iterations = 1;
    settings.solve.tolerance_v = 1e-12;
    let mut growth = SequentialGrowth::new(field(9), settings).unwrap();
    assert!(matches!(
        growth.run().unwrap(),
        GrowthStop::FieldNotConverged { iterations: 1, .. }
    ));
    assert_eq!(growth.graph().nodes().len(), 1);
}

#[test]
fn floating_seed_starts_both_polarities_with_one_conductor_potential() {
    let mut settings = config(9);
    settings.max_nodes = 30;
    settings.threshold_v_per_m = 0.1;
    settings.conductor = ConductorMode::FloatingBidirectional { charge_c: 0.0 };
    let mut growth = SequentialGrowth::new(linear_field(9), settings).unwrap();
    assert_eq!(growth.run().unwrap(), GrowthStop::NodeBudget);
    let nodes = growth.graph().nodes();
    assert!(
        nodes
            .iter()
            .any(|n| n.polarity == Some(LeaderPolarity::Positive))
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.polarity == Some(LeaderPolarity::Negative))
    );
    let report = growth.last_solve().unwrap();
    assert!(report.converged);
    assert!(report.floating_charge_c.unwrap().abs() < 1e-9);
    let root_potential = growth.field().potential_v([4; 3]).unwrap();
    // The most recent addition is marked floating and solved on the next step;
    // inspect the already-solved earlier nodes rather than assume a fresh solve.
    for node in nodes.iter().take(nodes.len() - 1) {
        let cell = node.position_m.map(|v| v as usize);
        assert!((growth.field().potential_v(cell).unwrap() - root_potential).abs() < 1e-12);
    }
}

#[test]
fn explicitly_admitted_ground_attachment_changes_conductor_boundary() {
    let mut field = field(3);
    for z in 0..3 {
        for y in 0..3 {
            for x in 0..3 {
                if [x, y, z].iter().any(|&c| c == 0 || c == 2) {
                    field
                        .set_boundary([x, y, z], Boundary::FixedPotential(1.0))
                        .unwrap();
                }
            }
        }
    }
    field
        .set_boundary([1, 0, 1], Boundary::FixedPotential(0.0))
        .unwrap();
    let mut settings = config(3);
    settings.max_nodes = 2;
    settings.attachment_cells = vec![[1, 0, 1]];
    let mut growth = SequentialGrowth::new(field, settings).unwrap();
    let reason = GrowthStop::Attached {
        node: NodeId(1),
        cell: [1, 0, 1],
        potential_v: 0.0,
    };
    assert_eq!(growth.run().unwrap(), reason);
    assert_eq!(
        growth.field().boundary([1; 3]).unwrap(),
        Boundary::FixedPotential(0.0)
    );
    assert_eq!(
        growth.graph().distances_from(NodeId(1)).unwrap(),
        [1.0, 0.0]
    );
    assert!(growth.last_solve().unwrap().converged);
    assert_eq!(growth.last_solve_node_count(), Some(2));
}

#[test]
fn an_unadmitted_boundary_is_not_invented_as_a_ground_impact() {
    let mut settings = config(3);
    settings.max_nodes = 2;
    let mut growth = SequentialGrowth::new(field(3), settings).unwrap();
    assert_eq!(growth.run().unwrap(), GrowthStop::BoundaryLimited);
    assert_eq!(growth.graph().nodes().len(), 1);
}

#[test]
fn prescribed_channel_ownership_clears_an_unused_floating_charge_request() {
    let mut field = field(7);
    field.set_floating_charge_c(18.0).unwrap();
    let mut settings = config(7);
    settings.max_nodes = 2;
    let mut growth = SequentialGrowth::new(field, settings).unwrap();
    assert_eq!(growth.step().unwrap(), GrowthStep::Added(NodeId(1)));
    assert_eq!(growth.last_solve().unwrap().floating_potential_v, None);
}

#[test]
fn large_dimensionless_weights_remain_finite_after_log_normalization() {
    let mut settings = config(7);
    settings.max_nodes = 2;
    settings.exponent = 64.0;
    settings.reference_field_v_per_m = 1e-300;
    let mut growth = SequentialGrowth::new(field(7), settings).unwrap();
    assert_eq!(growth.step().unwrap(), GrowthStep::Added(NodeId(1)));
}

#[test]
fn invalid_controls_targets_and_time_overflow_are_rejected() {
    let mut bad_exponent = config(7);
    bad_exponent.exponent = f64::NAN;
    let mut bad_time = config(7);
    bad_time.seed_time_us = u64::MAX;
    let mut bad_target = config(7);
    bad_target.attachment_cells = vec![[2; 3]];
    let mut bad_seed = config(7);
    bad_seed.seed_cell = [0; 3];
    for settings in [bad_exponent, bad_time, bad_target, bad_seed] {
        assert!(matches!(
            SequentialGrowth::new(field(7), settings),
            Err(GrowthError::InvalidConfig(_))
        ));
    }
}
