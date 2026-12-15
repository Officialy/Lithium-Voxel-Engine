use super::tests::{config, field};
use super::*;

fn uniform_field(direction: [i32; 3]) -> (FieldGrid, GrowthConfig) {
    let mut grid = field(7);
    let norm = direction
        .iter()
        .map(|&v| f64::from(v * v))
        .sum::<f64>()
        .sqrt();
    // E = -grad(V), with unit |E| and a zero-potential seed at the centre.
    let gradient = direction.map(|v| -f64::from(v) / norm);
    for z in 0..7 {
        for y in 0..7 {
            for x in 0..7 {
                let cell = [x, y, z];
                if cell.iter().any(|&c| c == 0 || c == 6) {
                    let v = (0..3)
                        .map(|axis| gradient[axis] * (cell[axis] as f64 - 3.0))
                        .sum();
                    grid.set_boundary(cell, Boundary::FixedPotential(v))
                        .unwrap();
                }
            }
        }
    }
    let mut settings = config(7);
    settings.max_nodes = 2;
    settings.threshold_v_per_m = 0.9;
    settings.conductor = ConductorMode::FixedPotential {
        potential_v: 0.0,
        polarity: LeaderPolarity::Positive,
    };
    (grid, settings)
}

#[test]
fn cubic_enumeration_is_stable_complete_and_symmetric() {
    let axial: Vec<_> = CandidateNeighborhood::Axial6
        .neighbors([2; 3], [5; 3])
        .collect();
    let cubic: Vec<_> = CandidateNeighborhood::Cubic26
        .neighbors([2; 3], [5; 3])
        .collect();
    assert_eq!(
        axial,
        vec![
            ([1, 2, 2], 1.0),
            ([3, 2, 2], 1.0),
            ([2, 1, 2], 1.0),
            ([2, 3, 2], 1.0),
            ([2, 2, 1], 1.0),
            ([2, 2, 3], 1.0)
        ]
    );
    assert_eq!(&cubic[..6], axial.as_slice());
    assert_eq!(cubic.len(), 26);
    let mut centroid = [0_i32; 3];
    let mut length_counts = [0; 3];
    for (index, &(cell, length)) in cubic.iter().enumerate() {
        assert!(!cubic[..index].iter().any(|&(earlier, _)| earlier == cell));
        let axes = cell.iter().filter(|&&v| v != 2).count();
        assert!((length - (axes as f64).sqrt()).abs() < 1e-15);
        length_counts[axes - 1] += 1;
        for axis in 0..3 {
            centroid[axis] += cell[axis] as i32 - 2;
        }
        let opposite = cell.map(|v| 4 - v);
        assert!(cubic.contains(&(opposite, length)));
    }
    assert_eq!(centroid, [0; 3]);
    assert_eq!(length_counts, [6, 12, 8]);
    assert_eq!(
        CandidateNeighborhood::Cubic26
            .neighbors([0; 3], [5; 3])
            .count(),
        7
    );
}

#[test]
fn all_26_field_directions_obey_the_same_physical_threshold() {
    for (target, _) in CandidateNeighborhood::Cubic26.neighbors([3; 3], [7; 3]) {
        let direction = target.map(|v| v as i32 - 3);
        let (field, settings) = uniform_field(direction);
        let mut growth = SequentialGrowth::new_with_neighborhood(
            field,
            settings,
            CandidateNeighborhood::Cubic26,
        )
        .unwrap();
        assert_eq!(growth.step().unwrap(), GrowthStep::Added(NodeId(1)));
        assert_eq!(
            growth.graph().nodes()[1].position_m,
            target.map(|v| v as f64)
        );
        assert!(growth.last_solve().unwrap().converged);
        let dimensions = direction.iter().filter(|&&v| v != 0).count();
        assert!(
            (growth.graph().edge_length_m(NodeId(1)).unwrap() - (dimensions as f64).sqrt()).abs()
                < 1e-15
        );

        let (field, settings) = uniform_field(direction);
        let mut axial = SequentialGrowth::new(field, settings).unwrap();
        if dimensions == 1 {
            assert_eq!(axial.step().unwrap(), GrowthStep::Added(NodeId(1)));
        } else {
            // Axial projections cannot exceed 0.9 for a diagonal unit field.
            assert_eq!(
                axial.step().unwrap(),
                GrowthStep::Stopped(GrowthStop::Stalled)
            );
        }
    }
}

#[test]
fn diagonal_length_does_not_create_drive_above_the_uniform_field_magnitude() {
    for direction in [[1, 1, 1], [-1, 1, -1], [1, 1, 0], [0, -1, 1]] {
        let (field, mut settings) = uniform_field(direction);
        settings.threshold_v_per_m = 1.01;
        let mut growth = SequentialGrowth::new_with_neighborhood(
            field,
            settings,
            CandidateNeighborhood::Cubic26,
        )
        .unwrap();
        assert_eq!(growth.run().unwrap(), GrowthStop::Stalled);
        assert_eq!(growth.last_constraint_queries(), 0);
    }
}

struct MidSegmentWall {
    calls: usize,
}

impl CandidateConstraint for MidSegmentWall {
    fn identity(&self) -> ConstraintIdentity {
        ConstraintIdentity([5, 0, 0, 0])
    }
    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure> {
        self.calls += 1;
        // Both endpoints are outside the slab. A full diagonal segment crosses it.
        assert!(segment.from_m[0] < 3.4 && segment.to_m[0] > 3.6);
        let intersects = segment.from_m[0] < 3.5 && segment.to_m[0] >= 3.5;
        Ok(if intersects {
            SegmentDecision::Blocked
        } else {
            SegmentDecision::Clear
        })
    }
}

#[test]
fn a_diagonal_obstruction_between_clear_endpoints_removes_the_candidate() {
    let (field, settings) = uniform_field([1, 1, 1]);
    let mut growth =
        SequentialGrowth::new_with_neighborhood(field, settings, CandidateNeighborhood::Cubic26)
            .unwrap();
    let rng_before = growth.rng.0;
    let mut wall = MidSegmentWall { calls: 0 };
    assert_eq!(
        growth.run_constrained(&mut wall).unwrap(),
        GrowthStop::GeometryBlocked
    );
    assert_eq!(wall.calls, 1);
    assert_eq!(growth.graph().nodes().len(), 1);
    assert_eq!(growth.rng.0, rng_before);
}

#[test]
fn cubic_tree_is_repeatable_bounded_and_has_no_hidden_neighbour_mergers() {
    let mut first = SequentialGrowth::new_with_neighborhood(
        field(9),
        config(9),
        CandidateNeighborhood::Cubic26,
    )
    .unwrap();
    let mut second = SequentialGrowth::new_with_neighborhood(
        field(9),
        config(9),
        CandidateNeighborhood::Cubic26,
    )
    .unwrap();
    let capacity = first.candidate_capacity();
    assert_eq!(first.run().unwrap(), second.run().unwrap());
    assert_eq!(first.graph(), second.graph());
    assert_eq!(first.candidate_capacity(), capacity);
    assert!(first.last_constraint_queries() <= first.candidate_query_limit());
    let nodes = first.graph().nodes();
    assert!(nodes.len() > 12);
    assert!(
        nodes
            .iter()
            .skip(1)
            .any(|n| first.graph().edge_length_m(n.id).unwrap() > 1.0)
    );
    for node in nodes.iter().skip(1) {
        let neighboring_earlier: Vec<_> = nodes[..node.id.index()]
            .iter()
            .filter(|prior| {
                (0..3).all(|axis| (node.position_m[axis] - prior.position_m[axis]).abs() <= 1.0)
            })
            .map(|prior| prior.id)
            .collect();
        assert_eq!(neighboring_earlier, vec![node.parent.unwrap()]);
    }
    let node_count = nodes.len();
    assert!(first.solve_current_field().unwrap().converged);
    assert_eq!(first.last_solve_node_count(), Some(node_count));
}
