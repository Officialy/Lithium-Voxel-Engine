//! Geometric and physical invariants of presentation-only channel refinement.

use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    refinement::{
        MAX_REFINED_SEGMENTS, MAX_REFINEMENT_BYTES, MAX_REFINEMENT_DEPTH, RefinedChannel,
        RefinedPointId, RefinementConfig, RefinementError,
    },
};

fn graph() -> ChannelGraph {
    let mut graph = ChannelGraph::new([-1_000_000, 17, 900], [0.0; 3], 7, 16).unwrap();
    graph
        .append(NodeId(0), [10.0, 0.0, 0.0], 108, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(NodeId(1), [10.0, 10.0, 0.0], 509, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(NodeId(1), [10.0, 0.0, 7.0], 130, LeaderPolarity::Negative)
        .unwrap();
    graph
        .append(NodeId(2), [5.0, 14.0, -3.0], 900, LeaderPolarity::Positive)
        .unwrap();
    graph
}

fn config(depth: u8) -> RefinementConfig {
    RefinementConfig {
        depth,
        seed: 0x1234_5678,
        ..Default::default()
    }
}

#[test]
fn endpoints_and_shared_junctions_preserve_graph_identity_and_coordinates() {
    let graph = graph();
    let original = graph.clone();
    let distances = graph.distances_from(NodeId(0)).unwrap();
    let refined = RefinedChannel::new(&graph, config(5)).unwrap();
    assert_eq!(refined.anchor_cm(), graph.anchor_cm());
    assert_eq!(refined.edges().len(), graph.nodes().len() - 1);
    for edge in refined.edges() {
        let points = &refined.points()[edge.point_range()];
        assert_eq!(Some(points), refined.points_for_edge(edge.child));
        for (point, id) in [
            (points.first().unwrap(), edge.parent),
            (points.last().unwrap(), edge.child),
        ] {
            let node = graph.node(id).unwrap();
            assert_eq!(point.id, RefinedPointId::Node(id));
            assert_eq!(point.position_m, node.position_m);
            assert_eq!(point.birth_time_us, node.birth_time_us);
            assert_eq!(point.physical_arclength_m, distances[id.index()]);
        }
        assert_eq!(points.first().unwrap().visual_arclength_m, 0.0);
        assert_eq!(
            points.last().unwrap().visual_arclength_m,
            edge.visual_length_m
        );
    }
    assert_eq!(graph, original);
    assert!(refined.points_for_edge(NodeId(0)).is_none());
    assert!(refined.points_for_edge(NodeId(999)).is_none());
}

#[test]
fn lod_keeps_every_old_dyadic_position_identity_and_physical_coordinate_exact() {
    let graph = graph();
    let fine = RefinedChannel::new(&graph, config(7)).unwrap();
    for depth in 0..=7 {
        let coarse = RefinedChannel::new(&graph, config(depth)).unwrap();
        let stride = 1usize << (7 - depth);
        for edge in coarse.edges() {
            let coarse_points = coarse.points_for_edge(edge.child).unwrap();
            let fine_points = fine.points_for_edge(edge.child).unwrap();
            for (i, old) in coarse_points.iter().enumerate() {
                let new = fine_points[i * stride];
                assert_eq!(old.id, new.id);
                assert_eq!(
                    old.position_m.map(f64::to_bits),
                    new.position_m.map(f64::to_bits)
                );
                assert_eq!(old.canonical_u.to_bits(), new.canonical_u.to_bits());
                assert_eq!(
                    old.physical_arclength_m.to_bits(),
                    new.physical_arclength_m.to_bits()
                );
                assert_eq!(old.birth_time_us, new.birth_time_us);
                if let RefinedPointId::Edge { numerator, .. } = old.id {
                    assert_eq!(numerator % 2, 1);
                }
            }
        }
    }
}

#[test]
fn graph_appends_leave_existing_edge_blocks_exactly_unchanged() {
    let mut graph = graph();
    let initial = RefinedChannel::new(&graph, config(5)).unwrap();
    graph
        .append(NodeId(3), [15.0, -9.0, 14.0], 400, LeaderPolarity::Negative)
        .unwrap();
    graph
        .append(NodeId(1), [12.0, -4.0, 0.0], 500, LeaderPolarity::Positive)
        .unwrap();
    let extended = RefinedChannel::new(&graph, config(5)).unwrap();
    assert_eq!(initial.edges(), &extended.edges()[..initial.edges().len()]);
    assert_eq!(
        initial.points(),
        &extended.points()[..initial.points().len()]
    );
}

#[test]
fn seeded_detail_changes_only_interior_presentation_coordinates() {
    let graph = graph();
    let first = RefinedChannel::new(&graph, config(5)).unwrap();
    assert_eq!(first, RefinedChannel::new(&graph, config(5)).unwrap());
    let second = RefinedChannel::new(
        &graph,
        RefinementConfig {
            seed: 99,
            ..config(5)
        },
    )
    .unwrap();
    assert!(
        first
            .points()
            .iter()
            .zip(second.points())
            .any(|(a, b)| a.position_m != b.position_m)
    );
    for (a, b) in first.points().iter().zip(second.points()) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.canonical_u, b.canonical_u);
        assert_eq!(a.physical_arclength_m, b.physical_arclength_m);
        assert_eq!(a.birth_time_us, b.birth_time_us);
        if matches!(a.id, RefinedPointId::Node(_)) {
            assert_eq!(a.position_m, b.position_m);
        }
    }
}

#[test]
fn canonical_birth_and_physical_coordinates_are_monotone() {
    let graph = graph();
    let refined = RefinedChannel::new(&graph, config(6)).unwrap();
    for edge in refined.edges() {
        for pair in refined.points_for_edge(edge.child).unwrap().windows(2) {
            assert!(pair[0].canonical_u < pair[1].canonical_u);
            assert!(pair[0].physical_arclength_m < pair[1].physical_arclength_m);
            assert!(pair[0].birth_time_us <= pair[1].birth_time_us);
            assert!(pair[0].visual_arclength_m <= pair[1].visual_arclength_m);
        }
    }
}

#[test]
fn integer_birth_interpolation_handles_the_full_u64_span() {
    let mut graph = ChannelGraph::new([0; 3], [0.0; 3], 5, 2).unwrap();
    graph
        .append(
            NodeId(0),
            [1.0, 0.0, 0.0],
            u64::MAX,
            LeaderPolarity::Positive,
        )
        .unwrap();
    let refined = RefinedChannel::new(&graph, config(5)).unwrap();
    for (i, point) in refined.points().iter().enumerate() {
        let expected = 5 + ((u128::from(u64::MAX - 5) * i as u128) / 32) as u64;
        assert_eq!(point.birth_time_us, expected);
    }
}

#[test]
fn presentation_subdivision_preserves_fixed_physical_measure() {
    let graph = graph();
    let mut physical = 0.0;
    for node in &graph.nodes()[1..] {
        physical += graph.edge_length_m(node.id).unwrap();
    }
    for depth in [0, 1, 4, 8] {
        let refined = RefinedChannel::new(&graph, config(depth)).unwrap();
        let measured: f64 = refined
            .edges()
            .iter()
            .map(|edge| {
                refined
                    .points_for_edge(edge.child)
                    .unwrap()
                    .windows(2)
                    .map(|pair| edge.macro_length_m * (pair[1].canonical_u - pair[0].canonical_u))
                    .sum::<f64>()
            })
            .sum();
        assert!((measured - physical).abs() <= physical * 1e-13);
    }
}

#[test]
fn zero_roughness_straight_edge_is_collinear_and_detail_stays_in_envelope() {
    let mut graph = ChannelGraph::new([0; 3], [0.0; 3], 0, 2).unwrap();
    graph
        .append(NodeId(0), [16.0, 0.0, 0.0], 32, LeaderPolarity::Positive)
        .unwrap();
    let plain = RefinedChannel::new(
        &graph,
        RefinementConfig {
            roughness: 0.0,
            ..config(6)
        },
    )
    .unwrap();
    for point in plain.points() {
        assert_eq!(point.position_m, [16.0 * point.canonical_u, 0.0, 0.0]);
    }
    let detailed = RefinedChannel::new(&graph, config(6)).unwrap();
    let envelope = detailed.edges()[0].detail_envelope_m;
    for point in detailed.points() {
        assert!((point.position_m[0] - 16.0 * point.canonical_u).abs() < 1e-13);
        assert!(point.position_m[1].hypot(point.position_m[2]) <= envelope);
    }
}

#[test]
fn exact_budget_is_admitted_and_one_less_is_rejected() {
    let graph = graph();
    let initial = RefinedChannel::new(&graph, config(4)).unwrap();
    let count = initial.segment_count();
    let bytes = initial.allocated_bytes();
    assert_eq!(count, (graph.nodes().len() - 1) * 16);
    let exact = RefinementConfig {
        max_segments: count,
        max_bytes: bytes,
        ..config(4)
    };
    assert_eq!(RefinedChannel::new(&graph, exact).unwrap(), initial);
    assert_eq!(
        RefinedChannel::new(
            &graph,
            RefinementConfig {
                max_segments: count - 1,
                ..exact
            }
        ),
        Err(RefinementError::SegmentBudget {
            required: count,
            limit: count - 1
        })
    );
    assert!(matches!(
        RefinedChannel::new(
            &graph,
            RefinementConfig {
                max_bytes: bytes - 1,
                ..exact
            }
        ),
        Err(RefinementError::ByteBudget { .. })
    ));
}

#[test]
fn invalid_shapes_and_hard_limits_are_rejected_before_generation() {
    let graph = graph();
    let base = config(3);
    for invalid in [
        RefinementConfig {
            depth: MAX_REFINEMENT_DEPTH + 1,
            ..base
        },
        RefinementConfig {
            roughness: f64::NAN,
            ..base
        },
        RefinementConfig {
            roughness: 0.251,
            ..base
        },
        RefinementConfig {
            roughness: -0.01,
            ..base
        },
        RefinementConfig { decay: 1.0, ..base },
        RefinementConfig {
            decay: f64::INFINITY,
            ..base
        },
        RefinementConfig {
            tangent_scale: 1.001,
            ..base
        },
        RefinementConfig {
            max_segments: 0,
            ..base
        },
        RefinementConfig {
            max_segments: MAX_REFINED_SEGMENTS + 1,
            ..base
        },
        RefinementConfig {
            max_bytes: 0,
            ..base
        },
        RefinementConfig {
            max_bytes: MAX_REFINEMENT_BYTES + 1,
            ..base
        },
    ] {
        assert_eq!(
            RefinedChannel::new(&graph, invalid),
            Err(RefinementError::InvalidConfig)
        );
    }
}

#[test]
fn root_only_and_tiny_axis_edges_are_valid_without_reciprocal_overflow() {
    let mut graph = ChannelGraph::new([1, 2, 3], [0.0; 3], 0, 2).unwrap();
    let empty = RefinedChannel::new(&graph, config(4)).unwrap();
    assert_eq!(empty.anchor_cm(), [1, 2, 3]);
    assert!(empty.points().is_empty() && empty.edges().is_empty());
    assert_eq!(empty.segment_count(), 0);
    graph
        .append(NodeId(0), [1e-320, 0.0, 0.0], 1, LeaderPolarity::Positive)
        .unwrap();
    let tiny = RefinedChannel::new(&graph, config(4)).unwrap();
    assert!(
        tiny.points()
            .iter()
            .all(|p| p.position_m.iter().all(|x| x.is_finite()))
    );
    assert_eq!(tiny.points().last().unwrap().position_m, [1e-320, 0.0, 0.0]);
}

#[test]
fn u_turns_are_finite_but_overflowing_physical_path_is_rejected() {
    let mut graph = ChannelGraph::new([0; 3], [0.0; 3], 0, 3).unwrap();
    graph
        .append(NodeId(0), [1.0, 1e-15, 0.0], 1, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(NodeId(1), [0.0, 0.0, 0.0], 2, LeaderPolarity::Positive)
        .unwrap();
    let refined = RefinedChannel::new(&graph, config(5)).unwrap();
    assert!(
        refined
            .points()
            .iter()
            .all(|p| p.position_m.iter().all(|x| x.is_finite()))
    );
    let mut huge = ChannelGraph::new([0; 3], [0.0; 3], 0, 3).unwrap();
    huge.append(NodeId(0), [1e308, 0.0, 0.0], 1, LeaderPolarity::Positive)
        .unwrap();
    huge.append(NodeId(1), [0.0; 3], 2, LeaderPolarity::Positive)
        .unwrap();
    assert_eq!(
        RefinedChannel::new(&huge, config(0)),
        Err(RefinementError::NonFiniteGeometry)
    );
}
